use std::cmp::Ordering;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fuyu_plugin::{Cx, Env};
use serde::{Deserialize, Serialize};

pub const SNOOZE_CHOICES: [u32; 4] = [3, 5, 10, 15];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    #[default]
    Name,
    Mtime,
    Size,
}

impl SortBy {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "mtime" => Self::Mtime,
            "size" => Self::Size,
            _ => Self::Name,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Mtime => "mtime",
            Self::Size => "size",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub prompt_on_insert: bool,
    pub snooze_minutes: u32,
    pub sort_by: SortBy,
    pub show_hidden: bool,
    pub confirm_delete: bool,
    pub show_on_bar: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            prompt_on_insert: true,
            snooze_minutes: 5,
            sort_by: SortBy::Name,
            show_hidden: false,
            confirm_delete: true,
            show_on_bar: false,
        }
    }
}

impl Config {
    pub fn from_cx<A>(cx: &Cx<A>) -> Self {
        let snooze = cx.setting::<u32>("snoozeMinutes");
        let sort = cx.setting::<String>("sortBy");
        Self {
            prompt_on_insert: cx.setting::<bool>("promptOnInsert"),
            snooze_minutes: normalize_snooze(snooze),
            sort_by: SortBy::parse(&sort),
            show_hidden: cx.setting::<bool>("showHidden"),
            confirm_delete: cx.setting::<bool>("confirmDelete"),
            show_on_bar: cx.setting::<bool>("showOnBar"),
        }
    }

    pub fn from_env(env: &Env) -> Self {
        let snooze = env.setting::<u32>("snoozeMinutes");
        let sort = env.setting::<String>("sortBy");
        Self {
            prompt_on_insert: env.setting::<bool>("promptOnInsert"),
            snooze_minutes: normalize_snooze(snooze),
            sort_by: SortBy::parse(&sort),
            show_hidden: env.setting::<bool>("showHidden"),
            confirm_delete: env.setting::<bool>("confirmDelete"),
            show_on_bar: env.setting::<bool>("showOnBar"),
        }
    }
}

pub fn normalize_snooze(minutes: u32) -> u32 {
    if SNOOZE_CHOICES.contains(&minutes) { minutes } else { 5 }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ExternalDrive {
    pub id: String,
    pub root: String,
    pub name: String,
    pub letter: Option<String>,
    pub file_system: Option<String>,
    pub total_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
    pub removable: bool,
    pub serial: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Folder,
    Image,
    Video,
    Audio,
    Archive,
    Doc,
    #[default]
    File,
}

impl FileKind {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Image => "image",
            Self::Video => "film",
            Self::Audio => "music",
            Self::Archive => "archive",
            Self::Doc => "file-text",
            Self::File => "file",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StorageEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
    pub modified_ms: i64,
    pub kind: FileKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breadcrumb {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub drive_id: String,
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPrompt {
    pub drive_id: String,
    pub name: String,
    pub root: String,
    pub prompted_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingDelete {
    pub drive_id: String,
    pub path: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PromptAnswer {
    Yes,
    No,
    Snooze,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyKind {
    Move,
    Delete,
    Other,
}

pub struct BusyState {
    pub kind: BusyKind,
    pub name: String,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpError {
    InvalidName,
    AlreadyExists,
    IntoSelf,
    NotFound,
    OutsideDrive,
    CannotModifyRoot,
    DriveChanged,
    CrossDriveUnsupported,
    DirectoryTooLarge,
    UnreadableSubtree,
    Cancelled,
    ProgramRefused,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Ejected(String),
    EjectBusy(String),
    EjectFailed(String),
    CannotRead(String),
    ListTruncated,
    Cut(String),
    Moved(String),
    Renamed(String),
    Deleted(String),
    SentToShelf(String),
    ShelfUnavailable,
    ProgramRefused,
    Stopped,
    Busy,
    Error(OpError),
}

const IGNORED_SYSTEM_NAMES: [&str; 8] = [
    "system volume information",
    "$recycle.bin",
    "found.000",
    ".trashes",
    ".spotlight-v100",
    ".fseventsd",
    ".temporaryitems",
    ".ds_store",
];

const IMAGE_EXTS: [&str; 9] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "heic", "avif"];
const VIDEO_EXTS: [&str; 7] = ["mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv"];
const AUDIO_EXTS: [&str; 7] = ["mp3", "wav", "flac", "aac", "m4a", "ogg", "opus"];
const ARCHIVE_EXTS: [&str; 9] = ["zip", "rar", "7z", "tar", "gz", "xz", "bz2", "dmg", "iso"];
const DOC_EXTS: [&str; 11] = ["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "json"];

pub fn classify_kind(name: &str, is_dir: bool) -> FileKind {
    if is_dir {
        return FileKind::Folder;
    }
    let Some(dot) = name.rfind('.') else {
        return FileKind::File;
    };
    if dot == 0 || dot + 1 >= name.len() {
        return FileKind::File;
    }
    let ext = name[dot + 1..].to_ascii_lowercase();
    if IMAGE_EXTS.contains(&ext.as_str()) {
        FileKind::Image
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        FileKind::Video
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        FileKind::Audio
    } else if ARCHIVE_EXTS.contains(&ext.as_str()) {
        FileKind::Archive
    } else if DOC_EXTS.contains(&ext.as_str()) {
        FileKind::Doc
    } else {
        FileKind::File
    }
}

pub fn is_hidden_entry(name: &str) -> bool {
    if name.starts_with('.') || name.starts_with('$') {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    IGNORED_SYSTEM_NAMES.contains(&lower.as_str())
}

pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let mut a = left.chars().peekable();
    let mut b = right.chars().peekable();
    while let (Some(&ca), Some(&cb)) = (a.peek(), b.peek()) {
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let na = take_digits(&mut a);
            let nb = take_digits(&mut b);
            let ord = cmp_numeric(&na, &nb);
            if ord != Ordering::Equal {
                return ord;
            }
            continue;
        }
        let la = ca.to_lowercase().next().unwrap_or(ca);
        let lb = cb.to_lowercase().next().unwrap_or(cb);
        a.next();
        b.next();
        let ord = la.cmp(&lb);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    match (a.next(), b.next()) {
        (None, None) => left.cmp(right),
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(_), Some(_)) => Ordering::Equal,
    }
}

fn take_digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut out = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            out.push(ch);
            chars.next();
        } else {
            break;
        }
    }
    out
}

fn cmp_numeric(left: &str, right: &str) -> Ordering {
    let a = left.trim_start_matches('0');
    let b = right.trim_start_matches('0');
    a.len().cmp(&b.len()).then_with(|| a.cmp(b)).then_with(|| left.len().cmp(&right.len()))
}

pub fn sort_entries(entries: &mut [StorageEntry], sort_by: SortBy) {
    entries.sort_by(|left, right| {
        if left.is_dir != right.is_dir {
            return if left.is_dir { Ordering::Less } else { Ordering::Greater };
        }
        match sort_by {
            SortBy::Mtime => right.modified_ms.cmp(&left.modified_ms).then_with(|| natural_cmp(&left.name, &right.name)),
            SortBy::Size => right.size.cmp(&left.size).then_with(|| natural_cmp(&left.name, &right.name)),
            SortBy::Name => natural_cmp(&left.name, &right.name),
        }
    });
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 10.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
