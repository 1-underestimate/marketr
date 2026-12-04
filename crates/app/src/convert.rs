// Partly ported from Flect (https://github.com/Ko7ayuki/Flect), Apache
// License 2.0, Copyright 2026 Konayukiw, tag flect-1.2 (commit 9caf61b):
// what is read of ffprobe's answer (src/App/Video/Probe.cs, MediaInfo.cs),
// the arguments of each try (src/App/Video/Compress/Command.cs), the
// "already small" rule (src/App/Video/Compress/Compress.cs), the GIF's frame
// rate, width and palette (src/App/Video/Convert.cs, VideoSettings.cs) and
// the MP3 and WebP qualities (src/App/Audio/Codec.cs, Image/ImageSettings.cs).
// Rewritten in Rust and changed: file names behind `file:` as arguments of
// their own, `-n` instead of `-y`, explicit containers, one GIF run instead
// of a palette file, and presets for sites Flect does not have. See
// THIRD_PARTY_NOTICES.md.

//! Convert / Compress, worked out without running anything: the presets,
//! what ffprobe says about a file, the plan for a file and a preset, the
//! exact ffmpeg arguments of each try, the output's name in `exports/`,
//! ffmpeg's progress lines and the queue of jobs. What is made carries no
//! metadata of its source (`LEAVE_BEHIND`).
//!
//! How a file is fitted under a size is `crate::convert_size`; which
//! encoder makes the picture, `crate::convert_encoder`. ffmpeg is the
//! user's own install: the app never bundles or downloads it. Running it is
//! `crate::convert_run`; the view is `shell/converter.rs`. Pure, tested
//! without a window and without ffmpeg.

use std::path::PathBuf;

use serde_json::Value;

use crate::convert_encoder::{self, Encoder};
use crate::convert_size::{self, Attempt, Search, Sound, Tracks};
use crate::viewer;

/// Id of the dock panel that lists the jobs.
pub const PANEL_ID: &str = "convert-queue";

/// The folder, inside the open folder, that converted files go to.
pub const EXPORTS_DIR: &str = "exports";

/// A megabyte as the targets count it: 1,000,000 bytes. That is a little
/// under the 1,048,576 some sites mean, so a file made to fit one fits both.
pub const MB: u64 = 1_000_000;

/// The MP3 preset's bit rate, in kbps (Flect's `Codec.LossyKbps`).
const MP3_KBPS: u32 = 192;
/// The bit rates an MP3 can have, in kbps (MPEG-1 Layer III).
const MP3_RATES: [u32; 14] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
/// Frames a second of a GIF, and its widest (Flect's `GifFps`,
/// `GifMaxWidth`).
pub const GIF_FPS: u32 = 15;
const GIF_MAX_WIDTH: u32 = 640;
/// Quality of a WebP picture, 0 to 100 (Flect's `WebpQuality`).
const WEBP_QUALITY: u32 = 80;
/// Quality of a JPEG picture, ffmpeg's `-q:v`: 2 is the best, 31 the worst.
const JPEG_QSCALE: u32 = 3;
/// Longest part of the source's name kept in the output's name, in
/// characters, so the name stays well inside the 255 a name can have.
const MAX_STEM_CHARS: usize = 120;

/// What every output leaves behind of its source, since what is made here
/// is made to be posted (not in Flect, whose compressor keeps them): the
/// source's tags (title, place, device, dates, comments, a phone's handler
/// names), its chapters, and ffmpeg's own name and version (`+bitexact`).
/// Only the picture and the first sound are ever mapped, so attachments,
/// data tracks (a phone's location track, a timecode) and subtitles stay
/// out as well. Pictures come out without EXIF: ffmpeg's JPEG and WebP
/// encoders write none (8.1, checked), and a JPEG loses ffmpeg's comment
/// too (`JPEG_BITEXACT`).
///
/// Two things are not tags and come through on purpose. The quarter turn
/// a phone clip is stored with is the stream's display matrix: a copied
/// picture keeps it (ffmpeg 8.1, checked: a stream copy with these
/// arguments still says `rotation=90`), and an encoded one is turned
/// upright by ffmpeg before it is scaled, as is a photo turned by its EXIF
/// orientation. The colour tags (primaries, transfer, matrix, range) are
/// the stream's own properties: a copy keeps them and the frames carry them
/// into an encode, so nothing here sets or clears them.
const LEAVE_BEHIND: [&str; 6] = ["-map_metadata", "-1", "-map_chapters", "-1", "-fflags", "+bitexact"];
/// Keeps ffmpeg's name out of a JPEG (its `Lavc` comment); the picture is
/// the same.
const JPEG_BITEXACT: [&str; 2] = ["-flags:v", "+bitexact"];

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

    /// Whether a size target can steer it: a bit rate (MP4, MP3) or a
    /// searched quality (WebP, JPEG). A GIF cannot be steered.
    pub fn takes_size(self) -> bool {
        self != Format::Gif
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
}

