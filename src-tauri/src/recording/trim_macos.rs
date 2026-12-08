use std::{
    path::{Path, PathBuf},
    process::Command,
};

use crate::user_error::UserError;

use super::control::failed;

fn find_ffmpeg() -> Option<PathBuf> {
    for candidate in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "ffmpeg"] {
        let path = PathBuf::from(candidate);
        if candidate.starts_with('/') {
            if path.is_file() {
                return Some(path);
            }
        } else if Command::new(&path).arg("-version").output().is_ok_and(|out| out.status.success()) {
            return Some(path);
        }
    }
    None
}

fn missing_ffmpeg() -> UserError {
    UserError::new(
        "recording.trimUnavailable",
        "Trimming or exporting GIF on macOS requires ffmpeg to be installed.",
    )
}

pub(crate) fn trim_mp4(source: &Path, destination: &Path, start_sec: f64, end_sec: f64) -> Result<(), UserError> {
    let ffmpeg = find_ffmpeg().ok_or_else(missing_ffmpeg)?;
    let duration = (end_sec - start_sec).max(0.05);
    let output = Command::new(ffmpeg)
        .args([
            "-y",
            "-ss",
            &format!("{start_sec:.3}"),
            "-i",
        ])
        .arg(source)
        .args([
            "-t",
            &format!("{duration:.3}"),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
        ])
        .arg(destination)
        .output()
        .map_err(failed)?;
    if !output.status.success() {
        let _ = std::fs::remove_file(destination);
        return Err(failed(String::from_utf8_lossy(&output.stderr).trim().to_string()));
    }
    Ok(())
}

pub(crate) fn export_gif_from_mp4(source: &Path, destination: &Path, start_sec: f64, end_sec: f64) -> Result<(), UserError> {
    let ffmpeg = find_ffmpeg().ok_or_else(missing_ffmpeg)?;
    let duration = (end_sec - start_sec).max(0.05);
    let filter = "fps=15,scale='min(960,iw)':-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse";
    let output = Command::new(ffmpeg)
        .args([
            "-y",
            "-ss",
            &format!("{start_sec:.3}"),
            "-t",
            &format!("{duration:.3}"),
            "-i",
        ])
        .arg(source)
        .args(["-vf", filter, "-loop", "0"])
        .arg(destination)
        .output()
        .map_err(failed)?;
    if !output.status.success() {
        let _ = std::fs::remove_file(destination);
        return Err(failed(String::from_utf8_lossy(&output.stderr).trim().to_string()));
    }
    Ok(())
}
