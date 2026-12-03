// Ported from Flect (https://github.com/Ko7ayuki/Flect), Apache License 2.0,
// Copyright 2026 Konayukiw, tag flect-1.2 (commit 9caf61b):
// src/App/Video/Encoder.cs and src/App/Video/Hardware.cs.
// Rewritten in Rust and changed: only H.264 for MP4, the "Balanced"
// priority only, the software encoder chosen from what the installed ffmpeg
// offers (libx264, OpenH264, Media Foundation, then MPEG-4 Part 2) instead
// of assuming libx264, libx264 held to its rate by a cap (not in Flect: its
// average rate alone overshot 2.4 times on a noisy clip), and the hardware
// probe cached for the session rather than in a file. See
// THIRD_PARTY_NOTICES.md.

//! Which encoder makes the picture of an MP4: the user's GPU when it works
//! here, otherwise a software encoder this ffmpeg has. Pure, tested without
//! ffmpeg: what ffmpeg says is read by `crate::convert_run`.

use std::collections::HashSet;

/// A GPU's H.264 encoder (Flect's `HardwareEncoder`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hardware {
    Nvenc,
    Qsv,
    Amf,
}

impl Hardware {
    /// In the order Flect tries them.
    pub const ALL: [Hardware; 3] = [Hardware::Nvenc, Hardware::Qsv, Hardware::Amf];

    pub fn label(self) -> &'static str {
        match self {
            Hardware::Nvenc => "NVIDIA NVENC",
            Hardware::Qsv => "Intel Quick Sync",
            Hardware::Amf => "AMD AMF",
        }
    }

    /// ffmpeg's name for its H.264 encoder.
    pub fn h264(self) -> &'static str {
        match self {
            Hardware::Nvenc => "h264_nvenc",
            Hardware::Qsv => "h264_qsv",
            Hardware::Amf => "h264_amf",
        }
    }
}

/// Software H.264 encoders, best first. libx264 is GPL, so an LGPL build of
/// ffmpeg lacks it; OpenH264 (BSD) and Windows' Media Foundation are the
/// ones such builds carry.
const SOFTWARE_H264: [&str; 3] = ["libx264", "libopenh264", "h264_mf"];

/// The last resort: MPEG-4 Part 2, built into every ffmpeg. Some sites do
/// not play it inline.
pub const LAST_RESORT: &str = "mpeg4";

/// The encoder a job uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Encoder {
    pub name: String,
    /// `None`: it runs on the CPU.
    pub hardware: Option<Hardware>,
}

impl Encoder {
    fn software(name: &str) -> Encoder {
        Encoder {
            name: name.to_string(),
            hardware: None,
        }
    }

    /// Not H.264: worth a word in the view.
    pub fn is_last_resort(&self) -> bool {
        self.name == LAST_RESORT
    }
}

/// ffmpeg's arguments to list its encoders.
pub const LIST_ARGS: [&str; 2] = ["-hide_banner", "-encoders"];

/// The encoder names in what `ffmpeg -hide_banner -encoders` printed: the
/// second word of each line that starts with a V, A or S flag (Flect's
/// `Encoder.Probe`).
pub fn parse_encoders(text: &str) -> HashSet<String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            if line.len() < 8 || !line.starts_with(['V', 'A', 'S']) {
                return None;
            }
            // The legend's lines ("V..... = Video") name no encoder.
            line.split_whitespace().nth(1).filter(|name| *name != "=").map(str::to_string)
        })
        .collect()
}

/// The GPUs whose encoder this ffmpeg lists, in the order to test them.
pub fn hardware_listed(installed: &HashSet<String>) -> Vec<Hardware> {
    Hardware::ALL
        .into_iter()
        .filter(|hardware| installed.contains(hardware.h264()))
        .collect()
}

/// A one-second encode of a black frame, which fails unless the GPU and its
/// driver can encode (Flect's `Hardware.CanEncode`).
pub fn hardware_test_args(hardware: Hardware) -> Vec<String> {
    [
        "-hide_banner", "-loglevel", "error", "-nostdin",
        "-f", "lavfi", "-i", "color=c=black:s=320x240:d=1",
        "-c:v", hardware.h264(), "-f", "null", "-",
    ]
    .map(str::to_string)
    .to_vec()
}

/// The software encoder for H.264 this ffmpeg has, without assuming
/// libx264 (Flect's `Encoder.Software` falls back to libx264 whatever).
pub fn software(installed: &HashSet<String>) -> Encoder {
    let name = SOFTWARE_H264
        .into_iter()
        .find(|name| installed.contains(*name))
        .unwrap_or(LAST_RESORT);
    Encoder::software(name)
}

