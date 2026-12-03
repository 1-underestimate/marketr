//! Convert / Compress, worked out without running anything: the presets,
//! what ffprobe says about a file, the plan for a file and a preset, the
//! exact ffmpeg arguments, the output's name in `exports/`, ffmpeg's
//! progress lines and the queue of jobs.
//!
//! ffmpeg is the user's own install: the app never bundles or downloads it.
//! Running it is `crate::convert_run`; the view is `shell/converter.rs`.
//! Pure, tested without a window and without ffmpeg.

use std::path::PathBuf;

use serde_json::Value;

use crate::viewer;

/// Id of the dock panel that lists the jobs.
pub const PANEL_ID: &str = "convert-queue";

/// The folder, inside the open folder, that converted files go to.
pub const EXPORTS_DIR: &str = "exports";

/// A megabyte as the targets count it: 1,000,000 bytes. That is a little
/// under the 1,048,576 some sites mean, so a file made to fit one fits both.
pub const MB: u64 = 1_000_000;

/// Share of a size target a plan spends. The rest is room for the
/// container and for the encoder missing its bit rate by a little.
const SIZE_MARGIN: f64 = 0.95;
/// The sound of a video, in kbps.
const AUDIO_KBPS: u32 = 128;
/// The sound when a size target leaves little room.
const AUDIO_KBPS_TIGHT: u32 = 64;
/// Under this many kbps for the whole file, the sound takes the tight rate.
const TIGHT_BUDGET_KBPS: f64 = 600.;
/// x264's quality for an encode without a size target: 23 is its default,
/// a good look at a modest size.
const QUALITY_CRF: u8 = 23;
/// The MP3 preset's bit rate, in kbps.
const MP3_KBPS: u32 = 192;
/// The bit rates an MP3 can have, in kbps (MPEG-1 Layer III).
const MP3_RATES: [u32; 14] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
/// Frames a second of a GIF.
pub const GIF_FPS: u32 = 12;
/// Longest a GIF may run, in seconds: past a minute a GIF gets heavier than
/// the video it came from.
const GIF_MAX_SECONDS: u32 = 60;
/// Quality of a WebP picture, 0 to 100.
const WEBP_QUALITY: u32 = 80;
/// Quality of a JPEG picture, ffmpeg's `-q:v`: 2 is the best, 31 the worst.
const JPEG_QUALITY: u32 = 3;
/// The heights a plan suggests when a size does not fit, biggest first.
const STEP_DOWN: [u32; 4] = [1080, 720, 480, 360];
/// Longest part of the source's name kept in the output's name, in
/// characters, so the name stays well inside the 255 a name can have.
const MAX_STEM_CHARS: usize = 120;

/// The least video bit rate, in kbps, that still looks like the picture
/// with this short side. Under it the plan says the file does not fit
/// rather than make mush. Rules of thumb for H.264 at 30 fps, from common
/// encoding ladders; a still or slow clip looks fine with less.
fn floor_kbps(short: u32) -> u32 {
    match short {
        1000.. => 1200,
        700.. => 600,
        460.. => 300,
        340.. => 200,
        _ => 120,
    }
}

/// The most a video with this short side needs, in kbps: more makes the
/// file bigger without looking better. Rules of thumb, as above.
fn ceiling_kbps(short: u32) -> u32 {
    match short {
        1000.. => 8000,
        700.. => 5000,
        460.. => 2500,
        340.. => 1200,
        _ => 800,
    }
}

/// What the output is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// H.264 video and AAC sound.
    Mp4,
    Gif,
    /// Sound only.
    Mp3,
    Webp,
    Jpeg,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Mp4, Format::Gif, Format::Mp3, Format::Webp, Format::Jpeg];

    pub fn label(self) -> &'static str {
        match self {
            Format::Mp4 => "MP4",
            Format::Gif => "GIF",
            Format::Mp3 => "MP3",
            Format::Webp => "WebP",
            Format::Jpeg => "JPEG",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Mp4 => "mp4",
            Format::Gif => "gif",
            Format::Mp3 => "mp3",
            Format::Webp => "webp",
            Format::Jpeg => "jpg",
        }
    }

    /// ffmpeg's name for the container, given with `-f` so the file's name
    /// never decides it.
    fn muxer(self) -> &'static str {
        match self {
            Format::Mp4 => "mp4",
            Format::Gif => "gif",
            Format::Mp3 => "mp3",
            Format::Webp => "webp",
            // One picture, written as it is named (`-update 1`).
            Format::Jpeg => "image2",
        }
    }

    /// Whether a size target can steer it: a bit rate decides its size.
    pub fn takes_size(self) -> bool {
        matches!(self, Format::Mp4 | Format::Mp3)
    }

    /// Longest it may run, in seconds.
    fn max_seconds(self) -> Option<u32> {
        (self == Format::Gif).then_some(GIF_MAX_SECONDS)
    }
}

/// How big a picture may come out: its longest and its shortest side, in
/// pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub longest: Option<u32>,
    pub shortest: Option<u32>,
}

impl Bounds {
    pub const ANY: Bounds = Bounds {
        longest: None,
        shortest: None,
    };

    const fn within(longest: u32, shortest: u32) -> Bounds {
        Bounds {
            longest: Some(longest),
            shortest: Some(shortest),
        }
    }

    /// The size a `width` x `height` picture comes out at: made smaller to
    /// fit, never bigger, keeping its shape. `even`: both sides even, as
    /// H.264 needs.
    pub fn fit(self, width: u32, height: u32, even: bool) -> (u32, u32) {
        let (long, short) = (width.max(height), width.min(height));
        let mut factor = 1f64;
        if let Some(limit) = self.longest
            && long > limit
        {
            factor = factor.min(limit as f64 / long as f64);
        }
        if let Some(limit) = self.shortest
            && short > limit
        {
            factor = factor.min(limit as f64 / short as f64);
        }
        let side = |n: u32| {
            let scaled = ((n as f64 * factor).round() as u32).max(1);
            if even { (scaled - scaled % 2).max(2) } else { scaled }
        };
        (side(width), side(height))
    }

    /// These bounds, and no more than `shortest` on the short side.
    pub fn capped(self, shortest: Option<u32>) -> Bounds {
        let shortest = match (self.shortest, shortest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        Bounds { shortest, ..self }
    }
}

/// How a preset decides the output's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// It has to come out under this many bytes: planned as a bit rate, in
    /// two passes for a video.
    Size(u64),
    /// As good as it needs to look, and never over `max_bytes` when there is
    /// one.
    Quality { max_bytes: Option<u64> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PresetId {
    Discord,
    X,
    Instagram,
    TikTok,
    Gif,
    Mp3,
    Webp,
    Jpeg,
    Custom,
}

/// Where a file is going, and what that place takes.
#[derive(Debug, PartialEq)]
pub struct Preset {
    pub id: PresetId,
    pub label: &'static str,
    /// Put after the source's name in the output's name (`clip discord.mp4`);
    /// empty when the extension says it all (`clip.mp3`).
    pub suffix: &'static str,
    pub format: Format,
    pub fit: Fit,
    pub bounds: Bounds,
    /// Longest it may run, in seconds.
    pub max_seconds: Option<u32>,
}

/// Every preset, in the order the view shows them.
///
/// The limits are what each site said when this was written (late 2026).
/// Sites change them without notice: check before relying on one, and
/// change the number here.
pub const PRESETS: &[Preset] = &[
    // Discord: 10 MB is the upload limit without Nitro. The picture stays
    // within 1080p, which Discord plays inline.
    Preset {
        id: PresetId::Discord,
        label: "Discord",
        suffix: "discord",
        format: Format::Mp4,
        fit: Fit::Size(10 * MB),
        bounds: Bounds::within(1920, 1080),
        max_seconds: None,
    },
    // X: MP4 with H.264 and AAC, up to 1920x1200 (1200x1920 upright), up to
    // 512 MB and 140 seconds without Premium (X's media upload guide).
    Preset {
        id: PresetId::X,
        label: "X",
        suffix: "x",
        format: Format::Mp4,
        fit: Fit::Quality {
            max_bytes: Some(512 * MB),
        },
        bounds: Bounds::within(1920, 1200),
        max_seconds: Some(140),
    },
    // Instagram Reels: MP4 with H.264 and AAC at 1080x1920 (Instagram's
    // help pages). A wider clip is scaled to fit, never cropped.
    Preset {
        id: PresetId::Instagram,
        label: "Instagram Reel",
        suffix: "instagram",
        format: Format::Mp4,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds::within(1920, 1080),
        max_seconds: None,
    },
    // TikTok: MP4 at 1080x1920 (TikTok's upload guidance).
    Preset {
        id: PresetId::TikTok,
        label: "TikTok",
        suffix: "tiktok",
        format: Format::Mp4,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds::within(1920, 1080),
        max_seconds: None,
    },
    // GIF: 480 px on the long side at 12 frames a second keeps a short
    // loop light; its colours come from a palette made for the clip.
    Preset {
        id: PresetId::Gif,
        label: "GIF",
        suffix: "",
        format: Format::Gif,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds {
            longest: Some(480),
            shortest: None,
        },
        max_seconds: Some(GIF_MAX_SECONDS),
    },
    // The sound alone, at 192 kbps.
    Preset {
        id: PresetId::Mp3,
        label: "MP3",
        suffix: "",
        format: Format::Mp3,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds::ANY,
        max_seconds: None,
    },
    // A picture at its own size; of a clip, its first frame.
    Preset {
        id: PresetId::Webp,
        label: "WebP",
        suffix: "",
        format: Format::Webp,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds::ANY,
        max_seconds: None,
    },
    Preset {
        id: PresetId::Jpeg,
        label: "JPEG",
        suffix: "",
        format: Format::Jpeg,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds::ANY,
        max_seconds: None,
    },
    // The user's own size, longest side and format (`Custom`).
    Preset {
        id: PresetId::Custom,
        label: "Custom",
        suffix: "custom",
        format: Format::Mp4,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds::ANY,
        max_seconds: None,
    },
];

/// The preset with this id.
pub fn preset(id: PresetId) -> &'static Preset {
    PRESETS
        .iter()
        .find(|preset| preset.id == id)
        .unwrap_or(&PRESETS[0])
}

/// What the user set for Custom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Custom {
    /// The size to come in under, in MB.
    pub size_mb: Option<f64>,
    /// The longest side, in pixels.
    pub longest: Option<u32>,
    pub format: Format,
}