/// How a preset decides the output's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// It has to come out under this many bytes.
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
    // Discord: 10 MB is the upload limit without Nitro. The picture size and
    // frame rate are whatever fits (`convert_size::profile`). Flect's own
    // Discord preset is 20 MiB.
    Preset {
        id: PresetId::Discord,
        label: "Discord",
        suffix: "discord",
        format: Format::Mp4,
        fit: Fit::Size(10 * MB),
        bounds: Bounds::ANY,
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
    // GIF: 15 frames a second, at most 640 wide, colours from a palette
    // made for the clip (Flect's defaults).
    Preset {
        id: PresetId::Gif,
        label: "GIF",
        suffix: "",
        format: Format::Gif,
        fit: Fit::Quality { max_bytes: None },
        bounds: Bounds::ANY,
        max_seconds: None,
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
    /// `preset`, with `custom` for Custom.
    pub fn new(preset: &Preset, custom: &Custom) -> Target {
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
        }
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
    /// Frames a second, when known.
    pub fps: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    pub codec: String,
    pub kbps: Option<u32>,
    pub channels: u32,
}

/// What ffprobe says about a file (Flect's `MediaInfo`).
#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    /// In seconds.
    pub duration: Option<f64>,
    pub bytes: Option<u64>,
    /// The picture; a cover picture of a song does not count.
    pub video: Option<Video>,
    /// The first sound track.
    pub audio: Option<Audio>,
    pub sound_tracks: u32,
    pub subtitle_tracks: u32,
    /// ffprobe's names for the container ("mov,mp4,m4a,3gp,3g2,mj2").
    pub container: String,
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

    /// An MP4 already (Flect's `MediaInfo.IsMp4Family`).
    pub fn is_mp4(&self) -> bool {
        ["mp4", "mov", "m4a"].iter().any(|name| self.container.contains(name))
    }

    /// What its tracks allow before anything is encoded into an MP4.
    pub fn tracks(&self) -> Tracks {
        Tracks {
            video_copies: self.video.as_ref().is_some_and(|video| video.codec == "h264"),
            sound_copies: self.audio.is_none()
                || convert_size::copies_into_mp4(self.audio.as_ref().map(|audio| audio.codec.as_str())),
            sound_tracks: self.sound_tracks,
            subtitle_tracks: self.subtitle_tracks,
            mp4: self.is_mp4(),
        }
    }

    /// What happens to its sound in an MP4.
    fn sound(&self) -> Sound {
        let audio = self.audio.as_ref();
        convert_size::sound(
            self.sound_tracks,
            audio.map(|audio| audio.codec.as_str()),
            audio.map_or(0, |audio| audio.channels),
            audio.and_then(|audio| audio.kbps),
        )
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

/// The image2 demuxer (ffmpeg's for JPEG and other numbered pictures) reads
/// a `%d` in a name as a numbered sequence: `photo 50%d.jpg` would read
/// `photo 500.jpg`, another file. This makes it read the name as it is.
/// ffprobe takes it for any input; ffmpeg only for image2 (8.1, checked).
const LITERAL_NAME: [&str; 2] = ["-pattern_type", "none"];

/// ffprobe's arguments for `input`: JSON on its output, errors only on its
/// error output. The name is one argument, behind `file:`, so it can never
/// read as an option or a protocol, and is read as it is (`LITERAL_NAME`).
/// The first frame is read as well: a photo's EXIF orientation is only
/// there, not on its stream.
pub fn ffprobe_args(input: &str) -> Vec<String> {
    let mut args = strings(&[
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        "-show_frames",
        "-read_intervals",
        "%+#1",
    ]);
    args.extend(strings(&LITERAL_NAME));
    args.push("-i".to_string());
    args.push(format!("file:{input}"));
    args
}

/// Reads what ffprobe printed (`ffprobe_args`), as Flect's `Probe.ReadAsync`
/// does: the first picture and sound, the tracks, the frame rate, and the
/// picture's rate from the container's when the stream has none.
pub fn parse_probe(json: &str) -> Result<Probe, String> {
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("ffprobe's answer was not JSON: {error}"))?;
    let format = &value["format"];
    let streams: &[Value] = value["streams"].as_array().map_or(&[], Vec::as_slice);
    let frames: &[Value] = value["frames"].as_array().map_or(&[], Vec::as_slice);
    let of_kind = |kind: &'static str| streams.iter().filter(move |stream| stream["codec_type"] == kind);
    let picture = of_kind("video").find(|stream| stream["disposition"]["attached_pic"].as_i64() != Some(1));
    let sound = of_kind("audio").next();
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
    let audio = sound.map(|stream| Audio {
        codec: stream["codec_name"].as_str().unwrap_or("").to_string(),
        kbps: kbps(&stream["bit_rate"]),
        channels: stream["channels"].as_u64().unwrap_or(0) as u32,
    });
    let video = picture.and_then(|stream| {
        let (width, height) = (stream["width"].as_u64()? as u32, stream["height"].as_u64()? as u32);
        // Stored sideways with a quarter turn: shown the other way round.
        let (width, height) = if quarter_turn(stream, frames) { (height, width) } else { (width, height) };
        // Without a rate of its own, the container's less the sound's.
        let sound_kbps = audio.as_ref().and_then(|audio| audio.kbps).unwrap_or(0);
        let kbps = kbps(&stream["bit_rate"]).or_else(|| {
            kbps(&format["bit_rate"])
                .map(|total| total.saturating_sub(sound_kbps))
                .filter(|kbps| *kbps > 0)
        });
        let fps = rational(&stream["avg_frame_rate"]).or_else(|| rational(&stream["r_frame_rate"]));
        Some(Video {
            width,
            height,
            codec: stream["codec_name"].as_str().unwrap_or("").to_string(),
            kbps,
            fps,
        })
    });
    let container = format["format_name"].as_str().unwrap_or("").to_string();
    let still = video.is_some()
        && (container.ends_with("_pipe") || container == "image2" || duration.is_none());
    Ok(Probe {
        duration,
        bytes: number(&format["size"]).map(|bytes| bytes as u64),
        video,
        audio,
        sound_tracks: of_kind("audio").count() as u32,
        subtitle_tracks: of_kind("subtitle").count() as u32,
        container,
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

/// A frame rate written as "30000/1001"; `None` for "0/0".
fn rational(value: &Value) -> Option<f64> {
    let text = value.as_str()?;
    let rate = match text.split_once('/') {
        Some((top, bottom)) => {
            let (top, bottom): (f64, f64) = (top.trim().parse().ok()?, bottom.trim().parse().ok()?);
            if bottom > 0. { top / bottom } else { 0. }
        }
        None => text.trim().parse().ok()?,
    };
    (rate.is_finite() && rate > 0.).then_some(rate)
}

/// Whether a stream is stored a quarter turn from how it shows: in its
/// display matrix (newer ffprobe), its `rotate` tag (older), or, for a
/// photo, the display matrix of its first frame (`frames`), where ffmpeg 8
/// puts the EXIF orientation. ffmpeg turns such a picture upright before
/// any filter of ours, so its size is planned the way it shows.
fn quarter_turn(stream: &Value, frames: &[Value]) -> bool {
    let rotation = |side_data: &Value| {
        side_data
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|side| number(&side["rotation"]))
    };
    let first_frame = || {
        let index = stream["index"].as_i64()?;
        let frame = frames.iter().find(|frame| frame["stream_index"].as_i64() == Some(index))?;
        rotation(&frame["side_data_list"])
    };
    let degrees = rotation(&stream["side_data_list"])
        .or_else(|| number(&stream["tags"]["rotate"]))
        .or_else(first_frame);
    degrees.is_some_and(|degrees| (degrees.round() as i64).rem_euclid(180) == 90)
}

/// How the picture of an output is encoded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VideoRate {
    /// At this bit rate, in kbps: for a size target.
    Bitrate(u32),
    /// At the encoder's steady quality, never over `max_kbps` when set.
    Quality { max_kbps: Option<u32> },
    /// A GIF or a still: no bit rate.
    Frames,
}

/// How big the output will be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estimate {
    About(u64),
    Unknown,
}

/// How a file becomes the target.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub format: Format,
    /// The picture's size in and out; `None` for sound only.
    pub size_in: Option<(u32, u32)>,
    pub size_out: Option<(u32, u32)>,
    /// Frames a second of the source, when known.
    pub fps_in: Option<f64>,
    /// A lower frame rate the output takes (`convert_size::profile`).
    pub fps_out: Option<f64>,
    /// `None` for sound only.
    pub video: Option<VideoRate>,
    pub sound: Sound,
    /// The source's length, in seconds.
    pub duration: Option<f64>,
    /// A still made from a clip: its first frame.
    pub first_frame: bool,
    pub estimate: Estimate,
    /// The output has to come in under this many bytes.
    pub limit: Option<u64>,
    /// Copies to try before encoding (`convert_size::stages`).
    pub stages: Vec<Attempt>,
    /// ffprobe read the source with the image2 demuxer: ffmpeg is told to
    /// read its name as it is (`LITERAL_NAME`).
    pub literal_name: bool,
}

/// A frame rate for people: "24 fps", "29.97 fps".
fn fps_words(fps: f64) -> String {
    let text = format!("{fps:.2}");
    format!("{} fps", text.trim_end_matches('0').trim_end_matches('.'))
}

impl Plan {
    /// The tries that make it, one at a time.
    pub fn search(&self) -> Search {
        match (self.format, self.video) {
            (Format::Mp4, Some(VideoRate::Bitrate(kbps))) => {
                Search::video(self.limit.unwrap_or(u64::MAX), self.stages.clone(), kbps)
            }
            (Format::Mp4, _) => Search::once(Attempt::Encode(None), None),
            (Format::Webp | Format::Jpeg, _) => {
                let size = self.size_out.unwrap_or((1, 1));
                match self.limit {
                    Some(limit) => Search::still(limit, size),
                    None => Search::once(Attempt::Still { quality: None, size }, None),
                }
            }
            _ => Search::once(Attempt::Plain, self.limit),
        }
    }

