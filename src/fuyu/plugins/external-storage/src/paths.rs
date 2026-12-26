use crate::model::{Breadcrumb, ExternalDrive, OpError};

const FORBIDDEN_CHARS: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

pub fn is_windows(system: &str) -> bool {
    system.eq_ignore_ascii_case("windows") || system.eq_ignore_ascii_case("win32")
}

pub fn normalize_path(raw: &str, windows: bool) -> String {
    let replaced = if windows { raw.replace('\\', "/") } else { raw.to_owned() };
    let (prefix, rest) = split_root(&replaced, windows);
    let mut parts: Vec<&str> = Vec::new();
    for segment in rest.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    if prefix.is_empty() {
        return parts.join("/");
    }
    if parts.is_empty() {
        prefix
    } else if prefix.ends_with('/') {
        format!("{prefix}{}", parts.join("/"))
    } else {
        format!("{prefix}/{}", parts.join("/"))
    }
}

fn split_root(path: &str, windows: bool) -> (String, &str) {
    let bytes = path.as_bytes();
    if windows && bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = (bytes[0] as char).to_ascii_uppercase();
        let tail = path[2..].trim_start_matches('/');
        return (format!("{drive}:/"), tail);
    }
    if let Some(tail) = path.strip_prefix('/') {
        return ("/".to_owned(), tail);
    }
    (String::new(), path)
}

pub fn compare_key(path: &str, windows: bool) -> String {
    let normalized = normalize_path(path, windows);
    if windows { normalized.to_lowercase() } else { normalized }
}

pub fn is_same_path(left: &str, right: &str, windows: bool) -> bool {
    compare_key(left, windows) == compare_key(right, windows)
}

pub fn is_inside_root(target: &str, root: &str, windows: bool) -> bool {
    let target_key = compare_key(target, windows);
    let root_key = compare_key(root, windows);
    if target_key.is_empty() || root_key.is_empty() {
        return false;
    }
    if target_key == root_key {
        return true;
    }
    if root_key.ends_with('/') {
        target_key.starts_with(&root_key)
    } else {
        target_key.starts_with(&format!("{root_key}/"))
    }
}

pub fn find_owning_drive<'a>(target: &str, drives: &'a [ExternalDrive], windows: bool) -> Option<&'a ExternalDrive> {
    drives.iter().find(|drive| is_inside_root(target, &drive.root, windows))
}

pub fn parent_dir(path: &str, windows: bool) -> Option<String> {
    let normalized = normalize_path(path, windows);
    if normalized.is_empty() || normalized == "/" {
        return None;
    }
    if windows && normalized.len() == 3 && normalized.ends_with(":/") {
        return None;
    }
    let trimmed = normalized.trim_end_matches('/');
    let idx = trimmed.rfind('/')?;
    if idx == 0 {
        return Some("/".to_owned());
    }
    let head = &trimmed[..idx];
    if windows && head.len() == 2 && head.ends_with(':') {
        return Some(format!("{head}/"));
    }
    Some(head.to_owned())
}

pub fn base_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(idx) => &trimmed[idx + 1..],
        None => trimmed,
    }
}

pub fn join_path(dir: &str, name: &str, windows: bool) -> String {
    let base = normalize_path(dir, windows);
    let clean = name.trim_matches(['/', '\\']);
    if base.is_empty() {
        return clean.to_owned();
    }
    if clean.is_empty() {
        return base;
    }
    if base.ends_with('/') {
        format!("{base}{clean}")
    } else {
        format!("{base}/{clean}")
    }
}

pub fn ancestors_between(dir: &str, root: &str, windows: bool) -> Vec<String> {
    let normalized_dir = normalize_path(dir, windows);
    let normalized_root = normalize_path(root, windows);
    if !is_inside_root(&normalized_dir, &normalized_root, windows) || is_same_path(&normalized_dir, &normalized_root, windows) {
        return Vec::new();
    }
    let rel = relative_segments(&normalized_dir, &normalized_root, windows);
    let mut cursor = normalized_root;
    let mut out = Vec::with_capacity(rel.len());
    for part in rel {
        cursor = join_path(&cursor, &part, windows);
        out.push(cursor.clone());
    }
    out
}

pub fn build_breadcrumbs(drive: &ExternalDrive, current_path: &str, windows: bool) -> Vec<Breadcrumb> {
    let root = normalize_path(&drive.root, windows);
    let mut crumbs = vec![Breadcrumb { name: drive.name.clone(), path: root.clone() }];
    let current = normalize_path(current_path, windows);
    if !is_inside_root(&current, &root, windows) || is_same_path(&current, &root, windows) {
        return crumbs;
    }
    let mut cursor = root.clone();
    for part in relative_segments(&current, &root, windows) {
        cursor = join_path(&cursor, &part, windows);
        crumbs.push(Breadcrumb { name: part, path: cursor.clone() });
    }
    crumbs
}

fn relative_segments(current: &str, root: &str, windows: bool) -> Vec<String> {
    let root_key = compare_key(root, windows);
    let prefix_len = if root_key.ends_with('/') { root.len() } else { root.len() + 1 };
    if current.len() <= prefix_len {
        return Vec::new();
    }
    current[prefix_len..].split('/').filter(|part| !part.is_empty()).map(str::to_owned).collect()
}

pub fn validate_new_name(name: &str) -> Result<String, OpError> {
    let clean = name.trim();
    if clean.is_empty() || clean == "." || clean == ".." {
        return Err(OpError::InvalidName);
    }
    if clean.chars().any(|ch| FORBIDDEN_CHARS.contains(&ch) || ch.is_control()) {
        return Err(OpError::InvalidName);
    }
    Ok(clean.to_owned())
}

pub fn split_stem_ext(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    }
}

pub fn is_case_only_rename(from: &str, to: &str, windows: bool) -> bool {
    let from_norm = normalize_path(from, windows);
    let to_norm = normalize_path(to, windows);
    if from_norm == to_norm {
        return false;
    }
    let same_parent = match (parent_dir(&from_norm, windows), parent_dir(&to_norm, windows)) {
        (Some(a), Some(b)) => is_same_path(&a, &b, windows),
        _ => false,
    };
    same_parent && base_name(&from_norm).to_lowercase() == base_name(&to_norm).to_lowercase()
}

pub fn pick_unique_name(existing: &[String], file_name: &str, is_dir: bool) -> Result<String, OpError> {
    let taken = |candidate: &str| {
        let key = candidate.to_lowercase();
        existing.iter().any(|name| name.to_lowercase() == key)
    };
    if !taken(file_name) {
        return Ok(file_name.to_owned());
    }
    let (stem, ext) = split_stem_ext(file_name, is_dir);
    for index in 1..=999 {
        let candidate = format!("{stem} ({index}){ext}");
        if !taken(&candidate) {
            return Ok(candidate);
        }
    }
    Err(OpError::AlreadyExists)
}