impl Default for Custom {
    fn default() -> Self {
        Self {
            size_mb: None,
            longest: None,
            format: Format::Mp4,
        }
    }
}

/// Custom's size as typed, in MB: empty is none. A comma reads as a point
/// and a trailing "MB" is allowed.
pub fn parse_mb(text: &str) -> Result<Option<f64>, &'static str> {
    let text = text.trim();
    let text = text
        .strip_suffix("MB")
        .or_else(|| text.strip_suffix("mb"))
        .unwrap_or(text)
        .trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.replace(',', ".").parse::<f64>() {
        Ok(mb) if mb.is_finite() && (0.1..=100_000.).contains(&mb) => Ok(Some(mb)),
        _ => Err("Size: a number of MB, like 8 or 24.5"),
    }
}

/// Custom's longest side as typed, in pixels: empty is none. A trailing
/// "px" is allowed.
pub fn parse_side(text: &str) -> Result<Option<u32>, &'static str> {
    let text = text.trim();
    let text = text.strip_suffix("px").unwrap_or(text).trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u32>() {
        Ok(side) if (16..=16_384).contains(&side) => Ok(Some(side)),
        _ => Err("Longest side: whole pixels, like 1280"),
    }
}

/// Where the files go, settled: a preset with Custom's settings filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub label: &'static str,
    /// See `Preset::suffix`.
    pub suffix: &'static str,
    pub format: Format,
    pub fit: Fit,
    pub bounds: Bounds,
    pub max_seconds: Option<u32>,
}

impl Target {
    /// `preset`, with `custom` for Custom, and no more than `cap` on the
    /// short side when the user chose a lower resolution.
    pub fn new(preset: &Preset, custom: &Custom, cap: Option<u32>) -> Target {
        let mut target = Target {
            label: preset.label,
            suffix: preset.suffix,
            format: preset.format,
            fit: preset.fit,
            bounds: preset.bounds,
            max_seconds: preset.max_seconds,
        };
        if preset.id == PresetId::Custom {
            target.format = custom.format;
            target.fit = match custom.size_mb {
                Some(mb) if custom.format.takes_size() => Fit::Size((mb * MB as f64) as u64),
                _ => Fit::Quality { max_bytes: None },
            };
            target.bounds = Bounds {
                longest: custom.longest,
                shortest: None,
            };
            target.max_seconds = custom.format.max_seconds();
        }
        target.bounds = target.bounds.capped(cap);
        target
    }
}

/// The picture of a file, as shown: an upright phone clip is taller than
/// wide even when it is stored the other way with a rotation.
#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub width: u32,
    pub height: u32,
    pub codec: String,
    pub kbps: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    pub codec: String,
    pub kbps: Option<u32>,
}

/// What ffprobe says about a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    /// In seconds.
    pub duration: Option<f64>,
    pub bytes: Option<u64>,
    /// The picture; a cover picture of a song does not count.
    pub video: Option<Video>,
    pub audio: Option<Audio>,
    /// A picture rather than a clip: an image file.
    pub still: bool,
}

impl Probe {
    /// The facts in a line: "0:08 · 1920x1080 · 347.8 KB".
    pub fn facts(&self) -> String {
        let mut parts = Vec::new();
        if !self.still
            && let Some(seconds) = self.duration
        {
            parts.push(clock(seconds));
        }
        match &self.video {
            Some(video) => parts.push(format!("{}x{}", video.width, video.height)),
            None => parts.push("sound only".to_string()),
        }
        if self.video.is_some() && !self.still && self.audio.is_none() {
            parts.push("no sound".to_string());
        }
        if let Some(bytes) = self.bytes {
            parts.push(viewer::format_size(bytes));
        }
        parts.join(" · ")
    }
}

/// A length for people: "0:08", "2:20", "1:02:03".
pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.).round() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// ffprobe's arguments for `input`: JSON on its output, errors only on its
/// error output. The name is one argument, behind `file:`, so it can never
/// read as an option or a protocol.
pub fn ffprobe_args(input: &str) -> Vec<String> {
    let mut args = strings(&[
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        "-i",
    ]);
    args.push(format!("file:{input}"));
    args
}

/// Reads what ffprobe printed (`ffprobe_args`).
pub fn parse_probe(json: &str) -> Result<Probe, String> {
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("ffprobe's answer was not JSON: {error}"))?;
    let format = &value["format"];
    let streams: &[Value] = value["streams"].as_array().map_or(&[], Vec::as_slice);
    let picture = streams.iter().find(|stream| {
        stream["codec_type"] == "video" && stream["disposition"]["attached_pic"].as_i64() != Some(1)
    });
    let sound = streams.iter().find(|stream| stream["codec_type"] == "audio");
    if picture.is_none() && sound.is_none() {
        return Err("ffprobe found no picture and no sound in it.".to_string());
    }
    let duration = number(&format["duration"])
        .or_else(|| {
            streams
                .iter()
                .filter_map(|stream| number(&stream["duration"]))
                .reduce(f64::max)
        })
        .filter(|seconds| seconds.is_finite() && *seconds > 0.);
    let video = picture.and_then(|stream| {
        let (width, height) = (stream["width"].as_u64()? as u32, stream["height"].as_u64()? as u32);
        // Stored sideways with a quarter turn: shown the other way round.
        let (width, height) = if quarter_turn(stream) { (height, width) } else { (width, height) };
        Some(Video {
            width,
            height,
            codec: stream["codec_name"].as_str().unwrap_or("").to_string(),
            kbps: kbps(&stream["bit_rate"]),
        })
    });
    let audio = sound.map(|stream| Audio {
        codec: stream["codec_name"].as_str().unwrap_or("").to_string(),
        kbps: kbps(&stream["bit_rate"]),
    });
    let format_name = format["format_name"].as_str().unwrap_or("");
    let still = video.is_some()
        && (format_name.ends_with("_pipe") || format_name == "image2" || duration.is_none());
    Ok(Probe {
        duration,
        bytes: number(&format["size"]).map(|bytes| bytes as u64),
        video,
        audio,
        still,
    })
}

/// A number ffprobe wrote as a string or a number.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::String(text) => text.trim().parse().ok(),
        Value::Number(number) => number.as_f64(),
        _ => None,
    }
}

fn kbps(value: &Value) -> Option<u32> {
    number(value)
        .filter(|bits| *bits > 0.)
        .map(|bits| (bits / 1000.).round() as u32)
}

/// Whether a stream is stored a quarter turn from how it shows: in its
/// display matrix (newer ffprobe) or its `rotate` tag (older).
fn quarter_turn(stream: &Value) -> bool {
    let from_matrix = stream["side_data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|side| number(&side["rotation"]));
    let rotation = from_matrix.or_else(|| number(&stream["tags"]["rotate"]));
    rotation.is_some_and(|degrees| (degrees.round() as i64).rem_euclid(180) == 90)
}

/// How the picture of an output is encoded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VideoRate {
    /// At this bit rate, in kbps, in two passes: for a size target.
    Bitrate(u32),
    /// At x264's `crf`, never over `max_kbps`.
    Quality { crf: u8, max_kbps: u32 },
    /// A GIF or a still: no bit rate.
    Frames,
}