/// The encoder for a job (Flect's `Encoder.Preferred`): the `wanted` GPU
/// when its test encode passed (`usable`), the software encoder otherwise.
pub fn choose(installed: &HashSet<String>, usable: &[Hardware], wanted: Option<Hardware>) -> Encoder {
    match wanted {
        Some(hardware) if usable.contains(&hardware) && installed.contains(hardware.h264()) => Encoder {
            name: hardware.h264().to_string(),
            hardware: Some(hardware),
        },
        _ => software(installed),
    }
}

/// What to run instead when a GPU encode fails (Flect's
/// `Encoder.CpuFallback`); `None` for an encoder already on the CPU.
pub fn cpu_fallback(encoder: &Encoder, installed: &HashSet<String>) -> Option<Encoder> {
    encoder.hardware.map(|_| software(installed))
}

/// Kbps a software encoder without a quality scale is given for "as good as
/// it needs to look", by the picture's short side. Not Flect's: Flect only
/// asks quality of encoders that have a scale.
fn quality_kbps(short: u32) -> u32 {
    match short {
        1000.. => 8000,
        700.. => 5000,
        460.. => 2500,
        340.. => 1200,
        _ => 800,
    }
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| arg.to_string()).collect()
}

/// The encoder at an average bit rate (Flect's `Encoder.Bitrate`, Balanced).
pub fn bitrate_args(encoder: &Encoder, kbps: u32) -> Vec<String> {
    let mut list = vec!["-c:v".to_string(), encoder.name.clone(), "-b:v".to_string(), format!("{kbps}k")];
    list.extend(match encoder.hardware {
        Some(Hardware::Nvenc) => args(&["-preset", "p4", "-rc", "vbr"]),
        Some(Hardware::Qsv) => args(&["-preset", "medium"]),
        Some(Hardware::Amf) => args(&["-quality", "balanced"]),
        None => match encoder.name.as_str() {
            // The cap keeps x264 on the rate where its average alone misses
            // a short or noisy clip by far (2.4 times on pure noise).
            "libx264" => vec![
                "-preset".into(),
                "medium".into(),
                "-maxrate".into(),
                format!("{kbps}k"),
                "-bufsize".into(),
                format!("{}k", kbps * 2),
            ],
            // OpenH264 aims at a quality unless told to hold the rate.
            "libopenh264" => args(&["-rc_mode", "bitrate"]),
            _ => Vec::new(),
        },
    });
    list
}

/// The encoder at a steady quality (Flect's `Encoder.Quality`, Balanced).
/// An encoder without a quality scale gets a bit rate fit for `short`.
pub fn quality_args(encoder: &Encoder, short: u32) -> Vec<String> {
    let mut list = vec!["-c:v".to_string(), encoder.name.clone()];
    list.extend(match encoder.hardware {
        Some(Hardware::Nvenc) => args(&["-preset", "p4", "-rc", "vbr", "-cq", "23", "-b:v", "0"]),
        Some(Hardware::Qsv) => args(&["-preset", "medium", "-global_quality", "23"]),
        Some(Hardware::Amf) => args(&["-quality", "balanced", "-rc", "cqp", "-qp_i", "24", "-qp_p", "24"]),
        None => match encoder.name.as_str() {
            "libx264" => args(&["-crf", "20", "-preset", "medium"]),
            "mpeg4" => args(&["-qscale:v", "3"]),
            _ => return bitrate_args(encoder, quality_kbps(short)),
        },
    });
    list
}