    /// The plan in plain words: "1080p 30 fps -> 720p 24 fps, about 9.6 MB,
    /// MP4".
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        match (self.size_in, self.size_out) {
            (Some(from), Some(to)) => {
                let side = |(width, height): (u32, u32)| match self.format {
                    Format::Webp | Format::Jpeg => format!("{width}x{height}"),
                    _ => format!("{}p", width.min(height)),
                };
                match (self.fps_in, self.fps_out) {
                    (from_fps, Some(to_fps)) => {
                        let from_fps = from_fps.map(|fps| format!(" {}", fps_words(fps))).unwrap_or_default();
                        parts.push(format!("{}{from_fps} -> {} {}", side(from), side(to), fps_words(to_fps)));
                    }
                    _ if from == to => parts.push(side(to)),
                    _ => parts.push(format!("{} -> {}", side(from), side(to))),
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
        if self.format == Format::Mp3 {
            parts.push(format!("{} kbps", self.sound.kbps()));
        }
        if matches!(self.format, Format::Webp | Format::Jpeg)
            && let Some(limit) = self.limit
        {
            parts.push(format!("under {}", mb(limit)));
        }
        if let Estimate::About(bytes) = self.estimate {
            parts.push(format!("about {}", viewer::format_size(bytes)));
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
    /// The size leaves only `kbps` (under the floor of
    /// `convert_size::MIN_VIDEO_KBPS`, or under MP3's lowest rate).
    TooSmall { kbps: i64 },
    /// It is already under the target in the same format: nothing to do
    /// (Flect's "already small").
    AlreadySmall { bytes: u64 },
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
            Unfit::TooSmall { .. } if target.format == Format::Mp3 => {
                "Too long for this size, even at MP3's lowest rate. Choose a bigger size.".to_string()
            }
            Unfit::TooSmall { kbps } => format!(
                "Too long for this size: the picture would get {} kbps, under the {} it needs even at \
                 480p and 24 fps. Choose a bigger size or a shorter clip.",
                kbps.max(0),
                convert_size::MIN_VIDEO_KBPS
            ),
            Unfit::AlreadySmall { bytes } => match target.fit {
                Fit::Size(limit) => format!(
                    "Already under {} ({}): nothing to do.",
                    mb(limit),
                    viewer::format_size(bytes)
                ),
                Fit::Quality { .. } => "Already small: nothing to do.".to_string(),
            },
        }
    }
}

/// How `probe`'s file becomes `target`, or why it cannot.
pub fn plan(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    match target.format {
        Format::Mp3 => plan_sound(probe, target),
        Format::Mp4 => plan_video(probe, target),
        Format::Gif => plan_gif(probe, target),
        Format::Webp | Format::Jpeg => plan_still(probe, target),
    }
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

/// Already under `limit` bytes: Flect leaves such a file alone.
fn already_small(probe: &Probe, limit: u64) -> Result<(), Unfit> {
    match probe.bytes {
        Some(bytes) if bytes <= limit => Err(Unfit::AlreadySmall { bytes }),
        _ => Ok(()),
    }
}

/// A plan with nothing set yet.
fn blank(format: Format, probe: &Probe) -> Plan {
    Plan {
        format,
        size_in: None,
        size_out: None,
        fps_in: probe.video.as_ref().and_then(|video| video.fps),
        fps_out: None,
        video: None,
        sound: Sound::None,
        duration: probe.duration,
        first_frame: false,
        estimate: Estimate::Unknown,
        limit: None,
        stages: Vec::new(),
        literal_name: probe.container == "image2",
    }
}

fn plan_sound(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    if probe.audio.is_none() {
        return Err(Unfit::NoSound);
    }
    check_length(probe, target)?;
    let mut plan = blank(Format::Mp3, probe);
    plan.fps_in = None;
    let kbps = match target.fit {
        Fit::Size(bytes) => {
            let seconds = probe.duration.ok_or(Unfit::NoDuration)?;
            let safe = convert_size::safe_target(bytes);
            if probe.container == "mp3" {
                already_small(probe, safe)?;
            }
            plan.limit = Some(safe);
            let budget = convert_size::sound_only_kbps(safe, seconds);
            MP3_RATES
                .into_iter()
                .rev()
                .find(|rate| *rate <= budget)
                .ok_or(Unfit::TooSmall { kbps: budget as i64 })?
        }
        Fit::Quality { .. } => MP3_KBPS,
    };
    plan.sound = Sound::Encode { kbps };
    plan.estimate = probe
        .duration
        .map_or(Estimate::Unknown, |seconds| Estimate::About(bytes_for(kbps, seconds)));
    Ok(plan)
}

fn plan_video(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    let video = probe.video.as_ref().ok_or(Unfit::NoPicture)?;
    if probe.still {
        return Err(Unfit::Still);
    }
    check_length(probe, target)?;
    let mut plan = blank(Format::Mp4, probe);
    let size_in = (video.width, video.height);
    let bounded = target.bounds.fit(video.width, video.height, true);
    plan.size_in = Some(size_in);
    plan.sound = probe.sound();
    match target.fit {
        Fit::Size(bytes) => {
            let seconds = probe.duration.ok_or(Unfit::NoDuration)?;
            let safe = convert_size::safe_target(bytes);
            already_small(probe, safe)?;
            let kbps = convert_size::first_kbps(safe, seconds, plan.sound.kbps(), video.kbps)
                .map_err(|kbps| Unfit::TooSmall { kbps })?;
            let profile = convert_size::profile(bounded.0, bounded.1, video.fps, kbps);
            plan.size_out = Some((profile.width, profile.height));
            let fps_in = video.fps.filter(|fps| *fps > 0.).unwrap_or(30.);
            plan.fps_out = (profile.fps < fps_in - 0.01).then_some(profile.fps);
            plan.video = Some(VideoRate::Bitrate(kbps));
            plan.limit = Some(safe);
            // Copying keeps the picture as it is: only when no size was asked.
            if bounded == size_in {
                plan.stages = convert_size::stages(probe.tracks(), plan.sound);
            }
            plan.estimate = Estimate::About(bytes_for(kbps + plan.sound.kbps(), seconds));
        }
        Fit::Quality { max_bytes } => {
            plan.size_out = Some(bounded);
            let mut max_kbps = None;
            // A site's hard limit (X's 512 MB) caps the rate.
            if let (Some(limit), Some(seconds)) = (max_bytes, probe.duration) {
                let room = convert_size::video_kbps(convert_size::safe_target(limit), seconds, plan.sound.kbps());
                if room < convert_size::MIN_VIDEO_KBPS as i64 {
                    return Err(Unfit::TooSmall { kbps: room });
                }
                max_kbps = Some(room as u32);
            }
            plan.video = Some(VideoRate::Quality { max_kbps });
        }
    }
    Ok(plan)
}

fn plan_gif(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    let video = probe.video.as_ref().ok_or(Unfit::NoPicture)?;
    if probe.still {
        return Err(Unfit::Still);
    }
    check_length(probe, target)?;
    let (width, height) = target.bounds.fit(video.width, video.height, false);
    // At most 640 wide, the height kept in shape and even (Flect's
    // `scale='min(640,iw)':-2`).
    let size_out = if width > GIF_MAX_WIDTH {
        let height = (height as f64 * GIF_MAX_WIDTH as f64 / width as f64).round() as u32;
        (GIF_MAX_WIDTH, convert_size::make_even(height))
    } else {
        (width, height)
    };
    let mut plan = blank(Format::Gif, probe);
    plan.size_in = Some((video.width, video.height));
    plan.size_out = Some(size_out);
    plan.video = Some(VideoRate::Frames);
    Ok(plan)
}

fn plan_still(probe: &Probe, target: &Target) -> Result<Plan, Unfit> {
    let video = probe.video.as_ref().ok_or(Unfit::NoPicture)?;
    let mut plan = blank(target.format, probe);
    plan.fps_in = None;
    plan.size_in = Some((video.width, video.height));
    plan.size_out = Some(target.bounds.fit(video.width, video.height, false));
    plan.video = Some(VideoRate::Frames);
    plan.first_frame = !probe.still;
    if let Fit::Size(bytes) = target.fit {
        // Flect's Image/Compress aims at the target itself.
        let same = match target.format {
            Format::Webp => video.codec == "webp",
            _ => video.codec == "mjpeg",
        };
        if probe.still && same {
            already_small(probe, bytes)?;
        }
        plan.limit = Some(bytes);
    }
    Ok(plan)
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| arg.to_string()).collect()
}

/// The sound's arguments (Flect's `Command.AudioCodec`, MP4 only).
fn sound_args(sound: Sound) -> Vec<String> {
    match sound {
        Sound::None => strings(&["-an"]),
        Sound::Copy { .. } => strings(&["-c:a", "copy"]),
        Sound::Encode { kbps } => vec!["-c:a".into(), "aac".into(), "-b:a".into(), format!("{kbps}k")],
    }
}

/// ffmpeg's `-q:v` for a JPEG of `quality` 5 to 95 (Flect searches Magick's
/// 0 to 100 scale; ffmpeg's runs from 2, the best, to 31).
fn jpeg_qscale(quality: u32) -> u32 {
    (31. - quality as f64 * 0.29).round().clamp(2., 31.) as u32
}

/// The exact arguments of one try, to hand to ffmpeg as they are, never
/// through a shell (Flect's `Command`).
///
/// `input` and `output` are absolute paths. Each is one argument, behind
/// `file:`, so no name can read as an option or a protocol or be split.
/// `-n`: a file that is there is never written over. `encoder` makes the
/// picture of an MP4. Nothing of the source's metadata comes along
/// (`LEAVE_BEHIND`).
pub fn attempt_args(plan: &Plan, attempt: Attempt, encoder: &Encoder, input: &str, output: &str) -> Vec<String> {
    let mut args = strings(&[
        "-hide_banner",
        "-nostdin",
        "-nostats",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-n",
    ]);
    if plan.literal_name {
        args.extend(strings(&LITERAL_NAME));
    }
    args.push("-i".to_string());
    args.push(format!("file:{input}"));
    args.extend(strings(&LEAVE_BEHIND));
    let faststart = strings(&["-movflags", "+faststart"]);
    let resized = plan.size_out.filter(|out| Some(*out) != plan.size_in);
    match attempt {
        Attempt::Remux => {
            args.extend(strings(&["-map", "0:V:0", "-map", "0:a:0?", "-c", "copy"]));
            args.extend(faststart);
        }
        Attempt::SoundOnly => {
            args.extend(strings(&["-map", "0:V:0", "-map", "0:a:0?", "-c:v", "copy"]));
            args.extend(sound_args(plan.sound));
            args.extend(faststart);
        }
        Attempt::Encode(rate) => {
            args.extend(strings(&["-map", "0:V:0"]));
            if plan.sound != Sound::None {
                args.extend(strings(&["-map", "0:a:0"]));
            }
            // Flect's `Command.VideoFilter`.
            let mut filters = Vec::new();
            if let Some((width, height)) = resized {
                filters.push(format!("scale={width}:{height}"));
                filters.push("setsar=1".to_string());
            }
            if let Some(fps) = plan.fps_out {
                let text = format!("{fps:.3}");
                filters.push(format!("fps={}", text.trim_end_matches('0').trim_end_matches('.')));
            }
            if !filters.is_empty() {
                args.extend(["-vf".to_string(), filters.join(",")]);
            }
            match rate {
                Some(kbps) => args.extend(convert_encoder::bitrate_args(encoder, kbps)),
                None => {
                    let short = plan.size_out.map_or(1080, |(width, height)| width.min(height));
                    args.extend(convert_encoder::quality_args(encoder, short));
                    // A site's hard limit, where the encoder holds a cap.
                    if let Some(VideoRate::Quality { max_kbps: Some(max) }) = plan.video
                        && matches!(encoder.name.as_str(), "libx264" | "h264_nvenc")
                    {
                        args.extend([
                            "-maxrate".to_string(),
                            format!("{max}k"),
                            "-bufsize".to_string(),
                            format!("{}k", max * 2),
                        ]);
                    }
                }
            }
            args.extend(convert_encoder::pixel_format_args(encoder));
            args.extend(sound_args(plan.sound));
            args.extend(faststart);
        }
        Attempt::Plain if plan.format == Format::Mp3 => {
            args.extend(strings(&["-map", "0:a:0", "-c:a", "libmp3lame", "-b:a"]));
            args.push(format!("{}k", plan.sound.kbps()));
        }
        Attempt::Plain => {
            // Flect's GIF: its palette made from the clip, Bayer dithering.
            let (width, height) = plan.size_out.unwrap_or((GIF_MAX_WIDTH, 360));
            args.extend(strings(&["-map", "0:V:0", "-vf"]));
            args.push(format!(
                "fps={GIF_FPS},scale={width}:{height}:flags=lanczos,split[a][b];\
                 [a]palettegen=stats_mode=diff[p];\
                 [b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle"
            ));
            args.extend(strings(&["-loop", "0"]));
        }
        Attempt::Still { quality, size } => {
            args.extend(strings(&["-map", "0:V:0"]));
            if Some(size) != plan.size_in {
                args.extend(["-vf".to_string(), format!("scale={}:{}", size.0, size.1)]);
            }
            args.extend(strings(&["-frames:v", "1"]));
            if plan.format == Format::Webp {
                args.extend(strings(&["-c:v", "libwebp", "-quality"]));
                args.push(quality.unwrap_or(WEBP_QUALITY).to_string());
            } else {
                args.extend(strings(&["-c:v", "mjpeg", "-q:v"]));
                args.push(quality.map_or(JPEG_QSCALE, jpeg_qscale).to_string());
                args.extend(strings(&JPEG_BITEXACT));
                args.extend(strings(&["-update", "1"]));
            }
        }
    }
    args.extend(["-f".to_string(), plan.format.muxer().to_string(), format!("file:{output}")]);
    args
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

/// How far a run is, 0 to 1, at `seconds` into a clip of `duration`.
/// `None` without a length.
pub fn run_fraction(seconds: f64, duration: Option<f64>) -> Option<f32> {
    let duration = duration.filter(|duration| *duration > 0.)?;
    Some((seconds / duration).clamp(0., 1.) as f32)
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// It made this many bytes.
    Done(u64),
    /// With ffmpeg's last lines.
    Failed(Vec<String>),
}

/// How a run ended. ffmpeg exits with success even when it refuses to
/// write over a file, so the output has to be there and hold something too.
pub fn ending(exit_ok: bool, stderr: &[String], output_bytes: Option<u64>) -> Ending {
    let refused = stderr.iter().any(|line| line.contains("already exists"));
    match output_bytes {
        Some(bytes) if exit_ok && bytes > 0 && !refused => Ending::Done(bytes),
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
        /// What runs now: "Encoding at 1701 kbps · libx264".
        step: String,
        /// 0 to 1 within that run; `None` while unknown.
        done: Option<f32>,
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
    /// can miss a rate, and the user has to know before uploading (Flect's
    /// "over target" warning).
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
    use crate::convert_encoder::Hardware;

    /// ffprobe 8.1 on a 1920x1080 8 s H.264 clip with AAC sound, cut down
    /// to the fields read.
    const CLIP: &str = r#"{
        "streams": [
            {"index": 0, "codec_name": "h264", "codec_type": "video", "width": 1920, "height": 1080,
             "avg_frame_rate": "30/1", "r_frame_rate": "30/1",
             "duration": "8.000000", "bit_rate": "216782", "disposition": {"default": 1, "attached_pic": 0},
             "tags": {"language": "und"}},
            {"index": 1, "codec_name": "aac", "codec_type": "audio", "sample_rate": "44100", "channels": 1,
             "duration": "8.000000", "bit_rate": "128833", "disposition": {"default": 1, "attached_pic": 0}}
        ],
        "format": {"filename": "clip.mp4", "nb_streams": 2, "format_name": "mov,mp4,m4a,3gp,3g2,mj2",
                   "duration": "8.000000", "size": "356103", "bit_rate": "356103"}
    }"#;

    /// A PNG picture.
    const PHOTO: &str = r#"{
        "streams": [{"index": 0, "codec_name": "png", "codec_type": "video", "width": 1600, "height": 1200,
                     "avg_frame_rate": "0/0", "disposition": {"attached_pic": 0}}],
        "format": {"filename": "photo.png", "format_name": "png_pipe", "size": "12127"}
    }"#;

    /// An MP3 with a cover picture.
    const SONG: &str = r#"{
        "streams": [
            {"codec_name": "mp3", "codec_type": "audio", "bit_rate": "128000", "duration": "8.0", "channels": 2,
             "disposition": {"attached_pic": 0}},
            {"codec_name": "mjpeg", "codec_type": "video", "width": 1600, "height": 1200,
             "disposition": {"attached_pic": 1}}
        ],
        "format": {"format_name": "mp3", "duration": "8.045714", "size": "121392"}
    }"#;

    /// An upright phone clip, stored 1920x1080 with a quarter turn, two
    /// sound tracks and a subtitle, the picture's rate only in the container.
    const UPRIGHT: &str = r#"{
        "streams": [{"codec_name": "hevc", "codec_type": "video", "width": 1920, "height": 1080,
                     "avg_frame_rate": "30000/1001",
                     "side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}],
                     "disposition": {"attached_pic": 0}},
                    {"codec_name": "aac", "codec_type": "audio", "channels": 2, "bit_rate": "96000"},
                    {"codec_name": "aac", "codec_type": "audio", "channels": 2, "bit_rate": "96000"},
                    {"codec_name": "mov_text", "codec_type": "subtitle"}],
        "format": {"format_name": "mov,mp4,m4a,3gp,3g2,mj2", "duration": "12.5", "size": "9000000",
                   "bit_rate": "5760000"}
    }"#;