/// How big the output will be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estimate {
    About(u64),
    UpTo(u64),
    Unknown,
}

/// How a file becomes the target.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub format: Format,
    /// The picture's size in and out; `None` for sound only.
    pub size_in: Option<(u32, u32)>,
    pub size_out: Option<(u32, u32)>,
    /// `None` for sound only.
    pub video: Option<VideoRate>,
    /// `None`: no sound in the output.
    pub audio_kbps: Option<u32>,
    /// The source's length, in seconds.
    pub duration: Option<f64>,
    /// A still made from a clip: its first frame.
    pub first_frame: bool,
    pub estimate: Estimate,
}

impl Plan {
    /// How many times ffmpeg runs.
    pub fn passes(&self) -> usize {
        match self.video {
            Some(VideoRate::Bitrate(_)) => 2,
            _ => 1,
        }
    }

    /// The plan in plain words: "1080p -> 720p, about 9.6 MB, MP4".
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        match (self.size_in, self.size_out) {
            (Some(from), Some(to)) => {
                let side = |(width, height): (u32, u32)| match self.format {
                    Format::Webp | Format::Jpeg => format!("{width}x{height}"),
                    _ => format!("{}p", width.min(height)),
                };
                if from == to {
                    parts.push(side(to));
                } else {
                    parts.push(format!("{} -> {}", side(from), side(to)));
                }
            }
            _ => parts.push("Sound only".to_string()),
        }
        if self.format == Format::Gif {
            parts.push(format!("{GIF_FPS} fps"));
        }
        if self.first_frame {
            parts.push("first frame".to_string());
        }
        if self.format == Format::Mp3
            && let Some(kbps) = self.audio_kbps
        {
            parts.push(format!("{kbps} kbps"));
        }
        match self.estimate {
            Estimate::About(bytes) => parts.push(format!("about {}", viewer::format_size(bytes))),
            Estimate::UpTo(bytes) => parts.push(format!("up to {}", viewer::format_size(bytes))),
            Estimate::Unknown => {}
        }
        parts.push(self.format.label().to_string());
        parts.join(", ")
    }
}

/// Why a file cannot become the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unfit {
    /// The target is a picture or a video; the file has no picture.
    NoPicture,
    /// The target is sound; the file has none.
    NoSound,
    /// The target moves; the file is a still picture.
    Still,
    /// ffprobe gave no length, so no size can be planned.
    NoDuration,
    /// Longer than the target takes, in seconds.
    TooLong { max: u32, actual: f64 },
    /// The size leaves only `kbps` for the picture, too little at `at`
    /// lines (`None` for sound); `try_at` is a height where it would do.
    TooSmall {
        kbps: u32,
        at: Option<u32>,
        try_at: Option<u32>,
    },
}

impl Unfit {
    /// Why, in plain words, with what to do instead.
    pub fn describe(&self, target: &Target) -> String {
        match *self {
            Unfit::NoPicture => "No picture in this file. MP3 takes its sound.".to_string(),
            Unfit::NoSound => "No sound in this file.".to_string(),
            Unfit::Still => "A still picture: choose WebP or JPEG.".to_string(),
            Unfit::NoDuration => "ffprobe gave no length, so no size can be planned.".to_string(),
            Unfit::TooLong { max, actual } => format!(
                "Runs {}; {} takes up to {}. Shorten it first.",
                clock(actual.ceil()),
                target.label,
                clock(max as f64)
            ),
            Unfit::TooSmall { at: None, .. } => {
                "Too long for this size, even as small as MP3 goes. Choose a bigger size.".to_string()
            }
            Unfit::TooSmall {
                kbps,
                at: Some(at),
                try_at: Some(lower),
            } => format!(
                "Too long for this size at {at}p: about {kbps} kbps would look smeared. Try {lower}p."
            ),
            Unfit::TooSmall { .. } => {
                "Too long for this size, even small. Choose a bigger size or a shorter clip.".to_string()
            }
        }
    }
}

/// How `probe`'s file becomes `target`, or why it cannot.
pub fn plan(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    match target.format {
        Format::Mp3 => plan_sound(probe, target),
        Format::Mp4 => plan_video(probe, target),
        Format::Gif | Format::Webp | Format::Jpeg => plan_picture(probe, target),
    }
}

/// Kbps a file of `bytes` has for `seconds`, less the margin.
fn budget_kbps(bytes: u64, seconds: f64) -> f64 {
    bytes as f64 * 8. * SIZE_MARGIN / seconds / 1000.
}

/// Bytes `kbps` makes in `seconds`.
fn bytes_for(kbps: u32, seconds: f64) -> u64 {
    (kbps as f64 * 1000. / 8. * seconds) as u64
}

fn check_length(probe: &Probe, target: &Target) -> Result<(), Unfit> {
    match (target.max_seconds, probe.duration) {
        (Some(max), Some(actual)) if actual > max as f64 + 0.01 => Err(Unfit::TooLong { max, actual }),
        _ => Ok(()),
    }
}

fn plan_sound(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    if probe.audio.is_none() {
        return Err(Unfit::NoSound);
    }
    check_length(probe, target)?;
    let kbps = match target.fit {
        Fit::Size(bytes) => {
            let seconds = probe.duration.ok_or(Unfit::NoDuration)?;
            let budget = budget_kbps(bytes, seconds);
            MP3_RATES
                .into_iter()
                .rev()
                .find(|rate| *rate as f64 <= budget)
                .ok_or(Unfit::TooSmall {
                    kbps: budget as u32,
                    at: None,
                    try_at: None,
                })?
        }
        Fit::Quality { .. } => MP3_KBPS,
    };
    Ok(Plan {
        format: Format::Mp3,
        size_in: None,
        size_out: None,
        video: None,
        audio_kbps: Some(kbps),
        duration: probe.duration,
        first_frame: false,
        estimate: probe
            .duration
            .map_or(Estimate::Unknown, |seconds| Estimate::About(bytes_for(kbps, seconds))),
    })
}

/// Too little for the picture at `short` lines: says so, with the biggest
/// lower height where `kbps` would do.
fn too_small(kbps: f64, short: u32) -> Unfit {
    let try_at = STEP_DOWN
        .into_iter()
        .filter(|height| *height < short)
        .find(|height| kbps >= floor_kbps(*height) as f64);
    Unfit::TooSmall {
        kbps: kbps.max(0.) as u32,
        at: Some(short),
        try_at,
    }
}

fn plan_video(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    let video = probe.video.as_ref().ok_or(Unfit::NoPicture)?;
    if probe.still {
        return Err(Unfit::Still);
    }
    check_length(probe, target)?;
    let size_in = (video.width, video.height);
    let size_out = target.bounds.fit(video.width, video.height, true);
    let short = size_out.0.min(size_out.1);
    let has_sound = probe.audio.is_some();
    let (rate, audio, estimate) = match target.fit {
        Fit::Size(bytes) => {
            let seconds = probe.duration.ok_or(Unfit::NoDuration)?;
            let budget = budget_kbps(bytes, seconds);
            let audio = has_sound.then_some(if budget < TIGHT_BUDGET_KBPS {
                AUDIO_KBPS_TIGHT
            } else {
                AUDIO_KBPS
            });
            let room = budget - audio.unwrap_or(0) as f64;
            if room < floor_kbps(short) as f64 {
                return Err(too_small(room, short));
            }
            let mut kbps = (room as u32).min(ceiling_kbps(short));
            // Never much bigger than the source: a light file stays light.
            if let Some(source) = video.kbps {
                kbps = kbps.min(source.max(floor_kbps(short)));
            }
            let bytes = bytes_for(kbps + audio.unwrap_or(0), seconds);
            (VideoRate::Bitrate(kbps), audio, Estimate::About(bytes))
        }
        Fit::Quality { max_bytes } => {
            let audio = has_sound.then_some(AUDIO_KBPS);
            let mut max = ceiling_kbps(short);
            if let (Some(limit), Some(seconds)) = (max_bytes, probe.duration) {
                let room = budget_kbps(limit, seconds) - audio.unwrap_or(0) as f64;
                if room < floor_kbps(short) as f64 {
                    return Err(too_small(room, short));
                }
                max = max.min(room as u32);
            }
            // The cap holds on average: its buffer (twice the rate, see
            // `ffmpeg_args`) can come on top.
            let estimate = probe.duration.map_or(Estimate::Unknown, |seconds| {
                Estimate::UpTo(bytes_for(max + audio.unwrap_or(0), seconds) + bytes_for(max, 2.))
            });
            let rate = VideoRate::Quality {
                crf: QUALITY_CRF,
                max_kbps: max,
            };
            (rate, audio, estimate)
        }
    };
    Ok(Plan {
        format: Format::Mp4,
        size_in: Some(size_in),
        size_out: Some(size_out),
        video: Some(rate),
        audio_kbps: audio,
        duration: probe.duration,
        first_frame: false,
        estimate,
    })
}

