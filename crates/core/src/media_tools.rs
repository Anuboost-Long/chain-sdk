//! The ffmpeg and ffprobe that ship inside the app. Chain only locates them
//! (beside the app's executable, named `chain-ffmpeg` / `chain-ffprobe`),
//! reports what they are, and hands the path to `process_runner`. They are
//! never looked up on `PATH`. See agent-docs/capabilities/media-tools/.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Ffmpeg,
    Ffprobe,
}

impl Tool {
    pub fn parse(name: &str) -> Option<Tool> {
        match name {
            "ffmpeg" => Some(Tool::Ffmpeg),
            "ffprobe" => Some(Tool::Ffprobe),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Ffmpeg => "ffmpeg",
            Tool::Ffprobe => "ffprobe",
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Status {
    Available { version: String, license: String, encoders: Vec<String>, hardware_encoders: Vec<String> },
    Unavailable { reason: &'static str, why: String },
}

impl Status {
    /// The contract's shape, where `available` is a boolean.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Status::Available { version, license, encoders, hardware_encoders } => serde_json::json!({
                "available": true, "version": version, "license": license,
                "encoders": encoders, "hardwareEncoders": hardware_encoders,
            }),
            Status::Unavailable { reason, why } => serde_json::json!({ "available": false, "reason": reason, "why": why }),
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub license: String,
    pub license_text: String,
    pub source_url: String,
    pub configuration: String,
}

#[derive(Debug)]
pub enum MediaToolsError {
    Unsupported(String),
    Other(String),
}

/// `declared` is the list compiled into the app (`chain.mediaTools`).
pub fn locate(tool: Tool, declared: &[String]) -> Result<PathBuf, Status> {
    if !declared.iter().any(|name| name == tool.name()) {
        return Err(Status::Unavailable {
            reason: "NOT_DECLARED",
            why: format!("This app doesn't list {} under chain.mediaTools", tool.name()),
        });
    }
    let exe = std::env::current_exe().map_err(|e| unavailable_not_bundled(tool, &e.to_string()))?;
    let dir = exe.parent().ok_or_else(|| unavailable_not_bundled(tool, "no folder"))?;
    let file = if cfg!(windows) { format!("chain-{}.exe", tool.name()) } else { format!("chain-{}", tool.name()) };
    let path = dir.join(file);
    if path.is_file() {
        Ok(path)
    } else {
        Err(unavailable_not_bundled(tool, "missing"))
    }
}

fn unavailable_not_bundled(tool: Tool, _detail: &str) -> Status {
    Status::Unavailable {
        reason: "NOT_BUNDLED",
        why: format!("This version of the app doesn't include {} for this computer", tool.name()),
    }
}

fn output_of(path: &Path, args: &[&str]) -> Result<String, MediaToolsError> {
    let out = Command::new(path)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| MediaToolsError::Other(format!("couldn't start {}: {e}", path.display())))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// "ffmpeg version 9.1 Copyright ..." → "9.1".
pub fn parse_version(banner: &str) -> Option<String> {
    let first = banner.lines().next()?;
    first.split_whitespace().nth(2).map(str::to_string)
}

pub fn parse_configuration(banner: &str) -> String {
    banner.lines().find_map(|l| l.strip_prefix("configuration:")).map(|c| c.trim().to_string()).unwrap_or_default()
}

/// The licence the build's configure line makes it: LGPL unless it enables GPL, version 3 or non-free code.
pub fn license_of(configuration: &str) -> String {
    let flags = ["--enable-gpl", "--enable-nonfree", "--enable-version3"];
    if flags.iter().any(|f| configuration.split_whitespace().any(|w| w == *f)) {
        "GPL or non-free".to_string()
    } else {
        "LGPL-2.1-or-later".to_string()
    }
}

/// Lines of `ffmpeg -encoders`: " V....D h264_videotoolbox  VideoToolbox H.264 Encoder".
pub fn parse_encoders(listing: &str) -> Vec<String> {
    let mut after_header = false;
    let mut names = Vec::new();
    for line in listing.lines() {
        if line.trim_start().starts_with("------") {
            after_header = true;
            continue;
        }
        if !after_header {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(flags), Some(name)) = (parts.next(), parts.next()) {
            if flags.len() == 6 && matches!(flags.chars().next(), Some('V' | 'A' | 'S')) {
                names.push(name.to_string());
            }
        }
    }
    names
}

pub fn hardware_encoders(encoders: &[String]) -> Vec<String> {
    const MARKERS: [&str; 6] = ["videotoolbox", "nvenc", "qsv", "amf", "vaapi", "_mf"];
    encoders.iter().filter(|e| MARKERS.iter().any(|m| e.contains(m))).cloned().collect()
}

pub fn inspect(tool: Tool, path: &Path) -> Result<Status, MediaToolsError> {
    let banner = output_of(path, &["-version"])?;
    let version = parse_version(&banner)
        .ok_or_else(|| MediaToolsError::Other(format!("{} didn't report a version", tool.name())))?;
    let license = license_of(&parse_configuration(&banner));
    let encoders = if tool == Tool::Ffmpeg { parse_encoders(&output_of(path, &["-hide_banner", "-encoders"])?) } else { Vec::new() };
    let hardware_encoders = hardware_encoders(&encoders);
    Ok(Status::Available { version, license, encoders, hardware_encoders })
}

pub fn notice(declared: &[String]) -> Result<Notice, MediaToolsError> {
    let path = locate(Tool::Ffmpeg, declared)
        .map_err(|_| MediaToolsError::Unsupported("this app doesn't include ffmpeg".to_string()))?;
    let banner = output_of(&path, &["-version"])?;
    let version = parse_version(&banner).unwrap_or_default();
    let configuration = parse_configuration(&banner);
    Ok(Notice {
        license: license_of(&configuration),
        license_text: output_of(&path, &["-L"])?,
        source_url: format!("https://ffmpeg.org/releases/ffmpeg-{version}.tar.xz"),
        configuration,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANNER: &str = "ffmpeg version 9.1 Copyright (c) 2000-2026 the FFmpeg developers\nbuilt with Apple clang\nconfiguration: --prefix=/x --enable-videotoolbox --disable-autodetect\nlibavutil 60. 1.100\n";
    const ENCODERS: &str = "Encoders:\n V..... = Video\n A..... = Audio\n ------\n V....D h264_videotoolbox    VideoToolbox H.264 Encoder (codec h264)\n V....D prores_ks            Apple ProRes\n A....D aac                  AAC\n";

    #[test]
    fn reads_the_version_and_configure_line() {
        assert_eq!(parse_version(BANNER).as_deref(), Some("9.1"));
        assert!(parse_configuration(BANNER).starts_with("--prefix=/x"));
    }

    #[test]
    fn licence_follows_the_configure_flags() {
        assert_eq!(license_of("--enable-videotoolbox"), "LGPL-2.1-or-later");
        assert_eq!(license_of("--enable-gpl --enable-libx264"), "GPL or non-free");
    }

    #[test]
    fn lists_encoders_and_marks_hardware_ones() {
        let encoders = parse_encoders(ENCODERS);
        assert_eq!(encoders, vec!["h264_videotoolbox", "prores_ks", "aac"]);
        assert_eq!(hardware_encoders(&encoders), vec!["h264_videotoolbox"]);
    }

    #[test]
    fn a_tool_that_is_not_declared_is_unavailable_without_looking_for_it() {
        assert!(matches!(locate(Tool::Ffmpeg, &[]), Err(Status::Unavailable { reason: "NOT_DECLARED", .. })));
    }

    #[test]
    fn status_json_shape() {
        let s = Status::Unavailable { reason: "NOT_BUNDLED", why: "x".into() };
        assert_eq!(s.to_json().to_string(), r#"{"available":false,"reason":"NOT_BUNDLED","why":"x"}"#);
    }
}