    fn probe(json: &str) -> Probe {
        parse_probe(json).unwrap()
    }

    /// A heavy clip: 100 MB, H.264 at 30 fps with stereo AAC at 128 kbps.
    fn clip(seconds: f64, width: u32, height: u32) -> Probe {
        Probe {
            duration: Some(seconds),
            bytes: Some(100 * MB),
            video: Some(Video {
                width,
                height,
                codec: "h264".into(),
                kbps: None,
                fps: Some(30.),
            }),
            audio: Some(Audio {
                codec: "aac".into(),
                kbps: Some(128),
                channels: 2,
            }),
            sound_tracks: 1,
            subtitle_tracks: 0,
            container: "mov,mp4,m4a,3gp,3g2,mj2".into(),
            still: false,
        }
    }

    fn target(id: PresetId) -> Target {
        Target::new(preset(id), &Custom::default())
    }

    fn custom(size_mb: Option<f64>, format: Format) -> Target {
        let custom = Custom { size_mb, longest: None, format };
        Target::new(preset(PresetId::Custom), &custom)
    }

    fn x264() -> Encoder {
        Encoder { name: "libx264".into(), hardware: None }
    }

    #[test]
    fn presets_are_unique_and_named_for_files() {
        let mut ids = std::collections::HashSet::new();
        for preset in PRESETS {
            assert!(ids.insert(preset.id), "{:?}", preset.id);
            assert!(!preset.label.is_empty());
            assert!(preset.suffix.chars().all(|c| c.is_ascii_lowercase()), "{}", preset.suffix);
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
        assert_eq!((video.width, video.height, video.kbps, video.fps), (1920, 1080, Some(217), Some(30.)));
        assert_eq!(video.codec, "h264");
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.codec.as_str(), audio.channels, audio.kbps), ("aac", 1, Some(129)));
        assert_eq!((clip.sound_tracks, clip.subtitle_tracks), (1, 0));
        assert!(clip.is_mp4() && !clip.still);
        assert_eq!(clip.facts(), "0:08 · 1920x1080 · 347.8 KB");