fn plan_picture(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    let video = probe.video.as_ref().ok_or(Unfit::NoPicture)?;
    if target.format == Format::Gif {
        if probe.still {
            return Err(Unfit::Still);
        }
        check_length(probe, target)?;
    }
    let size_out = target.bounds.fit(video.width, video.height, false);
    Ok(Plan {
        format: target.format,
        size_in: Some((video.width, video.height)),
        size_out: Some(size_out),
        video: Some(VideoRate::Frames),
        audio_kbps: None,
        duration: probe.duration,
        first_frame: target.format != Format::Gif && !probe.still,
        estimate: Estimate::Unknown,
    })
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| arg.to_string()).collect()
}

/// The ffmpeg runs of a plan, in order: two for a size target (the first
/// only measures), one otherwise. Each is the exact list of arguments, to
/// hand to the program as they are, never through a shell.
///
/// `input` and `output` are absolute paths. Each is one argument, behind
/// `file:`, so no name can read as an option or a protocol or be split.
/// `-n`: an output that exists is never written over. `passlog` is where
/// the two-pass logs go (a path and the start of a name).
pub fn ffmpeg_args(plan: &Plan, input: &str, output: &str, passlog: &str) -> Vec<Vec<String>> {
    let head = || {
        let mut args = strings(&[
            "-hide_banner",
            "-nostdin",
            "-nostats",
            "-loglevel",
            "error",
            "-progress",
            "pipe:1",
            "-n",
            "-i",
        ]);
        args.push(format!("file:{input}"));
        args
    };
    let output = format!("file:{output}");
    let scale = match (plan.size_in, plan.size_out) {
        (Some(from), Some(to)) if from != to => Some(format!("scale={}:{}", to.0, to.1)),
        _ => None,
    };
    let filter = |args: &mut Vec<String>| {
        if let Some(scale) = &scale {
            args.extend(["-vf".to_string(), scale.clone()]);
        }
    };
    let ending = |args: &mut Vec<String>| {
        args.extend(["-f".to_string(), plan.format.muxer().to_string(), output.clone()]);
    };

    match plan.format {
        Format::Mp4 => {
            let x264 = strings(&["-c:v", "libx264", "-preset", "medium", "-pix_fmt", "yuv420p"]);
            let sound = match plan.audio_kbps {
                Some(kbps) => {
                    let mut sound = strings(&["-map", "0:a:0", "-c:a", "aac", "-b:a"]);
                    sound.push(format!("{kbps}k"));
                    sound
                }
                None => strings(&["-an"]),
            };
            let finish = |args: &mut Vec<String>| {
                args.extend(sound.iter().cloned());
                args.extend(strings(&["-movflags", "+faststart"]));
                ending(args);
            };
            match plan.video {
                Some(VideoRate::Bitrate(kbps)) => {
                    let pass = |number: &str| {
                        let mut args = head();
                        args.extend(strings(&["-map", "0:V:0"]));
                        filter(&mut args);
                        args.extend(x264.iter().cloned());
                        // The cap keeps x264 on the rate where its second
                        // pass would misjudge a clip (by 40% on pure noise).
                        args.extend([
                            "-b:v".to_string(),
                            format!("{kbps}k"),
                            "-maxrate".to_string(),
                            format!("{kbps}k"),
                            "-bufsize".to_string(),
                            format!("{}k", kbps * 2),
                        ]);
                        args.extend(strings(&["-pass", number, "-passlogfile", passlog]));
                        args
                    };
                    let mut first = pass("1");
                    first.extend(strings(&["-an", "-f", "null", "-"]));
                    let mut second = pass("2");
                    finish(&mut second);
                    vec![first, second]
                }
                rate => {
                    let (crf, max) = match rate {
                        Some(VideoRate::Quality { crf, max_kbps }) => (crf, max_kbps),
                        _ => (QUALITY_CRF, ceiling_kbps(1080)),
                    };
                    let mut args = head();
                    args.extend(strings(&["-map", "0:V:0"]));
                    filter(&mut args);
                    args.extend(x264);
                    args.extend([
                        "-crf".to_string(),
                        crf.to_string(),
                        "-maxrate".to_string(),
                        format!("{max}k"),
                        "-bufsize".to_string(),
                        format!("{}k", max * 2),
                    ]);
                    finish(&mut args);
                    vec![args]
                }
            }
        }
        Format::Gif => {
            let (width, height) = plan.size_out.unwrap_or((480, 270));
            let mut args = head();
            args.extend(strings(&["-map", "0:V:0", "-vf"]));
            args.push(format!(
                "fps={GIF_FPS},scale={width}:{height}:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse"
            ));
            args.extend(strings(&["-loop", "0"]));
            ending(&mut args);
            vec![args]
        }
        Format::Mp3 => {
            let mut args = head();
            args.extend(strings(&["-map", "0:a:0", "-c:a", "libmp3lame", "-b:a"]));
            args.push(format!("{}k", plan.audio_kbps.unwrap_or(MP3_KBPS)));
            ending(&mut args);
            vec![args]
        }
        Format::Webp | Format::Jpeg => {
            let mut args = head();
            args.extend(strings(&["-map", "0:V:0"]));
            filter(&mut args);
            args.extend(strings(&["-frames:v", "1"]));
            if plan.format == Format::Webp {
                args.extend(strings(&["-c:v", "libwebp", "-quality"]));
                args.push(WEBP_QUALITY.to_string());
            } else {
                args.extend(strings(&["-c:v", "mjpeg", "-q:v"]));
                args.push(JPEG_QUALITY.to_string());
                args.extend(strings(&["-update", "1"]));
            }
            ending(&mut args);
            vec![args]
        }
    }
}

/// The output's name for a source called `source` (with its extension):
/// "clip discord.mp4", and from the second try on a number: "clip discord
/// 2.mp4".
pub fn output_name(source: &str, suffix: &str, format: Format, n: u32) -> String {
    let stem = match source.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => source,
    };
    let stem: String = stem.chars().take(MAX_STEM_CHARS).collect();
    let stem = stem.trim_end_matches([' ', '.']);
    let mut name = if stem.is_empty() { "file".to_string() } else { stem.to_string() };
    if !suffix.is_empty() {
        name.push(' ');
        name.push_str(suffix);
    }
    if n > 1 {
        name.push_str(&format!(" {n}"));
    }
    format!("{name}.{}", format.extension())
}

/// The first `output_name` that is not `taken`.
pub fn free_output_name(
    source: &str,
    suffix: &str,
    format: Format,
    taken: impl Fn(&str) -> bool,
) -> Option<String> {
    (1..=9999)
        .map(|n| output_name(source, suffix, format, n))
        .find(|name| !taken(name))
}

/// Reads ffmpeg's `-progress` lines: `key=value`, a block at a time, each
/// block ending in `progress=continue` or `progress=end`.
#[derive(Debug, Default)]
pub struct ProgressReader {
    seconds: f64,
}

impl ProgressReader {
    /// Takes one line. At the end of a block: how many seconds of the
    /// output are done.
    pub fn line(&mut self, line: &str) -> Option<f64> {
        let (key, value) = line.trim().split_once('=')?;
        match key {
            // Microseconds under both names (the second is misnamed).
            "out_time_us" | "out_time_ms" => {
                if let Ok(micros) = value.trim().parse::<i64>()
                    && micros >= 0
                {
                    self.seconds = micros as f64 / 1_000_000.;
                }
                None
            }
            "progress" => Some(self.seconds),
            _ => None,
        }
    }
}

/// How far a job is, 0 to 1: in pass `pass` (from 0) of `passes`, at
/// `seconds` into a clip of `duration`. `None` without a length.
pub fn job_fraction(seconds: f64, duration: Option<f64>, pass: usize, passes: usize) -> Option<f32> {
    let duration = duration.filter(|duration| *duration > 0.)?;
    let passes = passes.max(1);
    let within = (seconds / duration).clamp(0., 1.);
    Some(((pass.min(passes - 1) as f64 + within) / passes as f64) as f32)
}

/// Whether ffmpeg said it would not write over a file that is there.
pub fn refused_overwrite(stderr: &[String]) -> bool {
    stderr.iter().any(|line| line.contains("already exists"))
}

/// How a last run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The output, this many bytes.
    Done(u64),
    /// With ffmpeg's last lines.
    Failed(Vec<String>),
}

