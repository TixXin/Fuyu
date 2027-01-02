use std::path::{Path, PathBuf};

use super::wasi::INVAL;

pub const ACCES: u32 = 2;
pub const OUTSIDE: u32 = 76;

const DEVICES: [&str; 7] = ["con", "prn", "aux", "nul", "conin$", "conout$", "clock$"];

fn device(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_lowercase();
    let numbered = (stem.starts_with("com") || stem.starts_with("lpt"))
        && stem.chars().count() == 4
        && stem.ends_with(|last: char| last.is_ascii_digit() || "¹²³".contains(last));
    numbered || DEVICES.contains(&stem.as_str())
}

fn walk(path: &str) -> Result<Vec<&str>, u32> {
    let mut parts = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or(OUTSIDE)?;
            }
            _ if part.contains([':', '<', '>', '"', '|', '?', '*'])
                || part.contains(char::is_control) =>
            {
                return Err(INVAL);
            }
            _ if part.ends_with(['.', ' ']) || device(part) => return Err(INVAL),
            _ => parts.push(part),
        }
    }
    Ok(parts)
}

#[cfg(windows)]
fn drive(path: &str) -> Option<Result<PathBuf, u32>> {
    let bytes = path.as_bytes();
    if !bytes.first()?.is_ascii_alphabetic() || bytes.get(1) != Some(&b':') {
        return None;
    }
    if !matches!(bytes.get(2), Some(b'/' | b'\\')) {
        return Some(Err(INVAL));
    }
    Some(walk(&path[3..]).map(|parts| {
        PathBuf::from(format!(
            "{}:\\{}",
            path[..1].to_ascii_uppercase(),
            parts.join("\\")
        ))
    }))
}

fn after_slashes(path: &str) -> Option<&str> {
    let slash = ['/', '\\'];
    path.strip_prefix(slash)?.strip_prefix(slash)
}

#[cfg(windows)]
fn share(rest: &str) -> Result<PathBuf, u32> {
    let mut parts = rest.splitn(3, ['/', '\\']);
    let mut name = || {
        let part = parts.next().unwrap_or_default();
        match walk(part)?.as_slice() {
            [name] => Ok((*name).to_owned()),
            _ => Err(INVAL),
        }
    };
    let (server, folder) = (name()?, name()?);
    let mut place = PathBuf::from(format!(r"\\{server}\{folder}\"));
    place.extend(walk(parts.next().unwrap_or_default())?);
    Ok(place)
}

pub fn inside(base: &Path, path: &str) -> Result<PathBuf, u32> {
    let mut place = base.to_path_buf();
    place.extend(walk(path)?);
    Ok(place)
}

pub fn below(base: &Path, path: &str, own: bool) -> Result<PathBuf, u32> {
    if own || cfg!(windows) {
        inside(base, path)
    } else {
        as_named(base, path)
    }
}

fn as_named(base: &Path, path: &str) -> Result<PathBuf, u32> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or(OUTSIDE)?;
            }
            _ if part.contains('\0') => return Err(INVAL),
            _ => parts.push(part),
        }
    }
    let mut place = base.to_path_buf();
    place.extend(parts);
    Ok(place)
}

#[cfg(windows)]
pub fn resolve(data: &Path, path: &str) -> Result<PathBuf, u32> {
    if let Some(rest) = path.strip_prefix(r"\\?\") {
        return match rest.get(..4) {
            Some(head) if head.eq_ignore_ascii_case(r"UNC\") => share(&rest[4..]),
            _ => drive(rest).unwrap_or(Err(INVAL)),
        };
    }
    if let Some(rest) = after_slashes(path) {
        return share(rest);
    }
    drive(path).unwrap_or_else(|| inside(data, path))
}

#[cfg(not(windows))]
fn strip_own<'a>(base: &Path, path: &'a str) -> Option<&'a str> {
    let own = base.to_str()?.trim_matches('/');
    if own.is_empty() {
        return None;
    }
    let trimmed = path.trim_start_matches('/');
    if trimmed == own {
        return Some("");
    }
    trimmed.strip_prefix(own)?.strip_prefix('/')
}

#[cfg(not(windows))]
pub fn resolve_own(data: &Path, given: &Path, path: &str) -> Result<PathBuf, u32> {
    if after_slashes(path).is_some() {
        return Err(INVAL);
    }
    if let Some(rest) = path.strip_prefix("disk:/") {
        return as_named(Path::new("/"), rest);
    }
    if let Some(rest) = strip_own(data, path).or_else(|| strip_own(given, path)) {
        return inside(data, rest);
    }
    inside(data, path)
}

#[cfg(all(not(windows), test))]
pub fn resolve(data: &Path, path: &str) -> Result<PathBuf, u32> {
    resolve_own(data, data, path)
}

#[cfg(test)]
mod tests;