        let photo = probe(PHOTO);
        assert!(photo.still);
        assert_eq!((photo.duration, photo.video.as_ref().unwrap().fps), (None, None));
        assert_eq!(photo.facts(), "1600x1200 · 11.8 KB");

        // The cover of a song is not its picture.
        let song = probe(SONG);
        assert!(song.video.is_none() && !song.still);
        assert_eq!(song.audio.as_ref().unwrap().kbps, Some(128));
        assert_eq!(song.facts(), "0:08 · sound only · 118.5 KB");
    }

    #[test]
    fn an_upright_phone_clip_is_read_as_flect_reads_it() {
        let upright = probe(UPRIGHT);
        let video = upright.video.as_ref().unwrap();
        assert_eq!((video.width, video.height), (1080, 1920));
        assert!((video.fps.unwrap() - 29.97).abs() < 0.01);
        // No rate of its own: the container's less the sound's.
        assert_eq!(video.kbps, Some(5760 - 96));
        assert_eq!((upright.sound_tracks, upright.subtitle_tracks), (2, 1));
        // An older ffprobe's tag says the same.
        let tagged = UPRIGHT
            .replace(r#""side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}],"#, "")
            .replace(r#""avg_frame_rate""#, r#""tags": {"rotate": "270"}, "avg_frame_rate""#);
        let video = probe(&tagged).video.unwrap();
        assert_eq!((video.width, video.height), (1080, 1920));
    }

    #[test]
    fn what_ffprobe_cannot_read_is_said() {
        assert!(parse_probe("not json").is_err());
        assert!(parse_probe(r#"{"streams": [], "format": {}}"#).is_err());
        let odd = r#"{"streams": [{"codec_type": "video"}, {"codec_type": "audio"}], "format": {"duration": "N/A"}}"#;
        let odd = probe(odd);
        assert!(odd.video.is_none() && odd.audio.is_some());
        assert_eq!(odd.duration, None);
        assert_eq!(rational(&Value::from("0/0")), None);
        assert_eq!(rational(&Value::from("25")), Some(25.));
    }

    #[test]
    fn lengths_and_rates_read_naturally() {
        assert_eq!(clock(8.), "0:08");
        assert_eq!(clock(140.), "2:20");
        assert_eq!(clock(3723.), "1:02:03");
        assert_eq!(fps_words(24.), "24 fps");
        assert_eq!(fps_words(29.97), "29.97 fps");
        assert_eq!(fps_words(23.976), "23.98 fps");
    }

    #[test]
    fn pictures_shrink_to_fit_and_never_grow() {
        let hd = Bounds::within(1920, 1080);
        assert_eq!(hd.fit(3840, 2160, true), (1920, 1080));
        assert_eq!(hd.fit(2160, 3840, true), (1080, 1920));
        assert_eq!(hd.fit(640, 360, true), (640, 360));
        assert_eq!(Bounds::ANY.fit(1281, 721, true), (1280, 720));
        assert_eq!(Bounds::ANY.fit(1281, 721, false), (1281, 721));
    }

    #[test]
    fn custom_fields_read_plain_numbers() {
        assert_eq!(parse_mb(""), Ok(None));
        assert_eq!(parse_mb("24,5"), Ok(Some(24.5)));
        assert_eq!(parse_mb("25 MB"), Ok(Some(25.)));
        assert!(parse_mb("lots").is_err() && parse_mb("0").is_err());
        assert_eq!(parse_side("720px"), Ok(Some(720)));
        assert!(parse_side("12.5").is_err() && parse_side("4").is_err());
    }

    #[test]
    fn custom_settings_make_the_target() {
        let sized = custom(Some(25.), Format::Mp4);
        assert_eq!(sized.fit, Fit::Size(25 * MB));
        assert_eq!(sized.suffix, "custom");
        // Stills take a size now (Flect's Image/Compress); a GIF does not.
        assert_eq!(custom(Some(1.), Format::Webp).fit, Fit::Size(MB));
        assert_eq!(custom(Some(1.), Format::Gif).fit, Fit::Quality { max_bytes: None });
        // Custom's fields do not touch the other presets.
        let fields = Custom { size_mb: Some(3.), longest: Some(100), format: Format::Gif };
        assert_eq!(Target::new(preset(PresetId::X), &fields), target(PresetId::X));
    }

    #[test]
    fn discord_follows_flects_draft() {
        let plan = plan(&clip(40., 1920, 1080), &target(PresetId::Discord)).unwrap();
        // Light stereo AAC is copied as it is.
        assert_eq!(plan.sound, Sound::Copy { kbps: 128 });
        // 93% of the safe target over 40 s, less sound and reserve.
        assert_eq!(plan.video, Some(VideoRate::Bitrate(1701)));
        assert_eq!(plan.limit, Some(convert_size::safe_target(10 * MB)));
        // 1701 kbps is too few bits at 30 fps: 24.
        assert_eq!((plan.size_out, plan.fps_out), (Some((1920, 1080)), Some(24.)));
        // Already an MP4 with nothing to drop: nothing to copy first.
        assert!(plan.stages.is_empty());
        assert_eq!(plan.describe(), "1080p 30 fps -> 1080p 24 fps, about 8.7 MB, MP4");
        assert_eq!(plan.search().next(), Some(Attempt::Encode(Some(1701))));
    }

    #[test]
    fn a_long_clip_steps_down_and_a_far_too_long_one_is_refused() {
        // Two minutes: 479 kbps, enough bits only at 480p and 24 fps.
        let plan = plan(&clip(120., 1920, 1080), &target(PresetId::Discord)).unwrap();
        assert_eq!((plan.size_out, plan.fps_out), (Some((852, 480)), Some(24.)));
        assert_eq!(plan.describe(), "1080p 30 fps -> 480p 24 fps, about 8.7 MB, MP4");
        // Half an hour: under Flect's 80 kbps floor.
        let discord = target(PresetId::Discord);
        let unfit = super::plan(&clip(1800., 1920, 1080), &discord).unwrap_err();
        assert!(matches!(unfit, Unfit::TooSmall { kbps } if kbps < 80), "{unfit:?}");
        assert!(unfit.describe(&discord).starts_with("Too long for this size: the picture would get 0 kbps"));
    }

    #[test]
    fn a_file_already_under_the_target_is_left_alone() {
        let discord = target(PresetId::Discord);
        let unfit = plan(&probe(CLIP), &discord).unwrap_err();
        assert_eq!(unfit, Unfit::AlreadySmall { bytes: 356_103 });
        assert_eq!(unfit.describe(&discord), "Already under 10 MB (347.8 KB): nothing to do.");
        // A still in the same format already under; another format is made.
        let mut webp = probe(PHOTO);
        webp.video.as_mut().unwrap().codec = "webp".into();
        assert!(matches!(plan(&webp, &custom(Some(1.), Format::Webp)), Err(Unfit::AlreadySmall { .. })));
        assert!(plan(&probe(PHOTO), &custom(Some(1.), Format::Webp)).is_ok());
    }

    #[test]
    fn copies_come_first_where_they_can_help() {
        // An H.264 .mov with stereo AAC at 192 kbps: copy into an MP4 can
        // not fit the sound as it is, so keep the picture and encode it.
        let mut mov = clip(40., 1920, 1080);
        mov.container = "mov,mp4,m4a,3gp,3g2,mj2".into();
        mov.audio.as_mut().unwrap().kbps = Some(192);
        let plan = plan(&mov, &target(PresetId::Discord)).unwrap();
        assert_eq!(plan.sound, Sound::Encode { kbps: 128 });
        assert_eq!(plan.stages, [Attempt::SoundOnly]);
        // From a Matroska file, copying into an MP4 is tried first.
        let mut mkv = clip(40., 1920, 1080);
        mkv.container = "matroska,webm".into();
        let plan = super::plan(&mkv, &target(PresetId::Discord)).unwrap();
        assert_eq!(plan.stages, [Attempt::Remux]);
        // A size asked of the picture rules copying out.
        let small = Target::new(
            preset(PresetId::Custom),
            &Custom { size_mb: Some(10.), longest: Some(1280), format: Format::Mp4 },
        );
        let plan = super::plan(&mkv, &small).unwrap();
        assert!(plan.stages.is_empty());
        assert_eq!(plan.size_out.map(|(w, _)| w <= 1280), Some(true));
    }

    #[test]
    fn x_takes_a_quality_encode_capped_by_its_limit_and_refuses_long_clips() {
        let x = target(PresetId::X);
        let plan = plan(&clip(30., 3840, 2160), &x).unwrap();
        assert_eq!(plan.size_out, Some((1920, 1080)));
        let room = convert_size::video_kbps(convert_size::safe_target(512 * MB), 30., 128) as u32;
        assert_eq!(plan.video, Some(VideoRate::Quality { max_kbps: Some(room) }));
        assert_eq!(plan.describe(), "2160p -> 1080p, MP4");
        let args = attempt_args(&plan, Attempt::Encode(None), &x264(), "in", "out").join(" ");
        assert!(args.contains(&format!("-crf 20 -preset medium -maxrate {room}k -bufsize {}k", room * 2)), "{args}");

        let unfit = super::plan(&clip(185., 1920, 1080), &x).unwrap_err();
        assert_eq!(unfit, Unfit::TooLong { max: 140, actual: 185. });
        assert_eq!(unfit.describe(&x), "Runs 3:05; X takes up to 2:20. Shorten it first.");
    }

    #[test]
    fn reels_and_tiktoks_keep_an_upright_clip_upright() {
        for id in [PresetId::Instagram, PresetId::TikTok] {
            let plan = plan(&probe(UPRIGHT), &target(id)).unwrap();
            assert_eq!(plan.size_out, Some((1080, 1920)));
            // Light AAC is copied; the second track is dropped by the map.
            assert_eq!(plan.sound, Sound::Copy { kbps: 96 });
            assert_eq!(plan.describe(), "1080p, MP4");
        }
    }

    #[test]
    fn each_format_wants_its_kind_of_file() {
        let (photo, song) = (probe(PHOTO), probe(SONG));
        for id in [PresetId::Discord, PresetId::X, PresetId::Gif] {
            assert_eq!(plan(&photo, &target(id)), Err(Unfit::Still), "{id:?}");
            assert_eq!(plan(&song, &target(id)), Err(Unfit::NoPicture), "{id:?}");
        }
        assert_eq!(plan(&photo, &target(PresetId::Mp3)), Err(Unfit::NoSound));
        assert_eq!(plan(&song, &target(PresetId::Webp)), Err(Unfit::NoPicture));

        assert_eq!(plan(&photo, &target(PresetId::Webp)).unwrap().describe(), "1600x1200, WebP");
        let jpeg = plan(&probe(CLIP), &target(PresetId::Jpeg)).unwrap();
        assert_eq!(jpeg.describe(), "1920x1080, first frame, JPEG");
        // Flect's GIF: at most 640 wide, 15 fps.
        let gif = plan(&probe(CLIP), &target(PresetId::Gif)).unwrap();
        assert_eq!(gif.size_out, Some((640, 360)));
        assert_eq!(gif.describe(), "1080p -> 360p, 15 fps, GIF");
        let mp3 = plan(&song, &target(PresetId::Mp3)).unwrap();
        assert_eq!(mp3.describe(), "Sound only, 192 kbps, about 188.6 KB, MP3");
        let still = plan(&photo, &custom(Some(1.), Format::Webp)).unwrap();
        assert_eq!(still.describe(), "1600x1200, under 1 MB, WebP");
        assert_eq!(still.search().next(), Some(Attempt::Still { quality: Some(50), size: (1600, 1200) }));
    }

    #[test]
    fn a_custom_size_picks_the_mp3_rate_that_fits() {
        let one_mb = custom(Some(1.), Format::Mp3);
        // The safe target over 60 s is 124 kbps, less 4: 112 is the rate under.
        let plan = plan(&clip(60., 1920, 1080), &one_mb).unwrap();
        assert_eq!(plan.sound, Sound::Encode { kbps: 112 });
        let unfit = super::plan(&clip(600., 1920, 1080), &one_mb).unwrap_err();
        assert!(matches!(unfit, Unfit::TooSmall { .. }));
        assert!(unfit.describe(&one_mb).contains("bigger size"));
    }

    const IN: &str = "C:/work/-odd name 日本 \"q\".mov";
    const OUT: &str = "C:/work/exports/.convert-1/~try-1.mp4";
    const HEAD: [&str; 9] = [
        "-hide_banner", "-nostdin", "-nostats", "-loglevel", "error", "-progress", "pipe:1", "-n", "-i",
    ];

    /// What follows the input in every try.
    const STRIP: &str = "-map_metadata -1 -map_chapters -1 -fflags +bitexact";

    fn expected(rest: &[&str]) -> Vec<String> {
        let mut all: Vec<String> = HEAD.iter().map(|arg| arg.to_string()).collect();
        all.push(format!("file:{IN}"));
        all.extend(STRIP.split(' ').map(str::to_string));
        all.extend(rest.iter().map(|arg| arg.to_string()));
        all
    }

    #[test]
    fn each_try_has_exact_arguments() {
        let discord = target(PresetId::Discord);
        let plan = plan(&clip(120., 1920, 1080), &discord).unwrap();
        assert_eq!(
            attempt_args(&plan, Attempt::Encode(Some(479)), &x264(), IN, OUT),
            expected(&[
                "-map", "0:V:0", "-map", "0:a:0", "-vf", "scale=852:480,setsar=1,fps=24",
                "-c:v", "libx264", "-b:v", "479k", "-preset", "medium", "-maxrate", "479k", "-bufsize", "958k",
                "-pix_fmt", "yuv420p",
                "-c:a", "copy", "-movflags", "+faststart", "-f", "mp4", &format!("file:{OUT}"),
            ])
        );
        // On the GPU: NVENC's own arguments, no pixel format.
        let nvenc = Encoder { name: "h264_nvenc".into(), hardware: Some(Hardware::Nvenc) };
        let gpu = attempt_args(&plan, Attempt::Encode(Some(479)), &nvenc, IN, OUT).join(" ");
        assert!(gpu.contains("-c:v h264_nvenc -b:v 479k -preset p4 -rc vbr -c:a copy"), "{gpu}");
        assert_eq!(
            attempt_args(&plan, Attempt::Remux, &x264(), IN, OUT),
            expected(&[
                "-map", "0:V:0", "-map", "0:a:0?", "-c", "copy", "-movflags", "+faststart",
                "-f", "mp4", &format!("file:{OUT}"),
            ])
        );
        let mut heavy = clip(40., 1920, 1080);
        heavy.audio.as_mut().unwrap().kbps = Some(320);
        let plan = super::plan(&heavy, &discord).unwrap();
        assert_eq!(
            attempt_args(&plan, Attempt::SoundOnly, &x264(), IN, OUT),
            expected(&[
                "-map", "0:V:0", "-map", "0:a:0?", "-c:v", "copy", "-c:a", "aac", "-b:a", "128k",
                "-movflags", "+faststart", "-f", "mp4", &format!("file:{OUT}"),
            ])
        );
    }

    #[test]
    fn gifs_sounds_and_stills_get_their_encoders() {
        let joined = |plan: &Plan, attempt| attempt_args(plan, attempt, &x264(), "in", "out").join(" ");
        let gif = plan(&probe(CLIP), &target(PresetId::Gif)).unwrap();
        assert_eq!(
            joined(&gif, Attempt::Plain),
            [&HEAD.join(" ")[..], "file:in", STRIP, "-map 0:V:0 -vf fps=15,scale=640:360:flags=lanczos,split[a][b];\
             [a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle \
             -loop 0 -f gif file:out"]
            .join(" ")
        );
        let mp3 = plan(&probe(SONG), &target(PresetId::Mp3)).unwrap();
        assert!(joined(&mp3, Attempt::Plain).ends_with("-map 0:a:0 -c:a libmp3lame -b:a 192k -f mp3 file:out"));
        let photo = probe(PHOTO);
        let webp = plan(&photo, &target(PresetId::Webp)).unwrap();
        let attempt = webp.search().next().unwrap();
        assert!(joined(&webp, attempt).ends_with("-map 0:V:0 -frames:v 1 -c:v libwebp -quality 80 -f webp file:out"));
        let jpeg = plan(&photo, &custom(Some(1.), Format::Jpeg)).unwrap();
        let smaller = Attempt::Still { quality: Some(72), size: (1280, 960) };
        assert!(joined(&jpeg, smaller).ends_with(
            "-vf scale=1280:960 -frames:v 1 -c:v mjpeg -q:v 10 -flags:v +bitexact -update 1 -f image2 file:out"
        ));
        assert_eq!((jpeg_qscale(95), jpeg_qscale(5), jpeg_qscale(100)), (3, 30, 2));
        // A clip without sound has none in the output either.
        let silent = plan(&clip(10., 1280, 720), &target(PresetId::TikTok)).unwrap();
        let mut silent = silent;
        silent.sound = Sound::None;
        assert!(joined(&silent, Attempt::Encode(None)).contains(" -an "));
        assert_eq!(
            ffprobe_args("C:/a b.mp4"),
            [
                "-v", "error", "-print_format", "json", "-show_format", "-show_streams",
                "-show_frames", "-read_intervals", "%+#1", "-pattern_type", "none", "-i",
                "file:C:/a b.mp4",
            ]
        );
    }

    #[test]
    fn a_picture_read_as_numbered_is_read_by_its_own_name() {
        // A JPEG comes through the image2 demuxer, which would read
        // `50%d.jpg` as `500.jpg`: ffmpeg is told to take the name as it is.
        let jpeg = parse_probe(SIDEWAYS_PHOTO).unwrap();
        let webp = plan(&jpeg, &target(PresetId::Webp)).unwrap();
        assert!(webp.literal_name);
        let attempt = webp.search().next().unwrap();
        let args = attempt_args(&webp, attempt, &x264(), "C:/p/50%d.jpg", OUT);
        assert!(args.join(" ").contains(" -n -pattern_type none -i file:C:/p/50%d.jpg "), "{args:?}");
        // Other inputs do not get it: ffmpeg refuses it for their demuxers.
        let png = plan(&probe(PHOTO), &target(PresetId::Webp)).unwrap();
        let clip = plan(&clip(40., 1920, 1080), &target(PresetId::Discord)).unwrap();
        for plan in [png, clip] {
            assert!(!plan.literal_name);
            let attempt = plan.search().next().unwrap();
            let args = attempt_args(&plan, attempt, &x264(), IN, OUT);
            assert!(!args.iter().any(|arg| arg == "-pattern_type"), "{args:?}");
        }
    }

    /// A plan for every kind of target, with the copies it tries and its
    /// first encode.
    fn every_try() -> Vec<(Plan, Attempt)> {
        let photo = probe(PHOTO);
        let mut mkv = clip(40., 1920, 1080);
        mkv.container = "matroska".into();
        mkv.audio.as_mut().unwrap().kbps = Some(320);
        let cases = [
            (mkv, target(PresetId::Discord)),
            (clip(60., 1920, 1080), target(PresetId::X)),
            (probe(UPRIGHT), target(PresetId::TikTok)),
            (probe(CLIP), target(PresetId::Gif)),
            (probe(SONG), target(PresetId::Mp3)),
            (photo.clone(), target(PresetId::Webp)),
            (photo, custom(Some(1.), Format::Jpeg)),
        ];
        let mut tries = Vec::new();
        for (source, target) in cases {
            let plan = plan(&source, &target).unwrap();
            let mut attempts = plan.stages.clone();
            attempts.extend(plan.search().next());
            tries.extend(attempts.into_iter().map(|attempt| (plan.clone(), attempt)));
        }
        // Both ways of copying are among them.
        assert!(tries.iter().any(|(_, attempt)| *attempt == Attempt::Remux));
        assert!(tries.iter().any(|(_, attempt)| *attempt == Attempt::SoundOnly));
        tries
    }

    /// A 640x360 JPEG whose EXIF says to show it a quarter turn round:
    /// ffprobe 8.1 with `ffprobe_args`, cut down to the fields read. The
    /// turn is only on its first frame.
    const SIDEWAYS_PHOTO: &str = r#"{
        "frames": [{"media_type": "video", "stream_index": 0, "width": 640, "height": 360,
                    "tags": {"Make": "TestMake", "Model": "TestPhone 9", "GPSInfo/GPSLatitudeRef": "N"},
                    "side_data_list": [{"side_data_type": "3x3 displaymatrix", "rotation": -90},
                                       {"side_data_type": "EXIF metadata", "size": 217}]}],
        "streams": [{"index": 0, "codec_name": "mjpeg", "codec_type": "video", "width": 640, "height": 360,
                     "avg_frame_rate": "25/1", "duration": "0.040000", "disposition": {"attached_pic": 0}}],
        "format": {"format_name": "image2", "duration": "0.040000", "size": "18029"}
    }"#;

    /// A phone clip in H.264, stored 1920x1080 with a quarter turn, its
    /// sound to encode (PCM), and too big for Discord as it is.
    fn sideways_phone_clip() -> Probe {
        let mut phone = probe(UPRIGHT);
        phone.video.as_mut().unwrap().codec = "h264".into();
        phone.audio.as_mut().unwrap().codec = "pcm_s16le".into();
        phone.bytes = Some(50 * MB);
        phone
    }

    #[test]
    fn nothing_of_the_source_comes_along() {
        for (plan, attempt) in every_try() {
            let args = attempt_args(&plan, attempt, &x264(), IN, OUT);
            let joined = args.join(" ");
            // No tags, no chapters, no ffmpeg version: options of the
            // output, so right after the input.
            assert!(joined.contains(&format!("file:{IN} {STRIP} ")), "{attempt:?}: {joined}");
            // Nothing puts a tag back.
            assert!(!args.iter().any(|arg| arg.starts_with("-metadata")), "{joined}");
            assert_eq!(args.iter().filter(|arg| arg.starts_with("-map_metadata")).count(), 1);
            // Only the picture and the first sound are mapped: no
            // attachment, data track, subtitle or cover picture comes along.
            let maps: Vec<&str> = args
                .windows(2)
                .filter(|pair| pair[0] == "-map")
                .map(|pair| pair[1].as_str())
                .collect();
            assert!(!maps.is_empty(), "{joined}");
            assert!(maps.iter().all(|map| ["0:V:0", "0:a:0", "0:a:0?"].contains(map)), "{maps:?}");
            // A JPEG without ffmpeg's comment.
            if plan.format == Format::Jpeg {
                assert!(joined.contains(" -c:v mjpeg -q:v 17 -flags:v +bitexact -update 1 "), "{joined}");
            }
        }
    }

    #[test]
    fn copies_keep_the_turn_and_the_colours() {
        let phone = sideways_phone_clip();
        let discord = target(PresetId::Discord);
        let plan = plan(&phone, &discord).unwrap();
        assert_eq!(plan.size_in, Some((1080, 1920)));
        assert_eq!(plan.stages, [Attempt::SoundOnly]);
        let mut light = sideways_phone_clip();
        light.audio.as_mut().unwrap().codec = "aac".into();
        let remux = super::plan(&light, &discord).unwrap();
        assert_eq!(remux.stages, [Attempt::Remux]);
        // A copied picture is the stream as it is: its display matrix (the
        // turn) and colour tags go with it. Nothing filters, turns or
        // retags it.
        let changes = [
            "-vf", "-filter", "-bsf", "-display_rotation", "-autorotate", "-noautorotate", "-color_primaries",
            "-color_trc", "-colorspace", "-color_range", "-pix_fmt",
        ];
        for (plan, attempt) in [(&plan, Attempt::SoundOnly), (&remux, Attempt::Remux)] {
            let args = attempt_args(plan, attempt, &x264(), IN, OUT);
            assert!(args.windows(2).any(|pair| pair == ["-c:v", "copy"] || pair == ["-c", "copy"]), "{args:?}");
            assert!(!args.iter().any(|arg| changes.iter().any(|change| arg.starts_with(change))), "{args:?}");
        }
        // An encode is scaled the way it shows: ffmpeg turns the picture
        // upright first. No colour is set over the source's.
        let smaller = Target::new(
            preset(PresetId::Custom),
            &Custom { size_mb: None, longest: Some(1280), format: Format::Mp4 },
        );
        let encode = super::plan(&phone, &smaller).unwrap();
        let args = attempt_args(&encode, Attempt::Encode(None), &x264(), IN, OUT);
        assert!(args.windows(2).any(|pair| pair == ["-vf", "scale=720:1280,setsar=1"]), "{args:?}");
        let kept = &changes[3..10];
        assert!(!args.iter().any(|arg| kept.iter().any(|change| arg.starts_with(change))), "{args:?}");
        assert!(!args.iter().any(|arg| arg.contains("transpose") || arg.contains("setparams")), "{args:?}");
    }

    #[test]
    fn a_sideways_photo_is_planned_the_way_it_shows() {
        let photo = probe(SIDEWAYS_PHOTO);
        assert_eq!(photo.video.as_ref().map(|video| (video.width, video.height)), Some((360, 640)));
        assert!(photo.still);
        assert_eq!(photo.facts(), "360x640 · 17.6 KB");
        // Made smaller, it stays upright.
        let webp = plan(&photo, &custom(Some(1.), Format::Webp)).unwrap();
        assert_eq!(webp.size_out, Some((360, 640)));
        let smaller = Attempt::Still { quality: Some(72), size: (180, 320) };
        let args = attempt_args(&webp, smaller, &x264(), IN, OUT);
        assert!(args.windows(2).any(|pair| pair == ["-vf", "scale=180:320"]), "{args:?}");
        let fields = Custom { size_mb: None, longest: Some(320), format: Format::Jpeg };
        let jpeg = plan(&photo, &Target::new(preset(PresetId::Custom), &fields)).unwrap();
        assert_eq!(jpeg.size_out, Some((180, 320)));
        // The first frame of another stream says nothing of this one.
        let other = SIDEWAYS_PHOTO.replace(r#""stream_index": 0"#, r#""stream_index": 1"#);
        assert_eq!(probe(&other).video.map(|video| (video.width, video.height)), Some((640, 360)));
    }

    #[test]
    fn no_file_name_can_read_as_an_option() {
        for (plan, attempt) in every_try() {
            let args = attempt_args(&plan, attempt, &x264(), IN, OUT);
            // Never written over; every name is one argument behind
            // `file:`; the container is named, and the output is last.
            assert!(args.contains(&"-n".to_string()), "{attempt:?}");
            assert!(args.contains(&format!("file:{IN}")));
            assert!(!args.iter().any(|arg| arg == IN || arg == OUT));
            let f = args.iter().position(|arg| arg == "-f").unwrap();
            assert_eq!(f + 3, args.len(), "{attempt:?}");
            assert_eq!(args.last().unwrap(), &format!("file:{OUT}"));
        }
    }

    #[test]
    fn outputs_are_named_from_the_source_and_never_taken() {
        assert_eq!(output_name("clip.mp4", "discord", Format::Mp4, 1), "clip discord.mp4");
        assert_eq!(output_name("clip.mp4", "discord", Format::Mp4, 2), "clip discord 2.mp4");
        assert_eq!(output_name("song.wav", "", Format::Mp3, 1), "song.mp3");
        assert_eq!(output_name("photo.PNG", "", Format::Jpeg, 3), "photo 3.jpg");
        assert_eq!(output_name("-日本 の 動画.mov", "x", Format::Mp4, 1), "-日本 の 動画 x.mp4");
        assert_eq!(output_name(".hidden", "", Format::Gif, 1), ".hidden.gif");
        let long = format!("{}. end.mp4", "a".repeat(MAX_STEM_CHARS - 1));
        assert_eq!(output_name(&long, "", Format::Webp, 1), format!("{}.webp", "a".repeat(MAX_STEM_CHARS - 1)));
        let taken = ["clip discord.mp4", "clip discord 2.mp4"];
        let free = free_output_name("clip.mp4", "discord", Format::Mp4, |name| taken.contains(&name));
        assert_eq!(free.as_deref(), Some("clip discord 3.mp4"));
        assert_eq!(free_output_name("clip.mp4", "x", Format::Mp4, |_| true), None);
    }

    #[test]
    fn progress_lines_become_a_fraction() {
        let text = "frame=60\nfps=0.00\nbitrate=N/A\nout_time_us=2000000\nout_time_ms=2000000\n\
                    out_time=00:00:02.000000\nspeed=4.42x\nprogress=continue\n\
                    out_time_us=N/A\nprogress=continue\n\
                    out_time_us=-9223372036854775807\nout_time_ms=6000000\nprogress=end\n";
        let mut reader = ProgressReader::default();
        let ticks: Vec<f64> = text.lines().filter_map(|line| reader.line(line)).collect();
        assert_eq!(ticks, [2., 2., 6.]);
        assert_eq!(run_fraction(2., Some(8.)), Some(0.25));
        assert_eq!(run_fraction(99., Some(8.)), Some(1.));
        assert_eq!(run_fraction(2., None), None);
    }

    #[test]
    fn a_run_is_done_only_with_an_output() {
        let none: Vec<String> = Vec::new();
        assert_eq!(ending(true, &none, Some(1200)), Ending::Done(1200));
        // ffmpeg 8 exits 0 after refusing to write over a file.
        let refused = vec!["File 'file:x' already exists. Exiting.".to_string()];
        assert_eq!(ending(true, &refused, Some(1200)), Ending::Failed(refused.clone()));
        assert_eq!(ending(true, &none, Some(0)), Ending::Failed(vec!["ffmpeg stopped without saying why.".into()]));
        let error = vec!["Error opening input: Invalid data found".to_string()];
        assert_eq!(ending(false, &error, None), Ending::Failed(error.clone()));
    }

    #[test]
    fn sizes_read_as_the_sites_count_them() {
        assert_eq!(saving(8 * MB, Some(100 * MB)).as_deref(), Some("92% smaller"));
        assert_eq!(saving(112, Some(100)).as_deref(), Some("12% larger"));
        assert_eq!(saving(1000, Some(1001)).as_deref(), Some("about the same size"));
        assert_eq!(saving(1000, None), None);
        assert_eq!(mb(10 * MB), "10 MB");
        assert_eq!(mb(24_500_000), "24.5 MB");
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
        assert!(queue.is_empty() && queue.next().is_none());
        let a = queue.push(job("a.mp4"));
        let b = queue.push(job("b.mp4"));
        let c = queue.push(job("c.mp4"));
        assert_eq!(queue.get(a).unwrap().state, JobState::Waiting);
        assert_eq!(queue.next(), Some(a));
        let running = JobState::Running { step: "Encoding".into(), done: None };
        assert!(queue.set(a, running.clone()));
        assert_eq!((queue.running(), queue.next()), (Some(a), None));
        assert!(queue.cancel_waiting(b) && !queue.cancel_waiting(a));
        let done = JobState::Done { output: PathBuf::from("C:/work/exports/a discord.mp4"), bytes: 8 * MB };
        assert!(queue.set(a, done));
        // What a job became stays.
        assert!(!queue.set(a, running) && !queue.set(99, JobState::Waiting));
        assert_eq!(queue.next(), Some(c));
        assert!(queue.has_finished() && queue.clear_finished());
        assert_eq!(queue.jobs().iter().map(|job| job.id).collect::<Vec<_>>(), [c]);
    }

    #[test]
    fn jobs_say_what_they_became() {
        let mut done = job("clip.mp4");
        done.state = JobState::Done { output: PathBuf::from("C:/work/exports/clip discord.mp4"), bytes: 8 * MB };
        assert_eq!(
            done.log_line("exports/clip discord.mp4"),
            "Converted clip.mp4 (Discord) to exports/clip discord.mp4: 7.6 MB, 92% smaller"
        );
        let mut over = job("clip.mp4");
        over.state = JobState::Done { output: PathBuf::from("C:/work/exports/clip discord.mp4"), bytes: 11_334_208 };
        assert_eq!(over.missed_size(11_334_208), Some(10 * MB));
        assert_eq!(over.missed_size(10 * MB), None);
        assert!(over.log_line("x").ends_with("89% smaller, over the 10 MB target"));
        let mut failed = job("clip.mp4");
        failed.state = JobState::Failed(vec!["first".into(), "Conversion failed!".into()]);
        assert_eq!(failed.log_line(""), "Could not convert clip.mp4 (Discord): Conversion failed!");
        assert_eq!(job("clip.mp4").log_line(""), "Cancelled converting clip.mp4 (Discord)");
    }
}
