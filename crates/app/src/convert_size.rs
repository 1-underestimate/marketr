// Ported from Flect (https://github.com/Ko7ayuki/Flect), Apache License 2.0,
// Copyright 2026 Konayukiw, tag flect-1.2 (commit 9caf61b):
// src/App/Video/Compress/Bitrate.cs, Draft.cs, Profile.cs, Pipeline.cs,
// AudioPlan.cs, Plan.cs; src/App/Video/Container.cs (`CanCopyAudio`) and
// src/App/Image/Compress.cs.
// Rewritten in Rust and changed: MP4 only (no MKV or WebM), the run-by-run
// decisions made pure (`Search`) so the runner only runs what they say, a
// floor under which a plan refuses rather than encode below 80 kbps, and
// images searched through ffmpeg's WebP and JPEG encoders instead of
// Magick.NET (no palette reduction). See THIRD_PARTY_NOTICES.md.

//! Fitting a file under a size: the bit rates, the sound, the picture size
//! and frame rate it can afford, and the order of tries that gets there.
//! Pure, tested without ffmpeg.

use std::collections::VecDeque;

/// Fewest kbps a video is encoded at (Flect's `Bitrate.MinVideoKbps`).
pub const MIN_VIDEO_KBPS: u32 = 80;
/// Share of the safe target the first encode aims at.
const AIM: f64 = 0.93;
/// Least bits per pixel and frame a picture size and frame rate must get
/// to be chosen (Flect's `Profile.BppSampleTest`).
const MIN_BITS_PER_PIXEL: f64 = 0.03;
/// Full encodes a size target gets: the second at a rate corrected by what
/// the first made (Flect's `Plan.MaxFullAttempts`).
pub const MAX_ENCODES: u32 = 2;
/// The corrected rate aims this much under what the first encode missed by.
const RETRY_MARGIN: f64 = 0.97;
/// Fewest kbps a corrected encode is given.
const MIN_RETRY_KBPS: u32 = 10;
/// A still's quality is searched between these (Flect's
/// `HighestQualityUnder`).
const QUALITY_LOW: u32 = 5;
const QUALITY_HIGH: u32 = 95;
/// Rounds a still is made smaller when no quality fits, each to this share
/// of its sides, never under `MIN_EDGE` pixels.
const DOWNSCALE_ROUNDS: u32 = 8;
const DOWNSCALE: f64 = 0.8;
const MIN_EDGE: u32 = 32;

/// The size to come in under: the target less a reserve for what a
/// container adds (Flect's `Bitrate.SafeTarget`).
pub fn safe_target(target: u64) -> u64 {
    let reserve = (64 * 1024).max((target as f64 * 0.003).ceil() as u64);
    target.saturating_sub(reserve).max(1)
}

/// The video's kbps for `bytes` over `seconds`, less the sound and a
/// reserve for the container (Flect's `Bitrate.VideoKbps`). Can be under
/// zero when the sound alone does not fit.
pub fn video_kbps(bytes: u64, seconds: f64, audio_kbps: u32) -> i64 {
    let total = bytes as f64 * 8. / seconds / 1000.;
    let reserve = (total * 0.01).max(8.);
    (total - audio_kbps as f64 - reserve).floor() as i64
}

/// Bits a pixel gets in each frame.
pub fn bits_per_pixel_frame(kbps: u32, width: u32, height: u32, fps: f64) -> f64 {
    kbps as f64 * 1000. / (width as f64 * height as f64 * fps)
}

/// The sound's kbps by its channels (Flect's `Bitrate.DefaultAudioKbps`).
pub fn default_audio_kbps(channels: u32) -> u32 {
    match channels {
        0..=1 => 64,
        2 => 128,
        _ => 160,
    }
}

/// What happens to the sound of an MP4 (Flect's `AudioPlan`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    None,
    /// Copied as it is: AAC at no more than it would be encoded at.
    Copy { kbps: u32 },
    /// Encoded as AAC.
    Encode { kbps: u32 },
}

impl Sound {
    /// The kbps it takes in the file.
    pub fn kbps(self) -> u32 {
        match self {
            Sound::None => 0,
            Sound::Copy { kbps } | Sound::Encode { kbps } => kbps,
        }
    }
}

