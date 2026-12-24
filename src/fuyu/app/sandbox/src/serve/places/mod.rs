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

fn is_share(path: &str) -> bool {
    let mut start = path.chars();
    let slash = |letter: Option<char>| matches!(letter, Some('/' | '\\'));
    slash(start.next()) && slash(start.next())
}

pub fn inside(base: &Path, path: &str) -> Result<PathBuf, u32> {
    let mut place = base.to_path_buf();
    place.extend(walk(path)?);
    Ok(place)
}

#[cfg(windows)]
pub fn resolve(data: &Path, path: &str) -> Result<PathBuf, u32> {
    if let Some(rest) = path.strip_prefix(r"\\?\") {
        return match rest.get(..4) {
            Some(head) if head.eq_ignore_ascii_case(r"UNC\") => Err(ACCES),
            _ => drive(rest).unwrap_or(Err(INVAL)),
        };
    }
    if is_share(path) {
        return Err(ACCES);
    }
    drive(path).unwrap_or_else(|| inside(data, path))
}

#[cfg(not(windows))]
pub fn resolve(data: &Path, path: &str) -> Result<PathBuf, u32> {
    if is_share(path) {
        return Err(ACCES);
    }
    let Some(rest) = path.strip_prefix("disk:/") else {
        return inside(data, path);
    };
    let mut place = PathBuf::from("/");
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." if !place.pop() => return Err(OUTSIDE),
            ".." => {}
            _ if part.contains('\0') => return Err(INVAL),
            _ => place.push(part),
        }
    }
    Ok(place)
}

#[cfg(test)]
mod tests;
