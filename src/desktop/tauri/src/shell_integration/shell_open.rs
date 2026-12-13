use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use serde::Serialize;

use super::plan::is_dangerous;

pub(crate) const FLAG: &str = "--shell-open";
const CONTEXT_FLAG: &str = "--context-menu";
pub(crate) const MAX_FILES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShellOpenBatch {
    pub files: Vec<String>,
    pub directories: Vec<String>,
    pub source: &'static str,
    pub rejected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClassifiedPaths {
    pub files: Vec<String>,
    pub directories: Vec<String>,
    pub rejected: usize,
}

static PENDING: Mutex<Vec<ShellOpenBatch>> = Mutex::new(Vec::new());

pub(crate) fn store(batch: ShellOpenBatch) {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).push(batch);
}

pub(crate) fn take() -> Vec<ShellOpenBatch> {
    merge(std::mem::take(&mut *PENDING.lock().unwrap_or_else(PoisonError::into_inner)))
}

fn cap_batch(files: &mut Vec<String>, directories: &mut Vec<String>, rejected: &mut usize) {
    if files.len() > MAX_FILES {
        *rejected += files.len() - MAX_FILES;
        files.truncate(MAX_FILES);
        directories.retain(|dir| files.contains(dir));
    }
}

pub(crate) fn merge(batches: Vec<ShellOpenBatch>) -> Vec<ShellOpenBatch> {
    let mut merged: Vec<ShellOpenBatch> = Vec::new();
    for batch in batches {
        match merged.iter_mut().find(|item| item.source == batch.source) {
            Some(target) => {
                for file in batch.files {
                    if !target.files.contains(&file) {
                        target.files.push(file);
                    }
                }
                for dir in batch.directories {
                    if !target.directories.contains(&dir) {
                        target.directories.push(dir);
                    }
                }
                target.rejected += batch.rejected;
            }
            None => merged.push(batch),
        }
    }
    for item in &mut merged {
        cap_batch(&mut item.files, &mut item.directories, &mut item.rejected);
    }
    merged
}

fn pieces(raw: &str) -> Vec<&str> {
    if !raw.contains('"') {
        return vec![raw];
    }
    raw.split('"').map(str::trim).filter(|piece| !piece.is_empty()).collect()
}

fn accept(raw: &str, cwd: Option<&Path>) -> Option<(PathBuf, bool)> {
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return None;
    }
    let candidate = Path::new(raw);
    let resolved = if candidate.is_absolute() { candidate.to_path_buf() } else { cwd?.join(candidate) };
    if resolved.components().any(|part| matches!(part, std::path::Component::ParentDir)) {
        return None;
    }
    if resolved.extension().and_then(OsStr::to_str).is_some_and(is_dangerous) {
        return None;
    }
    let meta = std::fs::metadata(&resolved).ok()?;
    if meta.is_file() {
        Some((resolved, false))
    } else if meta.is_dir() {
        Some((resolved, true))
    } else {
        None
    }
}

fn push_accepted(files: &mut Vec<String>, directories: &mut Vec<String>, path: PathBuf, is_dir: bool) {
    let text = path.to_string_lossy().into_owned();
    if !files.contains(&text) {
        files.push(text.clone());
    }
    if is_dir && !directories.contains(&text) {
        directories.push(text);
    }
}

pub(crate) fn classify_dropped(paths: &[String]) -> ClassifiedPaths {
    let mut files: Vec<String> = Vec::new();
    let mut directories: Vec<String> = Vec::new();
    let mut rejected = 0;
    for raw in paths {
        match accept(raw, None) {
            Some((path, is_dir)) => push_accepted(&mut files, &mut directories, path, is_dir),
            None => rejected += 1,
        }
    }
    cap_batch(&mut files, &mut directories, &mut rejected);
    ClassifiedPaths { files, directories, rejected }
}

pub(crate) fn parse<I, S>(args: I, cwd: Option<&Path>) -> Option<ShellOpenBatch>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut args = args.into_iter();
    args.find(|arg| arg.as_ref() == FLAG)?;
    let mut source = "open-with";
    let mut files: Vec<String> = Vec::new();
    let mut directories: Vec<String> = Vec::new();
    let mut rejected = 0;
    for arg in args {
        let arg = arg.as_ref();
        if arg == CONTEXT_FLAG {
            source = "context-menu";
            continue;
        }
        let Some(text) = arg.to_str() else {
            rejected += 1;
            continue;
        };
        if text.starts_with("--") {
            continue;
        }
        for piece in pieces(text) {
            match accept(piece, cwd) {
                Some((path, is_dir)) => push_accepted(&mut files, &mut directories, path, is_dir),
                None => rejected += 1,
            }
        }
    }
    cap_batch(&mut files, &mut directories, &mut rejected);
    Some(ShellOpenBatch { files, directories, source, rejected })
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn split_opened_urls(urls: &[tauri::Url]) -> (Option<ShellOpenBatch>, Vec<tauri::Url>) {
    let mut files: Vec<String> = Vec::new();
    let mut directories: Vec<String> = Vec::new();
    let mut rejected = 0;
    let mut rest = Vec::new();
    for url in urls {
        if url.scheme() != "file" {
            rest.push(url.clone());
            continue;
        }
        match url.to_file_path().ok().and_then(|path| accept(&path.to_string_lossy(), None)) {
            Some((path, is_dir)) => push_accepted(&mut files, &mut directories, path, is_dir),
            None => rejected += 1,
        }
    }
    if files.is_empty() && rejected == 0 {
        return (None, rest);
    }
    cap_batch(&mut files, &mut directories, &mut rejected);
    (Some(ShellOpenBatch { files, directories, source: "open-with", rejected }), rest)
}