/// The sound of a source with `tracks` sound tracks, the first of `codec`,
/// `channels` and `kbps`, going into an MP4 (Flect's `Draft.BuildAudio`).
pub fn sound(tracks: u32, codec: Option<&str>, channels: u32, kbps: Option<u32>) -> Sound {
    if tracks == 0 {
        return Sound::None;
    }
    let wanted = default_audio_kbps(channels);
    match kbps {
        Some(kbps) if copies_into_mp4(codec) && kbps <= wanted => Sound::Copy { kbps },
        _ => Sound::Encode { kbps: wanted },
    }
}

/// Whether a sound codec goes into an MP4 as it is (Flect's
/// `Container.CanCopyAudio`).
pub fn copies_into_mp4(codec: Option<&str>) -> bool {
    codec.is_some_and(|codec| codec.to_ascii_lowercase().starts_with("aac"))
}

/// What a source's tracks allow before anything is encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tracks {
    /// Its picture is H.264, which goes into an MP4 as it is.
    pub video_copies: bool,
    /// Its first sound goes into an MP4 as it is (or there is none).
    pub sound_copies: bool,
    pub sound_tracks: u32,
    pub subtitle_tracks: u32,
    /// It is an MP4 already.
    pub mp4: bool,
}

/// The cheap tries before a full encode (Flect's `Draft.ChooseStrategy` and
/// the first steps of `Pipeline.RunAsync`): copy everything into an MP4
/// when that changes something (another container, tracks to drop); then
/// keep the picture and encode only the sound. Each counts only if it
/// comes in under the target.
pub fn stages(tracks: Tracks, sound: Sound) -> Vec<Attempt> {
    let mut stages = Vec::new();
    let droppable = tracks.sound_tracks > 1 || tracks.subtitle_tracks > 0;
    let remux = tracks.video_copies
        && (tracks.sound_tracks == 0 || tracks.sound_copies)
        && (!tracks.mp4 || droppable);
    if remux {
        stages.push(Attempt::Remux);
    }
    if tracks.video_copies && matches!(sound, Sound::Encode { .. }) {
        stages.push(Attempt::SoundOnly);
    }
    stages
}

/// A picture size and frame rate an encode takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
}

/// An even side, at least 2 (Flect's `Profile.MakeEven`).
pub fn make_even(side: u32) -> u32 {
    (side / 2 * 2).max(2)
}

/// The steps a picture may take, best first (Flect's `Profile.Candidates`):
/// as it is, at 30 then 24 frames a second, then 1080, 720 and 480 lines at
/// 24. Never bigger or faster than the source.
fn candidates(width: u32, height: u32, fps: f64) -> Vec<Profile> {
    let (width, height) = (make_even(width), make_even(height));
    let cap = |rate: f64| rate.min(fps);
    let scaled = |short: u32, fps: f64| {
        if width >= height {
            let h = make_even(short.min(height));
            let w = make_even((h as f64 * width as f64 / height as f64).round() as u32);
            Profile { width: w, height: h, fps }
        } else {
            let w = make_even(short.min(width));
            let h = make_even((w as f64 * height as f64 / width as f64).round() as u32);
            Profile { width: w, height: h, fps }
        }
    };
    let raw = [
        Profile { width, height, fps },
        Profile { width, height, fps: cap(30.) },
        Profile { width, height, fps: cap(24.) },
        scaled(1080, cap(24.)),
        scaled(720, cap(24.)),
        scaled(480, cap(24.)),
    ];
    let mut unique: Vec<Profile> = Vec::new();
    for profile in raw {
        if profile.width > width || profile.height > height || profile.fps > fps + 0.001 {
            continue;
        }
        let same = |seen: &Profile| {
            seen.width == profile.width && seen.height == profile.height && (seen.fps - profile.fps).abs() < 0.0005
        };
        if !unique.iter().any(same) {
            unique.push(profile);
        }
    }
    unique
}

/// The first step that gives each pixel enough bits at `kbps`, or the
/// smallest step (Flect's `Profile.Build`). `fps` 0 or unknown counts as 30.
pub fn profile(width: u32, height: u32, fps: Option<f64>, kbps: u32) -> Profile {
    let fps = fps.filter(|fps| *fps > 0.).unwrap_or(30.);
    let steps = candidates(width, height, fps);
    steps
        .iter()
        .copied()
        .find(|step| bits_per_pixel_frame(kbps, step.width, step.height, step.fps) >= MIN_BITS_PER_PIXEL)
        .unwrap_or_else(|| *steps.last().expect("the source's own size is always a step"))
}