/// How the run that writes the output ended. ffmpeg exits with success
/// even when it refuses to write over a file, so the output has to be there
/// and hold something too.
pub fn ending(exit_ok: bool, stderr: &[String], output_bytes: Option<u64>) -> Ending {
    match output_bytes {
        Some(bytes) if exit_ok && bytes > 0 && !refused_overwrite(stderr) => Ending::Done(bytes),
        _ if stderr.is_empty() => Ending::Failed(vec!["ffmpeg stopped without saying why.".to_string()]),
        _ => Ending::Failed(stderr.to_vec()),
    }
}

/// A size target in the MB the sites count: "10 MB", "24.5 MB".
pub fn mb(bytes: u64) -> String {
    let mb = bytes as f64 / MB as f64;
    if mb.fract() == 0. {
        format!("{mb} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

/// What a finished job weighs against its source: "92% smaller".
pub fn saving(bytes: u64, source: Option<u64>) -> Option<String> {
    let source = source.filter(|source| *source > 0)?;
    let change = (bytes as f64 - source as f64) / source as f64 * 100.;
    let percent = change.abs().round() as u64;
    Some(if percent == 0 {
        "about the same size".to_string()
    } else if change < 0. {
        format!("{percent}% smaller")
    } else {
        format!("{percent}% larger")
    })
}

/// Where a job is.
#[derive(Clone, Debug, PartialEq)]
pub enum JobState {
    Waiting,
    Running {
        /// Where it writes, once chosen.
        output: Option<PathBuf>,
        /// 0 to 1; `None` while unknown.
        done: Option<f32>,
        /// From 0.
        pass: usize,
        passes: usize,
    },
    Done {
        output: PathBuf,
        bytes: u64,
    },
    /// With ffmpeg's last lines.
    Failed(Vec<String>),
    Cancelled,
}

impl JobState {
    pub fn is_finished(&self) -> bool {
        matches!(self, JobState::Done { .. } | JobState::Failed(_) | JobState::Cancelled)
    }
}

/// One file on its way to one target.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: u64,
    pub source: PathBuf,
    /// The source's file name.
    pub name: String,
    pub source_bytes: Option<u64>,
    pub target: Target,
    pub plan: Plan,
    /// The open folder when it was queued: the output goes to its
    /// `exports/`.
    pub folder: PathBuf,
    pub state: JobState,
}

impl Job {
    /// The size target an output of `bytes` missed, if it did: the encoder
    /// can miss a rate, and the user has to know before uploading.
    pub fn missed_size(&self, bytes: u64) -> Option<u64> {
        match self.target.fit {
            Fit::Size(limit) if bytes > limit => Some(limit),
            _ => None,
        }
    }

    /// What it became, for the Log panel.
    pub fn log_line(&self, output_rel: &str) -> String {
        match &self.state {
            JobState::Done { bytes, .. } => {
                let saving = saving(*bytes, self.source_bytes)
                    .map(|saving| format!(", {saving}"))
                    .unwrap_or_default();
                let missed = self
                    .missed_size(*bytes)
                    .map(|limit| format!(", over the {} target", mb(limit)))
                    .unwrap_or_default();
                format!(
                    "Converted {} ({}) to {output_rel}: {}{saving}{missed}",
                    self.name,
                    self.target.label,
                    viewer::format_size(*bytes)
                )
            }
            JobState::Failed(lines) => format!(
                "Could not convert {} ({}): {}",
                self.name,
                self.target.label,
                lines.last().map_or("ffmpeg failed.", String::as_str)
            ),
            JobState::Cancelled => format!("Cancelled converting {} ({})", self.name, self.target.label),
            JobState::Waiting | JobState::Running { .. } => {
                format!("Converting {} ({})", self.name, self.target.label)
            }
        }
    }
}

/// The jobs, in the order they were added; one runs at a time.
#[derive(Debug, Default)]
pub struct Queue {
    jobs: Vec<Job>,
    next_id: u64,
}

impl Queue {
    /// Adds `job` to the end, waiting, with an id of its own.
    pub fn push(&mut self, mut job: Job) -> u64 {
        self.next_id += 1;
        job.id = self.next_id;
        job.state = JobState::Waiting;
        self.jobs.push(job);
        self.next_id
    }

    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub fn get(&self, id: u64) -> Option<&Job> {
        self.jobs.iter().find(|job| job.id == id)
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// The job that runs.
    pub fn running(&self) -> Option<u64> {
        self.jobs
            .iter()
            .find(|job| matches!(job.state, JobState::Running { .. }))
            .map(|job| job.id)
    }

    /// The job to start now: the first that waits, while none runs.
    pub fn next(&self) -> Option<u64> {
        if self.running().is_some() {
            return None;
        }
        self.jobs
            .iter()
            .find(|job| job.state == JobState::Waiting)
            .map(|job| job.id)
    }

    /// Moves job `id` on. False for an unknown id, and for a job that has
    /// finished: what it became stays.
    pub fn set(&mut self, id: u64, state: JobState) -> bool {
        match self.jobs.iter_mut().find(|job| job.id == id) {
            Some(job) if !job.state.is_finished() => {
                job.state = state;
                true
            }
            _ => false,
        }
    }

    /// Cancels a job that has not started. False for any other.
    pub fn cancel_waiting(&mut self, id: u64) -> bool {
        match self.jobs.iter_mut().find(|job| job.id == id) {
            Some(job) if job.state == JobState::Waiting => {
                job.state = JobState::Cancelled;
                true
            }
            _ => false,
        }
    }

    pub fn has_finished(&self) -> bool {
        self.jobs.iter().any(|job| job.state.is_finished())
    }

    /// Drops the finished jobs from the list.
    pub fn clear_finished(&mut self) -> bool {
        let before = self.jobs.len();
        self.jobs.retain(|job| !job.state.is_finished());
        self.jobs.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ffprobe 8.1 on a 1920x1080 8 s H.264 clip with AAC sound, cut down
    /// to the fields read.
    const CLIP: &str = r#"{
        "streams": [
            {"index": 0, "codec_name": "h264", "codec_type": "video", "width": 1920, "height": 1080,
             "duration": "8.000000", "bit_rate": "216782", "disposition": {"default": 1, "attached_pic": 0},
             "tags": {"language": "und"}},
            {"index": 1, "codec_name": "aac", "codec_type": "audio", "sample_rate": "44100",
             "duration": "8.000000", "bit_rate": "128833", "disposition": {"default": 1, "attached_pic": 0}}
        ],
        "format": {"filename": "clip.mp4", "nb_streams": 2, "format_name": "mov,mp4,m4a,3gp,3g2,mj2",
                   "duration": "8.000000", "size": "356103", "bit_rate": "356103"}
    }"#;

    /// A PNG picture.
    const PHOTO: &str = r#"{
        "streams": [{"index": 0, "codec_name": "png", "codec_type": "video", "width": 1600, "height": 1200,
                     "disposition": {"attached_pic": 0}}],
        "format": {"filename": "photo.png", "format_name": "png_pipe", "size": "12127"}
    }"#;

    /// An MP3 with a cover picture.
    const SONG: &str = r#"{
        "streams": [
            {"codec_name": "mp3", "codec_type": "audio", "bit_rate": "128000", "duration": "8.0",
             "disposition": {"attached_pic": 0}},
            {"codec_name": "mjpeg", "codec_type": "video", "width": 1600, "height": 1200,
             "disposition": {"attached_pic": 1}}
        ],
        "format": {"format_name": "mp3", "duration": "8.045714", "size": "121392"}
    }"#;

    /// An upright phone clip, stored 1920x1080 with a quarter turn.
    const UPRIGHT: &str = r#"{
        "streams": [{"codec_name": "h264", "codec_type": "video", "width": 1920, "height": 1080,
                     "side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}],
                     "disposition": {"attached_pic": 0}}],
        "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2", "duration": "12.5", "size": "9000000"}
    }"#;

    fn probe(json: &str) -> Probe {
        parse_probe(json).unwrap()
    }

    fn clip(seconds: f64, width: u32, height: u32) -> Probe {
        Probe {
            duration: Some(seconds),
            bytes: Some(100 * MB),
            video: Some(Video {
                width,
                height,
                codec: "h264".into(),
                kbps: None,
            }),
            audio: Some(Audio {
                codec: "aac".into(),
                kbps: Some(128),
            }),
            still: false,
        }
    }

    fn target(id: PresetId) -> Target {
        Target::new(preset(id), &Custom::default(), None)
    }

    #[test]
    fn presets_are_unique_and_named_for_files() {
        let mut ids = std::collections::HashSet::new();
        for preset in PRESETS {
            assert!(ids.insert(preset.id), "{:?}", preset.id);
            assert!(!preset.label.is_empty());
            assert!(
                preset.suffix.chars().all(|c| c.is_ascii_lowercase()),
                "{}",
                preset.suffix
            );
            assert_eq!(super::preset(preset.id), preset);
        }
        assert_eq!(PRESETS.len(), 9);
        assert_eq!(preset(PresetId::Discord).fit, Fit::Size(10 * MB));
        assert_eq!(preset(PresetId::X).max_seconds, Some(140));
        assert_eq!(PRESETS.last().unwrap().id, PresetId::Custom);
    }

    #[test]
    fn ffprobe_facts_are_read() {
        let clip = probe(CLIP);
        assert_eq!(clip.duration, Some(8.));
        assert_eq!(clip.bytes, Some(356_103));
        let video = clip.video.as_ref().unwrap();
        assert_eq!((video.width, video.height, video.kbps), (1920, 1080, Some(217)));
        assert_eq!(video.codec, "h264");
        assert_eq!(clip.audio.as_ref().unwrap().codec, "aac");
        assert!(!clip.still);
        assert_eq!(clip.facts(), "0:08 · 1920x1080 · 347.8 KB");

        let photo = probe(PHOTO);
        assert!(photo.still);
        assert_eq!(photo.duration, None);
        assert!(photo.audio.is_none());
        assert_eq!(photo.facts(), "1600x1200 · 11.8 KB");

        // The cover of a song is not its picture.
        let song = probe(SONG);
        assert!(song.video.is_none() && !song.still);
        assert_eq!(song.audio.as_ref().unwrap().kbps, Some(128));
        assert_eq!(song.facts(), "0:08 · sound only · 118.5 KB");
    }

    #[test]
    fn an_upright_phone_clip_is_taller_than_wide() {
        let upright = probe(UPRIGHT);
        let video = upright.video.as_ref().unwrap();
        assert_eq!((video.width, video.height), (1080, 1920));
        assert_eq!(upright.facts(), "0:13 · 1080x1920 · no sound · 8.6 MB");
        // An older ffprobe's tag says the same.
        let tagged = UPRIGHT
            .replace(r#""side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}],"#, "")
            .replace(r#""disposition""#, r#""tags": {"rotate": "270"}, "disposition""#);
        let video = probe(&tagged).video.unwrap();
        assert_eq!((video.width, video.height), (1080, 1920));
    }

    #[test]
    fn what_ffprobe_cannot_read_is_said() {
        assert!(parse_probe("not json").is_err());
        assert!(parse_probe(r#"{"streams": [], "format": {}}"#).is_err());
        // A stream without its size counts as no picture.
        let odd = r#"{"streams": [{"codec_type": "video"}, {"codec_type": "audio"}], "format": {"duration": "N/A"}}"#;
        let odd = probe(odd);
        assert!(odd.video.is_none() && odd.audio.is_some());
        assert_eq!(odd.duration, None);
    }

    #[test]
    fn lengths_read_like_a_clock() {
        assert_eq!(clock(8.), "0:08");
        assert_eq!(clock(140.), "2:20");
        assert_eq!(clock(59.6), "1:00");
        assert_eq!(clock(3723.), "1:02:03");
        assert_eq!(clock(-3.), "0:00");
    }

    #[test]
    fn pictures_shrink_to_fit_and_never_grow() {
        let fit = |bounds: Bounds, w, h, even| bounds.fit(w, h, even);
        let hd = Bounds::within(1920, 1080);
        assert_eq!(fit(hd, 1920, 1080, true), (1920, 1080));
        assert_eq!(fit(hd, 3840, 2160, true), (1920, 1080));
        // Upright: the long side is the height.
        assert_eq!(fit(hd, 2160, 3840, true), (1080, 1920));
        // Small stays small.
        assert_eq!(fit(hd, 640, 360, true), (640, 360));
        // Odd sides become even for H.264, and only then.
        assert_eq!(fit(Bounds::ANY, 1281, 721, true), (1280, 720));
        assert_eq!(fit(Bounds::ANY, 1281, 721, false), (1281, 721));
        // The short side caps too: 720p.
        assert_eq!(fit(Bounds::ANY.capped(Some(720)), 1920, 1080, true), (1280, 720));
        assert_eq!(fit(hd.capped(Some(480)), 1080, 1920, true), (480, 852));
        // A wider limit does not loosen a tighter one.
        assert_eq!(hd.capped(Some(1440)).shortest, Some(1080));
        assert_eq!(fit(Bounds { longest: Some(480), shortest: None }, 1920, 1080, false), (480, 270));
    }

    #[test]
    fn custom_fields_read_plain_numbers() {
        assert_eq!(parse_mb(""), Ok(None));
        assert_eq!(parse_mb(" 8 "), Ok(Some(8.)));
        assert_eq!(parse_mb("24,5"), Ok(Some(24.5)));
        assert_eq!(parse_mb("25 MB"), Ok(Some(25.)));
        assert!(parse_mb("lots").is_err());
        assert!(parse_mb("0").is_err());
        assert!(parse_mb("-3").is_err());
        assert_eq!(parse_side(""), Ok(None));
        assert_eq!(parse_side("1280"), Ok(Some(1280)));
        assert_eq!(parse_side("720px"), Ok(Some(720)));
        assert!(parse_side("12.5").is_err());
        assert!(parse_side("4").is_err());
    }

    #[test]
    fn custom_settings_make_the_target() {
        let custom = Custom {
            size_mb: Some(25.),
            longest: Some(1280),
            format: Format::Mp4,
        };
        let target = Target::new(preset(PresetId::Custom), &custom, None);
        assert_eq!(target.fit, Fit::Size(25 * MB));
        assert_eq!(target.bounds, Bounds { longest: Some(1280), shortest: None });
        assert_eq!(target.suffix, "custom");
        // A size cannot steer a picture: it is made as well as it goes.
        let webp = Custom { format: Format::Webp, ..custom };
        let target = Target::new(preset(PresetId::Custom), &webp, None);
        assert_eq!(target.fit, Fit::Quality { max_bytes: None });
        // Custom's fields do not touch the other presets.
        assert_eq!(Target::new(preset(PresetId::X), &custom, None), target_of_x());
        // A chosen lower resolution caps any preset.
        let capped = Target::new(preset(PresetId::Discord), &Custom::default(), Some(480));
        assert_eq!(capped.bounds.shortest, Some(480));
    }

    fn target_of_x() -> Target {
        target(PresetId::X)
    }

    #[test]
    fn a_clip_that_fits_discord_is_planned_in_two_passes() {
        let plan = plan(&clip(40., 1920, 1080), &target(PresetId::Discord)).unwrap();
        assert_eq!(plan.size_out, Some((1920, 1080)));
        assert_eq!(plan.passes(), 2);
        let Some(VideoRate::Bitrate(kbps)) = plan.video else { panic!("{plan:?}") };
        // 10 MB less the margin over 40 s is 1900 kbps; 128 of it is sound.
        assert_eq!(plan.audio_kbps, Some(128));
        assert_eq!(kbps, 1772);
        let Estimate::About(bytes) = plan.estimate else { panic!() };
        assert!(bytes < 10 * MB, "{bytes}");
        assert!(bytes > 9 * MB, "{bytes}");
    }

    #[test]
    fn too_little_room_suggests_a_lower_resolution_instead_of_mush() {
        // Two minutes in 10 MB: 506 kbps for the picture, too little at
        // 1080p and 720p, enough at 480p.
        let long = clip(120., 1920, 1080);
        let discord = target(PresetId::Discord);
        let unfit = plan(&long, &discord).unwrap_err();
        assert_eq!(
            unfit,
            Unfit::TooSmall {
                kbps: 505,
                at: Some(1080),
                try_at: Some(480)
            }
        );
        assert_eq!(
            unfit.describe(&discord),
            "Too long for this size at 1080p: about 505 kbps would look smeared. Try 480p."
        );
        // Taking the suggestion fits.
        let lower = Target::new(preset(PresetId::Discord), &Custom::default(), Some(480));
        let plan = plan(&long, &lower).unwrap();
        assert_eq!(plan.size_out, Some((852, 480)));
        assert_eq!(plan.describe(), "1080p -> 480p, about 9.1 MB, MP4");

        // Half an hour: nothing would do.
        let unfit = super::plan(&clip(1800., 1920, 1080), &discord).unwrap_err();
        assert!(matches!(unfit, Unfit::TooSmall { try_at: None, .. }), "{unfit:?}");
    }

    #[test]
    fn a_light_source_stays_light() {
        // The test clip's picture is 217 kbps: the plan does not blow it up
        // to what 10 MB would allow, only to what looks right at 1080p.
        let light = probe(CLIP);
        let plan = plan(&light, &target(PresetId::Discord)).unwrap();
        assert_eq!(plan.video, Some(VideoRate::Bitrate(1200)));
        assert_eq!(plan.describe(), "1080p, about 1.3 MB, MP4");
    }

    #[test]
    fn x_takes_a_quality_encode_and_refuses_long_clips() {
        let x = target(PresetId::X);
        let plan = plan(&clip(30., 3840, 2160), &x).unwrap();
        assert_eq!(plan.size_out, Some((1920, 1080)));
        assert_eq!(plan.passes(), 1);
        assert_eq!(
            plan.video,
            Some(VideoRate::Quality {
                crf: 23,
                max_kbps: 8000
            })
        );
        assert_eq!(plan.describe(), "2160p -> 1080p, up to 31.0 MB, MP4");

        let unfit = super::plan(&clip(185., 1920, 1080), &x).unwrap_err();
        assert_eq!(unfit, Unfit::TooLong { max: 140, actual: 185. });
        assert_eq!(unfit.describe(&x), "Runs 3:05; X takes up to 2:20. Shorten it first.");
        // Exactly the limit is fine.
        assert!(super::plan(&clip(140., 1920, 1080), &x).is_ok());
    }

    #[test]
    fn reels_and_tiktoks_keep_an_upright_clip_upright() {
        for id in [PresetId::Instagram, PresetId::TikTok] {
            let plan = plan(&probe(UPRIGHT), &target(id)).unwrap();
            assert_eq!(plan.size_out, Some((1080, 1920)));
            assert_eq!(plan.audio_kbps, None, "the clip has no sound");
            assert!(plan.describe().starts_with("1080p, up to"), "{}", plan.describe());
        }
        // A wide 4K clip is scaled to fit, never cropped.
        let plan = plan(&clip(10., 3840, 2160), &target(PresetId::Instagram)).unwrap();
        assert_eq!(plan.size_out, Some((1920, 1080)));
    }

    #[test]
    fn each_format_wants_its_kind_of_file() {
        let photo = probe(PHOTO);
        let song = probe(SONG);
        for id in [PresetId::Discord, PresetId::X, PresetId::Gif] {
            assert_eq!(plan(&photo, &target(id)), Err(Unfit::Still), "{id:?}");
            assert_eq!(plan(&song, &target(id)), Err(Unfit::NoPicture), "{id:?}");
        }
        assert_eq!(plan(&photo, &target(PresetId::Mp3)), Err(Unfit::NoSound));
        assert_eq!(plan(&song, &target(PresetId::Webp)), Err(Unfit::NoPicture));

        let webp = plan(&photo, &target(PresetId::Webp)).unwrap();
        assert_eq!(webp.describe(), "1600x1200, WebP");
        let jpeg = plan(&probe(CLIP), &target(PresetId::Jpeg)).unwrap();
        assert!(jpeg.first_frame);
        assert_eq!(jpeg.describe(), "1920x1080, first frame, JPEG");
        let gif = plan(&probe(CLIP), &target(PresetId::Gif)).unwrap();
        assert_eq!(gif.size_out, Some((480, 270)));
        assert_eq!(gif.describe(), "1080p -> 270p, 12 fps, GIF");
        let mp3 = plan(&song, &target(PresetId::Mp3)).unwrap();
        assert_eq!(mp3.describe(), "Sound only, 192 kbps, about 188.6 KB, MP3");
        // A video's sound alone.
        assert!(plan(&probe(CLIP), &target(PresetId::Mp3)).is_ok());
    }

    #[test]
    fn a_custom_size_picks_the_mp3_rate_that_fits() {
        let custom = Custom {
            size_mb: Some(1.),
            longest: None,
            format: Format::Mp3,
        };
        let target = Target::new(preset(PresetId::Custom), &custom, None);
        // 1 MB less the margin over 60 s is 126 kbps: 112 is the rate under it.
        let plan = plan(&clip(60., 1920, 1080), &target).unwrap();
        assert_eq!(plan.audio_kbps, Some(112));
        let unfit = super::plan(&clip(600., 1920, 1080), &target).unwrap_err();
        assert!(matches!(unfit, Unfit::TooSmall { at: None, .. }));
        assert!(unfit.describe(&target).contains("bigger size"));
    }

    #[test]
    fn a_size_needs_a_length() {
        let mut unknown = clip(60., 1920, 1080);
        unknown.duration = None;
        assert_eq!(plan(&unknown, &target(PresetId::Discord)), Err(Unfit::NoDuration));
        // Without a size it is planned, its size unknown.
        let plan = plan(&unknown, &target(PresetId::TikTok)).unwrap();
        assert_eq!(plan.estimate, Estimate::Unknown);
    }

    const IN: &str = "C:/work/-odd name 日本 \"q\".mov";
    const OUT: &str = "C:/work/exports/-odd name 日本 \"q\" discord.mp4";
    const LOG: &str = "C:/Temp/convert-1/pass";

    #[test]
    fn a_size_target_runs_ffmpeg_twice_with_exact_arguments() {
        let plan = plan(&clip(40., 3840, 2160), &target(PresetId::Discord)).unwrap();
        let runs = ffmpeg_args(&plan, IN, OUT, LOG);
        assert_eq!(runs.len(), 2);
        let head = [
            "-hide_banner", "-nostdin", "-nostats", "-loglevel", "error", "-progress", "pipe:1",
            "-n", "-i",
        ];
        let first: Vec<&str> = runs[0].iter().map(String::as_str).collect();
        let mut expected = head.to_vec();
        expected.extend([
            "file:C:/work/-odd name 日本 \"q\".mov",
            "-map", "0:V:0", "-vf", "scale=1920:1080",
            "-c:v", "libx264", "-preset", "medium", "-pix_fmt", "yuv420p", "-b:v", "1772k",
            "-maxrate", "1772k", "-bufsize", "3544k",
            "-pass", "1", "-passlogfile", LOG, "-an", "-f", "null", "-",
        ]);
        assert_eq!(first, expected);
        let second: Vec<&str> = runs[1].iter().map(String::as_str).collect();
        let mut expected = head.to_vec();
        expected.extend([
            "file:C:/work/-odd name 日本 \"q\".mov",
            "-map", "0:V:0", "-vf", "scale=1920:1080",
            "-c:v", "libx264", "-preset", "medium", "-pix_fmt", "yuv420p", "-b:v", "1772k",
            "-maxrate", "1772k", "-bufsize", "3544k",
            "-pass", "2", "-passlogfile", LOG,
            "-map", "0:a:0", "-c:a", "aac", "-b:a", "128k",
            "-movflags", "+faststart", "-f", "mp4",
            "file:C:/work/exports/-odd name 日本 \"q\" discord.mp4",
        ]);
        assert_eq!(second, expected);
    }

    #[test]
    fn no_file_name_can_read_as_an_option() {
        let photo = probe(PHOTO);
        let song = probe(SONG);
        let cases = [
            (clip(40., 1920, 1080), PresetId::Discord),
            (clip(60., 1920, 1080), PresetId::X),
            (probe(UPRIGHT), PresetId::TikTok),
            (probe(CLIP), PresetId::Gif),
            (song, PresetId::Mp3),
            (photo.clone(), PresetId::Webp),
            (photo, PresetId::Jpeg),
        ];
        for (source, id) in cases {
            let plan = plan(&source, &target(id)).unwrap();
            for args in ffmpeg_args(&plan, IN, OUT, LOG) {
                // Never written over; every name is one argument behind
                // `file:`; the container is named, not guessed.
                assert!(args.contains(&"-n".to_string()), "{id:?}");
                assert!(args.contains(&format!("file:{IN}")), "{id:?}");
                assert!(!args.iter().any(|arg| arg == IN || arg == OUT), "{id:?}");
                let f = args.iter().position(|arg| arg == "-f").unwrap();
                assert!(f + 3 == args.len(), "{id:?}: the output comes last");
            }
            let last = ffmpeg_args(&plan, IN, OUT, LOG).pop().unwrap();
            assert_eq!(last.last().unwrap(), &format!("file:{OUT}"), "{id:?}");
        }
    }

    #[test]
    fn each_format_gets_its_encoder() {
        let joined = |id: PresetId, source: &Probe| {
            let plan = plan(source, &target(id)).unwrap();
            ffmpeg_args(&plan, "in", "out", LOG).concat().join(" ")
        };
        let x = joined(PresetId::X, &clip(30., 1920, 1080));
        assert!(x.contains("-crf 23 -maxrate 8000k -bufsize 16000k"), "{x}");
        assert!(x.contains("-movflags +faststart -f mp4 file:out"), "{x}");
        assert!(!x.contains("-vf"), "nothing to scale: {x}");
        let gif = joined(PresetId::Gif, &probe(CLIP));
        assert!(gif.contains("fps=12,scale=480:270:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse"), "{gif}");
        assert!(gif.ends_with("-loop 0 -f gif file:out"), "{gif}");
        let mp3 = joined(PresetId::Mp3, &probe(SONG));
        assert!(mp3.ends_with("-map 0:a:0 -c:a libmp3lame -b:a 192k -f mp3 file:out"), "{mp3}");
        let webp = joined(PresetId::Webp, &probe(PHOTO));
        assert!(webp.ends_with("-map 0:V:0 -frames:v 1 -c:v libwebp -quality 80 -f webp file:out"), "{webp}");
        let jpeg = joined(PresetId::Jpeg, &probe(PHOTO));
        assert!(jpeg.ends_with("-frames:v 1 -c:v mjpeg -q:v 3 -update 1 -f image2 file:out"), "{jpeg}");
        // A clip without sound has none in the output either.
        let silent = joined(PresetId::TikTok, &probe(UPRIGHT));
        assert!(silent.contains(" -an "), "{silent}");
        assert_eq!(
            ffprobe_args("C:/a b.mp4"),
            ["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-i", "file:C:/a b.mp4"]
        );
    }

    #[test]
    fn outputs_are_named_from_the_source_and_never_taken() {
        assert_eq!(output_name("clip.mp4", "discord", Format::Mp4, 1), "clip discord.mp4");
        assert_eq!(output_name("clip.mp4", "discord", Format::Mp4, 2), "clip discord 2.mp4");
        assert_eq!(output_name("song.wav", "", Format::Mp3, 1), "song.mp3");
        assert_eq!(output_name("photo.PNG", "", Format::Jpeg, 3), "photo 3.jpg");
        assert_eq!(output_name("-日本 の 動画.mov", "x", Format::Mp4, 1), "-日本 の 動画 x.mp4");
        assert_eq!(output_name(".hidden", "", Format::Gif, 1), ".hidden.gif");
        assert_eq!(output_name("archive.tar.mov", "tiktok", Format::Mp4, 1), "archive.tar tiktok.mp4");
        // A long name is cut, never to a trailing space or dot.
        let long = format!("{}. end.mp4", "a".repeat(MAX_STEM_CHARS - 1));
        let name = output_name(&long, "", Format::Webp, 1);
        assert_eq!(name, format!("{}.webp", "a".repeat(MAX_STEM_CHARS - 1)));

        let taken = ["clip discord.mp4", "clip discord 2.mp4"];
        let free = free_output_name("clip.mp4", "discord", Format::Mp4, |name| taken.contains(&name));
        assert_eq!(free.as_deref(), Some("clip discord 3.mp4"));
        assert_eq!(free_output_name("clip.mp4", "x", Format::Mp4, |_| false).as_deref(), Some("clip x.mp4"));
        assert_eq!(free_output_name("clip.mp4", "x", Format::Mp4, |_| true), None);
    }

    #[test]
    fn progress_lines_become_a_fraction() {
        // As ffmpeg 8.1 writes them.
        let text = "frame=60\nfps=0.00\nstream_0_0_q=-1.0\nbitrate=N/A\ntotal_size=N/A\n\
                    out_time_us=2000000\nout_time_ms=2000000\nout_time=00:00:02.000000\n\
                    dup_frames=0\ndrop_frames=0\nspeed=4.42x\nprogress=continue\n\
                    out_time_us=N/A\nprogress=continue\n\
                    out_time_us=-9223372036854775807\nout_time_ms=6000000\nprogress=end\n";
        let mut reader = ProgressReader::default();
        let ticks: Vec<f64> = text.lines().filter_map(|line| reader.line(line)).collect();
        // N/A and a negative start leave the last good value.
        assert_eq!(ticks, [2., 2., 6.]);

        assert_eq!(job_fraction(2., Some(8.), 0, 1), Some(0.25));
        // Two passes share the bar.
        assert_eq!(job_fraction(4., Some(8.), 0, 2), Some(0.25));
        assert_eq!(job_fraction(4., Some(8.), 1, 2), Some(0.75));
        assert_eq!(job_fraction(99., Some(8.), 1, 2), Some(1.));
        assert_eq!(job_fraction(2., None, 0, 1), None);
        assert_eq!(job_fraction(2., Some(0.), 0, 1), None);
    }

    #[test]
    fn a_run_is_done_only_with_an_output() {
        let none: Vec<String> = Vec::new();
        assert_eq!(ending(true, &none, Some(1200)), Ending::Done(1200));
        // ffmpeg 8 exits 0 after refusing to write over a file.
        let refused = vec![
            "File 'file:C:/x/exports/clip discord.mp4' already exists. Exiting.".to_string(),
            "Error opening output file file:C:/x/exports/clip discord.mp4.".to_string(),
        ];
        assert!(refused_overwrite(&refused));
        assert_eq!(ending(true, &refused, Some(1200)), Ending::Failed(refused.clone()));
        assert_eq!(
            ending(true, &none, Some(0)),
            Ending::Failed(vec!["ffmpeg stopped without saying why.".into()])
        );
        let error = vec!["Error opening input: Invalid data found".to_string()];
        assert_eq!(ending(false, &error, None), Ending::Failed(error.clone()));
    }

    #[test]
    fn savings_read_as_a_share() {
        assert_eq!(saving(8 * MB, Some(100 * MB)).as_deref(), Some("92% smaller"));
        assert_eq!(saving(112, Some(100)).as_deref(), Some("12% larger"));
        assert_eq!(saving(1000, Some(1001)).as_deref(), Some("about the same size"));
        assert_eq!(saving(1000, None), None);
        assert_eq!(saving(1000, Some(0)), None);
    }

    fn job(name: &str) -> Job {
        let source = clip(40., 1920, 1080);
        let target = target(PresetId::Discord);
        Job {
            id: 0,
            source: PathBuf::from(format!("C:/work/{name}")),
            name: name.to_string(),
            source_bytes: Some(100 * MB),
            plan: plan(&source, &target).unwrap(),
            target,
            folder: PathBuf::from("C:/work"),
            state: JobState::Cancelled,
        }
    }

    #[test]
    fn the_queue_runs_one_job_at_a_time_in_order() {
        let mut queue = Queue::default();
        assert!(queue.is_empty());
        assert_eq!(queue.next(), None);
        let a = queue.push(job("a.mp4"));
        let b = queue.push(job("b.mp4"));
        let c = queue.push(job("c.mp4"));
        assert_ne!(a, b);
        assert_eq!(queue.get(a).unwrap().state, JobState::Waiting);
        assert_eq!(queue.next(), Some(a));

        let running = JobState::Running {
            output: None,
            done: None,
            pass: 0,
            passes: 2,
        };
        assert!(queue.set(a, running.clone()));
        assert_eq!(queue.running(), Some(a));
        assert_eq!(queue.next(), None, "one at a time");

        // A waiting job is cancelled at once; a running one is not.
        assert!(queue.cancel_waiting(b));
        assert!(!queue.cancel_waiting(a));
        assert_eq!(queue.get(b).unwrap().state, JobState::Cancelled);

        let done = JobState::Done {
            output: PathBuf::from("C:/work/exports/a discord.mp4"),
            bytes: 8 * MB,
        };
        assert!(queue.set(a, done.clone()));
        // What a job became stays.
        assert!(!queue.set(a, running));
        assert!(!queue.set(99, JobState::Waiting));
        assert_eq!(queue.next(), Some(c));

        assert!(queue.has_finished());
        assert!(queue.clear_finished());
        assert_eq!(queue.jobs().iter().map(|job| job.id).collect::<Vec<_>>(), [c]);
        assert!(!queue.clear_finished());
    }

    #[test]
    fn jobs_say_what_they_became() {
        let mut done = job("clip.mp4");
        done.state = JobState::Done {
            output: PathBuf::from("C:/work/exports/clip discord.mp4"),
            bytes: 8 * MB,
        };
        assert_eq!(
            done.log_line("exports/clip discord.mp4"),
            "Converted clip.mp4 (Discord) to exports/clip discord.mp4: 7.6 MB, 92% smaller"
        );
        // Over its size target: said, so it is not uploaded to fail.
        let mut over = job("clip.mp4");
        over.state = JobState::Done {
            output: PathBuf::from("C:/work/exports/clip discord.mp4"),
            bytes: 11_334_208,
        };
        assert_eq!(over.missed_size(11_334_208), Some(10 * MB));
        assert_eq!(over.missed_size(10 * MB), None);
        assert_eq!(
            over.log_line("exports/clip discord.mp4"),
            "Converted clip.mp4 (Discord) to exports/clip discord.mp4: 10.8 MB, 89% smaller, over the 10 MB target"
        );
        assert_eq!(mb(10 * MB), "10 MB");
        assert_eq!(mb(24_500_000), "24.5 MB");
        let mut failed = job("clip.mp4");
        failed.state = JobState::Failed(vec!["first".into(), "Conversion failed!".into()]);
        assert_eq!(failed.log_line(""), "Could not convert clip.mp4 (Discord): Conversion failed!");
        assert_eq!(job("clip.mp4").log_line(""), "Cancelled converting clip.mp4 (Discord)");
    }
}