/// The pixel format, given to software encoders only (Flect's
/// `Encoder.PixelFormat`): the one every player takes.
pub fn pixel_format_args(encoder: &Encoder) -> Vec<String> {
    match encoder.hardware {
        Some(_) => Vec::new(),
        None => args(&["-pix_fmt", "yuv420p"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut from `ffmpeg -hide_banner -encoders` of the 8.1 full build.
    const GPL: &str = "Encoders:
 V..... = Video
 A..... = Audio
 ------
 V....D libx264              libx264 H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (codec h264)
 V....D h264_amf             AMD AMF H.264 Encoder (codec h264)
 V....D h264_mf              H264 via MediaFoundation (codec h264)
 V....D h264_nvenc           NVIDIA NVENC H.264 encoder (codec h264)
 V..... h264_qsv             H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (Intel Quick Sync Video acceleration) (codec h264)
 V.S..D mpeg4                MPEG-4 part 2
 A....D aac                  AAC (Advanced Audio Coding)
 S..... srt                  SubRip subtitle";

    fn installed(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn encoders_are_read_from_the_list() {
        let found = parse_encoders(GPL);
        for name in ["libx264", "h264_amf", "h264_mf", "h264_nvenc", "h264_qsv", "mpeg4", "aac", "srt"] {
            assert!(found.contains(name), "{name}");
        }
        // The legend and the rule are not encoders.
        assert!(!found.contains("=") && !found.contains("------"));
        assert_eq!(found.len(), 8);
        assert_eq!(hardware_listed(&found), Hardware::ALL);
    }

    #[test]
    fn the_cpu_encoder_is_one_this_ffmpeg_has() {
        assert_eq!(software(&parse_encoders(GPL)).name, "libx264");
        // An LGPL build: no libx264.
        let lgpl = installed(&["libopenh264", "h264_mf", "mpeg4", "h264_nvenc"]);
        assert_eq!(software(&lgpl).name, "libopenh264");
        assert_eq!(software(&installed(&["h264_mf", "mpeg4"])).name, "h264_mf");
        let bare = software(&installed(&["mpeg4"]));
        assert_eq!(bare.name, "mpeg4");
        assert!(bare.is_last_resort());
        // Even a list that could not be read gives an encoder to try.
        assert_eq!(software(&HashSet::new()).name, LAST_RESORT);
    }

    #[test]
    fn a_gpu_is_used_only_when_wanted_and_working() {
        let all = parse_encoders(GPL);
        let nvenc = choose(&all, &[Hardware::Nvenc], Some(Hardware::Nvenc));
        assert_eq!(nvenc, Encoder { name: "h264_nvenc".into(), hardware: Some(Hardware::Nvenc) });
        // Listed but its test encode failed: the CPU.
        assert_eq!(choose(&all, &[Hardware::Nvenc], Some(Hardware::Qsv)).name, "libx264");
        // Not wanted: the CPU, as Flect starts.
        assert_eq!(choose(&all, &[Hardware::Nvenc], None).name, "libx264");
        // A failed GPU encode falls back to the CPU; a CPU one has nowhere to go.
        assert_eq!(cpu_fallback(&nvenc, &all).unwrap().name, "libx264");
        let lgpl = installed(&["libopenh264", "h264_nvenc"]);
        assert_eq!(cpu_fallback(&nvenc, &lgpl).unwrap().name, "libopenh264");
        assert_eq!(cpu_fallback(&software(&all), &all), None);
    }

    #[test]
    fn each_encoder_gets_its_own_rate_arguments() {
        let joined = |encoder: Encoder, kbps| bitrate_args(&encoder, kbps).join(" ");
        let gpu = |hardware: Hardware| Encoder { name: hardware.h264().into(), hardware: Some(hardware) };
        assert_eq!(
            joined(Encoder::software("libx264"), 2310),
            "-c:v libx264 -b:v 2310k -preset medium -maxrate 2310k -bufsize 4620k"
        );
        assert_eq!(joined(gpu(Hardware::Nvenc), 2310), "-c:v h264_nvenc -b:v 2310k -preset p4 -rc vbr");
        assert_eq!(joined(gpu(Hardware::Qsv), 900), "-c:v h264_qsv -b:v 900k -preset medium");
        assert_eq!(joined(gpu(Hardware::Amf), 900), "-c:v h264_amf -b:v 900k -quality balanced");
        assert_eq!(joined(Encoder::software("libopenh264"), 900), "-c:v libopenh264 -b:v 900k -rc_mode bitrate");
        assert_eq!(joined(Encoder::software("mpeg4"), 900), "-c:v mpeg4 -b:v 900k");

        let quality = |encoder: Encoder| quality_args(&encoder, 1080).join(" ");
        assert_eq!(quality(Encoder::software("libx264")), "-c:v libx264 -crf 20 -preset medium");
        assert_eq!(quality(gpu(Hardware::Nvenc)), "-c:v h264_nvenc -preset p4 -rc vbr -cq 23 -b:v 0");
        assert_eq!(quality(gpu(Hardware::Qsv)), "-c:v h264_qsv -preset medium -global_quality 23");
        assert_eq!(
            quality(gpu(Hardware::Amf)),
            "-c:v h264_amf -quality balanced -rc cqp -qp_i 24 -qp_p 24"
        );
        assert_eq!(quality(Encoder::software("mpeg4")), "-c:v mpeg4 -qscale:v 3");
        assert_eq!(quality(Encoder::software("h264_mf")), "-c:v h264_mf -b:v 8000k");

        // The pixel format is set for software only.
        assert_eq!(pixel_format_args(&Encoder::software("libx264")), ["-pix_fmt", "yuv420p"]);
        assert!(pixel_format_args(&gpu(Hardware::Nvenc)).is_empty());
        assert_eq!(
            hardware_test_args(Hardware::Nvenc).join(" "),
            "-hide_banner -loglevel error -nostdin -f lavfi -i color=c=black:s=320x240:d=1 -c:v h264_nvenc -f null -"
        );
    }
}