/// The video's kbps for a size target, or `None` when it would be under
/// `MIN_VIDEO_KBPS` (Flect's `Draft.Build`: aim at 93% of the safe target,
/// never above the source's own rate). Flect encodes at the floor anyway;
/// here the plan says the file does not fit.
pub fn first_kbps(safe: u64, seconds: f64, audio_kbps: u32, source_kbps: Option<u32>) -> Result<u32, i64> {
    let aim = (safe as f64 * AIM) as u64;
    let mut kbps = video_kbps(aim, seconds.max(0.1), audio_kbps);
    if let Some(source) = source_kbps
        && kbps > source as i64
    {
        kbps = (MIN_VIDEO_KBPS as i64).max((source as f64 * 0.98) as i64);
    }
    if kbps < MIN_VIDEO_KBPS as i64 {
        return Err(kbps);
    }
    Ok(kbps as u32)
}

/// The rate of the second encode, after the first made `made` bytes
/// against `safe` (Flect's `Pipeline.RunAsync`).
pub fn next_kbps(kbps: u32, safe: u64, made: u64) -> u32 {
    let next = kbps as f64 * (safe as f64 / made.max(1) as f64) * RETRY_MARGIN;
    MIN_RETRY_KBPS.max(next as u32)
}

/// The kbps of a sound-only file under `safe` bytes over `seconds`
/// (Flect's `Pipeline.RunAudioOnlySourceAsync`).
pub fn sound_only_kbps(safe: u64, seconds: f64) -> u32 {
    let budget = (safe as f64 * 8. / seconds.max(0.1) / 1000.) as i64;
    (budget - 4).clamp(8, 320) as u32
}

/// One run of ffmpeg on the way to a target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Attempt {
    /// Copy the picture and the sound into an MP4 (Flect's Remux).
    Remux,
    /// Copy the picture, encode only the sound (Flect's AudioOnly).
    SoundOnly,
    /// Encode the picture at this many kbps; `None`: at a steady quality.
    Encode(Option<u32>),
    /// A still at this quality (5 to 95; `None`: the format's own) and size.
    Still { quality: Option<u32>, size: (u32, u32) },
    /// The plan as it is: a GIF, an MP3.
    Plain,
}

impl Attempt {
    /// Copies only: a failure means try the next way, not that the job
    /// failed.
    pub fn is_stage(self) -> bool {
        matches!(self, Attempt::Remux | Attempt::SoundOnly)
    }

    /// Encodes a picture with the chosen video encoder.
    pub fn encodes_video(self) -> bool {
        matches!(self, Attempt::Encode(_))
    }

    /// What the job shows while it runs.
    pub fn label(self) -> String {
        match self {
            Attempt::Remux => "Copying into MP4".to_string(),
            Attempt::SoundOnly => "Compressing the sound".to_string(),
            Attempt::Encode(Some(kbps)) => format!("Encoding at {kbps} kbps"),
            Attempt::Encode(None) | Attempt::Still { quality: None, .. } => "Encoding".to_string(),
            Attempt::Still {
                quality: Some(quality),
                size: (width, height),
            } => format!("Quality {quality} at {width}x{height}"),
            Attempt::Plain => "Converting".to_string(),
        }
    }
}

/// Which try a job keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// The try, counted from 0 in the order they ran.
    pub index: usize,
    pub bytes: u64,
    /// It came in under the target (always, without one).
    pub reached: bool,
}

/// A still's search: the highest quality under the target, made smaller
/// while none fits (Flect's `Image.Compress.Shrink`).
#[derive(Clone, Debug, PartialEq)]
struct StillSearch {
    limit: u64,
    size: (u32, u32),
    round: u32,
    low: u32,
    high: u32,
    /// This round's best fit and smallest try; the smallest of all rounds.
    fitting: Option<(usize, u64)>,
    smallest: Option<(usize, u64)>,
    best: Option<(usize, u64)>,
}

impl StillSearch {
    fn new(limit: u64, size: (u32, u32)) -> Self {
        Self {
            limit,
            size,
            round: 0,
            low: QUALITY_LOW,
            high: QUALITY_HIGH,
            fitting: None,
            smallest: None,
            best: None,
        }
    }

    fn quality(&self) -> u32 {
        (self.low + self.high) / 2
    }

    /// Takes the size the try at `quality()` made; `Some` once decided.
    fn record(&mut self, index: usize, bytes: u64) -> Option<Found> {
        let quality = self.quality();
        if bytes <= self.limit {
            self.fitting = Some((index, bytes));
            self.low = quality + 1;
        } else {
            self.high = quality - 1;
        }
        if self.smallest.is_none_or(|(_, smallest)| bytes < smallest) {
            self.smallest = Some((index, bytes));
        }
        if self.low <= self.high {
            return None;
        }
        // The round is over: its fit, or its smallest try.
        let outcome = self.fitting.or(self.smallest)?;
        if self.best.is_none_or(|(_, best)| outcome.1 < best) {
            self.best = Some(outcome);
        }
        let (index, bytes) = self.best?;
        let found = |reached| Some(Found { index, bytes, reached });
        if bytes <= self.limit {
            return found(true);
        }
        let (width, height) = self.size;
        if self.round >= DOWNSCALE_ROUNDS || width <= MIN_EDGE || height <= MIN_EDGE {
            return found(false);
        }
        self.round += 1;
        self.size = (
            ((width as f64 * DOWNSCALE) as u32).max(1),
            ((height as f64 * DOWNSCALE) as u32).max(1),
        );
        self.low = QUALITY_LOW;
        self.high = QUALITY_HIGH;
        self.fitting = None;
        self.smallest = None;
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// One run.
    Once(Attempt),
    /// Encodes at a rate corrected after each.
    Video { kbps: u32, encodes: u32 },
    Still(StillSearch),
}

/// The tries of a job, decided one at a time from what the last one made:
/// call `next`, run it, `record` what it made, until `next` says none.
#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    limit: Option<u64>,
    stages: VecDeque<Attempt>,
    kind: Kind,
    tries: usize,
    best: Option<(usize, u64)>,
    found: Option<Found>,
    failed: bool,
}

impl Search {
    fn with(limit: Option<u64>, stages: Vec<Attempt>, kind: Kind) -> Self {
        Self {
            limit,
            stages: stages.into(),
            kind,
            tries: 0,
            best: None,
            found: None,
            failed: false,
        }
    }

    /// One run; `limit` only says whether it came in under.
    pub fn once(attempt: Attempt, limit: Option<u64>) -> Self {
        Self::with(limit, Vec::new(), Kind::Once(attempt))
    }

    /// `stages` first, then up to `MAX_ENCODES` encodes from `kbps`.
    pub fn video(limit: u64, stages: Vec<Attempt>, kbps: u32) -> Self {
        Self::with(Some(limit), stages, Kind::Video { kbps, encodes: 0 })
    }

    /// A still of `size` under `limit` bytes.
    pub fn still(limit: u64, size: (u32, u32)) -> Self {
        Self::with(Some(limit), Vec::new(), Kind::Still(StillSearch::new(limit, size)))
    }

    /// The try to run now; `None` once decided.
    pub fn next(&self) -> Option<Attempt> {
        if self.found.is_some() || self.failed {
            return None;
        }
        if let Some(stage) = self.stages.front() {
            return Some(*stage);
        }
        Some(match &self.kind {
            Kind::Once(attempt) => *attempt,
            Kind::Video { kbps, .. } => Attempt::Encode(Some(*kbps)),
            Kind::Still(search) => Attempt::Still {
                quality: Some(search.quality()),
                size: search.size,
            },
        })
    }

    /// What the try from `next` made, in bytes; `None` when it failed (a
    /// stage is then passed over; anything else ends the search).
    pub fn record(&mut self, bytes: Option<u64>) {
        if self.next().is_none() {
            return;
        }
        let index = self.tries;
        self.tries += 1;
        if self.stages.pop_front().is_some() {
            if let (Some(bytes), Some(limit)) = (bytes, self.limit)
                && bytes <= limit
            {
                self.found = Some(Found { index, bytes, reached: true });
            }
            return;
        }
        let Some(bytes) = bytes else {
            self.failed = true;
            return;
        };
        let limit = self.limit;
        match &mut self.kind {
            Kind::Once(_) => {
                let reached = limit.is_none_or(|limit| bytes <= limit);
                self.found = Some(Found { index, bytes, reached });
            }
            Kind::Video { kbps, encodes } => {
                *encodes += 1;
                if self.best.is_none_or(|(_, best)| bytes < best) {
                    self.best = Some((index, bytes));
                }
                let limit = limit.unwrap_or(u64::MAX);
                if bytes <= limit {
                    self.found = Some(Found { index, bytes, reached: true });
                } else if *encodes < MAX_ENCODES {
                    *kbps = next_kbps(*kbps, limit, bytes);
                } else if let Some((index, bytes)) = self.best {
                    // None fit: the smallest, said to be over.
                    self.found = Some(Found { index, bytes, reached: false });
                }
            }
            Kind::Still(search) => self.found = search.record(index, bytes),
        }
    }

    /// The try to keep, once decided.
    pub fn found(&self) -> Option<Found> {
        self.found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn the_safe_target_keeps_a_reserve() {
        // 0.3% of 100 MiB is more than 64 KiB; of 20 MiB, less.
        assert_eq!(safe_target(100 * MIB), 100 * MIB - (100. * MIB as f64 * 0.003).ceil() as u64);
        assert_eq!(safe_target(20 * MIB), 20 * MIB - 64 * 1024);
        // Small targets keep 64 KiB.
        assert_eq!(safe_target(MIB), MIB - 64 * 1024);
        assert_eq!(safe_target(1000), 1);
    }

    #[test]
    fn rates_follow_flects_arithmetic() {
        // 10 MB over 40 s is 2000 kbps; less 128 of sound and 1% (20).
        assert_eq!(video_kbps(10_000_000, 40., 128), 1852);
        // The reserve is at least 8 kbps.
        assert_eq!(video_kbps(100_000, 40., 0), 12);
        // The sound alone does not fit.
        assert!(video_kbps(100_000, 40., 64) < 0);
        assert_eq!([0, 1, 2, 6].map(default_audio_kbps), [64, 64, 128, 160]);
        assert!((bits_per_pixel_frame(2000, 1920, 1080, 30.) - 0.0322).abs() < 0.0001);
    }

    #[test]
    fn the_first_rate_aims_under_the_target_and_under_the_source() {
        let safe = safe_target(10_000_000);
        let kbps = first_kbps(safe, 40., 128, None).unwrap();
        // 93% of the safe target over 40 s, less sound and reserve.
        assert_eq!(kbps as i64, video_kbps((safe as f64 * 0.93) as u64, 40., 128));
        // Never above what the source has: 98% of it.
        assert_eq!(first_kbps(safe, 40., 128, Some(1000)), Ok(980));
        // A light source still gets the floor.
        assert_eq!(first_kbps(safe, 40., 128, Some(50)), Ok(MIN_VIDEO_KBPS));
        // An hour in 10 MB: under the floor.
        assert!(first_kbps(safe, 3600., 128, None).is_err());
    }

    #[test]
    fn sound_is_copied_when_it_is_already_light_aac() {
        assert_eq!(sound(0, None, 0, None), Sound::None);
        assert_eq!(sound(1, Some("aac"), 2, Some(96)), Sound::Copy { kbps: 96 });
        // Heavier than it would be encoded at, or not AAC: encoded.
        assert_eq!(sound(1, Some("aac"), 2, Some(192)), Sound::Encode { kbps: 128 });
        assert_eq!(sound(1, Some("mp3"), 2, Some(96)), Sound::Encode { kbps: 128 });
        assert_eq!(sound(1, Some("opus"), 1, None), Sound::Encode { kbps: 64 });
        assert_eq!(sound(2, Some("aac"), 6, None), Sound::Encode { kbps: 160 });
        assert_eq!(Sound::Copy { kbps: 96 }.kbps(), 96);
    }

    #[test]
    fn copying_comes_first_when_it_can_help() {
        let tracks = Tracks {
            video_copies: true,
            sound_copies: true,
            sound_tracks: 1,
            subtitle_tracks: 0,
            mp4: false,
        };
        // An H.264 .mov: copy it into an MP4 first.
        assert_eq!(stages(tracks, Sound::Copy { kbps: 96 }), [Attempt::Remux]);
        // Already an MP4 with nothing to drop: copying changes nothing.
        let mp4 = Tracks { mp4: true, ..tracks };
        assert_eq!(stages(mp4, Sound::Copy { kbps: 96 }), []);
        // ... unless there are subtitles or more sound tracks to drop.
        assert_eq!(stages(Tracks { subtitle_tracks: 1, ..mp4 }, Sound::Copy { kbps: 96 }), [Attempt::Remux]);
        // Heavy sound: keep the picture, encode the sound.
        assert_eq!(stages(mp4, Sound::Encode { kbps: 128 }), [Attempt::SoundOnly]);
        assert_eq!(
            stages(tracks, Sound::Encode { kbps: 128 }),
            [Attempt::Remux, Attempt::SoundOnly]
        );
        // A picture that is not H.264 has to be encoded.
        let hevc = Tracks { video_copies: false, ..tracks };
        assert_eq!(stages(hevc, Sound::Encode { kbps: 128 }), []);
        // Sound that cannot be copied rules out a plain copy.
        let opus = Tracks { sound_copies: false, ..tracks };
        assert_eq!(stages(opus, Sound::Encode { kbps: 128 }), [Attempt::SoundOnly]);
    }

    #[test]
    fn the_picture_steps_down_until_each_pixel_gets_enough() {
        // Plenty: as it is.
        assert_eq!(profile(1920, 1080, Some(60.), 8000), Profile { width: 1920, height: 1080, fps: 60. });
        // 2000 kbps: 60 fps is too much, 30 fps does (0.032 bits).
        assert_eq!(profile(1920, 1080, Some(60.), 2000), Profile { width: 1920, height: 1080, fps: 30. });
        // 1200 kbps: down to 720p at 24.
        assert_eq!(profile(1920, 1080, Some(60.), 1200), Profile { width: 1280, height: 720, fps: 24. });
        // 300 kbps: 480p at 24 (853 rounds down to even).
        assert_eq!(profile(1920, 1080, Some(30.), 300), Profile { width: 852, height: 480, fps: 24. });
        // 100 kbps: the last step, even if short of bits.
        assert_eq!(profile(1920, 1080, Some(30.), 100), Profile { width: 852, height: 480, fps: 24. });
        // Upright clips scale by their width.
        assert_eq!(profile(1080, 1920, Some(30.), 1200), Profile { width: 720, height: 1280, fps: 24. });
        // Never bigger or faster than the source; unknown fps counts as 30.
        assert_eq!(profile(640, 360, None, 50), Profile { width: 640, height: 360, fps: 24. });
        assert_eq!(profile(640, 360, Some(15.), 50), Profile { width: 640, height: 360, fps: 15. });
        // Odd sides become even.
        assert_eq!(profile(1281, 721, Some(30.), 9000), Profile { width: 1280, height: 720, fps: 30. });
    }

    #[test]
    fn steps_are_unique_and_in_order() {
        let steps = candidates(1280, 720, 24.);
        // 30 and 24 cap at 24; 1080 is bigger than the source.
        let seen: Vec<(u32, u32, f64)> = steps.iter().map(|s| (s.width, s.height, s.fps)).collect();
        assert_eq!(seen, [(1280, 720, 24.), (852, 480, 24.)]);
    }

    #[test]
    fn a_missed_encode_is_retried_at_a_corrected_rate() {
        assert_eq!(next_kbps(8000, 9_500_000, 11_300_000), (8000. * (9_500_000. / 11_300_000.) * 0.97) as u32);
        assert_eq!(next_kbps(20, 1000, 1_000_000), MIN_RETRY_KBPS);
        assert_eq!(sound_only_kbps(1_000_000, 60.), 129);
        assert_eq!(sound_only_kbps(100, 600.), 8);
        assert_eq!(sound_only_kbps(1_000_000_000, 10.), 320);
    }

    #[test]
    fn a_video_search_tries_copies_then_up_to_two_encodes() {
        let mut search = Search::video(1000, vec![Attempt::Remux, Attempt::SoundOnly], 800);
        assert_eq!(search.next(), Some(Attempt::Remux));
        // The copy failed: passed over.
        search.record(None);
        assert_eq!(search.next(), Some(Attempt::SoundOnly));
        // Too big: passed over too.
        search.record(Some(5000));
        assert_eq!(search.next(), Some(Attempt::Encode(Some(800))));
        search.record(Some(1250));
        // Corrected by what it made.
        assert_eq!(search.next(), Some(Attempt::Encode(Some(next_kbps(800, 1000, 1250)))));
        search.record(Some(1100));
        // Neither fit: the smaller is kept, said to be over.
        assert_eq!(search.next(), None);
        assert_eq!(search.found(), Some(Found { index: 3, bytes: 1100, reached: false }));

        // A copy that fits ends it.
        let mut search = Search::video(1000, vec![Attempt::Remux], 800);
        search.record(Some(900));
        assert_eq!(search.found(), Some(Found { index: 0, bytes: 900, reached: true }));
        assert_eq!(search.next(), None);

        // A first encode that fits ends it; a failed encode ends it empty.
        let mut search = Search::video(1000, Vec::new(), 800);
        search.record(Some(990));
        assert_eq!(search.found(), Some(Found { index: 0, bytes: 990, reached: true }));
        let mut search = Search::video(1000, Vec::new(), 800);
        search.record(None);
        assert_eq!((search.next(), search.found()), (None, None));
    }

    #[test]
    fn a_single_run_reports_whether_it_fit() {
        let mut search = Search::once(Attempt::Plain, None);
        assert_eq!(search.next(), Some(Attempt::Plain));
        search.record(Some(123));
        assert_eq!(search.found(), Some(Found { index: 0, bytes: 123, reached: true }));
        let mut search = Search::once(Attempt::Plain, Some(100));
        search.record(Some(123));
        assert_eq!(search.found(), Some(Found { index: 0, bytes: 123, reached: false }));
    }

    /// Runs a still search where a try of quality q at w x h makes
    /// `bytes(q, w, h)`, as the runner would.
    fn run_still(limit: u64, size: (u32, u32), bytes: impl Fn(u32, u32, u32) -> u64) -> (Found, Vec<Attempt>) {
        let mut search = Search::still(limit, size);
        let mut tried = Vec::new();
        while let Some(attempt) = search.next() {
            let Attempt::Still { quality: Some(quality), size: (width, height) } = attempt else {
                panic!("{attempt:?}")
            };
            tried.push(attempt);
            search.record(Some(bytes(quality, width, height)));
            assert!(tried.len() < 200, "the search ends");
        }
        (search.found().unwrap(), tried)
    }

    #[test]
    fn a_still_takes_the_highest_quality_that_fits() {
        // Size grows with quality: 1000 bytes a point.
        let (found, tried) = run_still(50_500, (1600, 1200), |q, _, _| q as u64 * 1000);
        assert!(found.reached);
        assert_eq!(found.bytes, 50_000, "quality 50 is the highest under 50 500");
        // A binary search: a handful of tries, none smaller.
        assert!(tried.len() <= 7, "{}", tried.len());
        assert!(tried.iter().all(|t| matches!(t, Attempt::Still { size: (1600, 1200), .. })));
    }

    #[test]
    fn a_still_is_made_smaller_when_no_quality_fits() {
        // Size grows with pixels; quality barely matters.
        let bytes = |q: u32, w: u32, h: u32| (w as u64 * h as u64) / 10 + q as u64;
        let (found, tried) = run_still(100_000, (1600, 1200), bytes);
        assert!(found.reached);
        // 1600x1200 makes 192 000; 0.8 makes 1280x960 = 122 880; 0.64
        // makes 1024x768 = 78 643 and fits.
        let last = tried.last().unwrap();
        assert!(matches!(last, Attempt::Still { size: (1024, 768), .. }), "{last:?}");
        assert!(found.bytes <= 100_000);

        // Never fits: the smallest of everything tried, said to be over.
        let (found, tried) = run_still(10, (200, 100), |_, w, h| w as u64 * h as u64);
        assert!(!found.reached);
        let smallest = tried
            .iter()
            .map(|t| match t {
                Attempt::Still { size: (w, h), .. } => *w as u64 * *h as u64,
                _ => unreachable!(),
            })
            .min()
            .unwrap();
        assert_eq!(found.bytes, smallest);
        // It stopped at the edge or after the last round.
        let Attempt::Still { size: (w, h), .. } = tried.last().unwrap() else { unreachable!() };
        assert!(*w <= MIN_EDGE || *h <= MIN_EDGE || tried.len() >= 9);
    }

    #[test]
    fn labels_say_what_runs() {
        assert_eq!(Attempt::Encode(Some(2310)).label(), "Encoding at 2310 kbps");
        assert_eq!(Attempt::Remux.label(), "Copying into MP4");
        assert_eq!(
            Attempt::Still { quality: Some(72), size: (1600, 1200) }.label(),
            "Quality 72 at 1600x1200"
        );
        assert!(Attempt::Remux.is_stage() && !Attempt::Plain.is_stage());
        assert!(Attempt::Encode(None).encodes_video() && !Attempt::SoundOnly.encodes_video());
    }
}
