use fuyu_contracts_clipboard::shelf::{Entry, State};
use fuyu_system_image::image::Format;
use serde::{Deserialize, Serialize};

pub const MAX_IMAGE: u64 = 50 * 1024 * 1024;
pub const MAX_PATH: usize = 3072;

const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Thumb {
    #[default]
    Unasked,
    Made,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub path: String,
    pub label: String,
    pub folder: bool,
    pub size: u64,
    pub added_ms: i64,
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
    #[serde(skip)]
    pub state: State,
    #[serde(skip)]
    pub remote: bool,
    #[serde(skip)]
    pub thumb: Thumb,
}

impl Item {
    pub fn title(&self) -> &str {
        if self.label.is_empty() { name(&self.path) } else { &self.label }
    }

    pub fn entry(&self) -> Entry {
        Entry::new()
            .with_id(self.id.clone())
            .with_path(self.path.clone())
            .with_name(name(&self.path).to_owned())
            .with_folder(self.folder)
            .with_size(self.size)
            .with_added_ms(self.added_ms)
            .with_pinned(self.pinned)
            .with_state(self.state)
    }

    pub fn is_picture(&self) -> bool {
        !self.folder && extension(&self.path).is_some_and(|ending| PICTURES.contains(&ending.as_str()))
    }

    pub fn wants_thumb(&self) -> bool {
        let fits = (1..=MAX_IMAGE).contains(&self.size);
        self.thumb == Thumb::Unasked && self.state == State::Present && fits && self.is_picture() && !self.remote && !is_share(&self.path)
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = key(query.trim());
        query.is_empty() || key(&self.path).contains(&query) || key(&self.label).contains(&query)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Png,
    Jpg,
    Webp,
}

impl Target {
    pub const ALL: [Self; 3] = [Self::Png, Self::Jpg, Self::Webp];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpg => "JPG",
            Self::Webp => "WebP",
        }
    }

    pub fn format(self) -> Format {
        match self {
            Self::Png => Format::Png,
            Self::Jpg => Format::Jpeg,
            Self::Webp => Format::Webp,
        }
    }

    pub fn takes(self, item: &Item) -> bool {
        let own = match extension(&item.path).as_deref() {
            Some("jpg" | "jpeg") => Some(Self::Jpg),
            Some("png") => Some(Self::Png),
            Some("webp") => Some(Self::Webp),
            _ => None,
        };
        item.is_picture() && own != Some(self)
    }
}

fn is_windows(path: &str) -> bool {
    path.starts_with("\\\\") || path.starts_with("//") || path.as_bytes().get(1) == Some(&b':')
}

pub fn tidy(path: &str) -> Option<String> {
    if path.len() > MAX_PATH || path.bytes().any(|byte| matches!(byte, b'\0' | b'\n' | b'\r')) {
        return None;
    }
    let path = if is_windows(path) { path.replace('\\', "/") } else { path.to_owned() };
    let drive = path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && path.get(1..3) == Some(":/");
    if !drive && !path.starts_with('/') {
        return None;
    }
    let short = path.trim_end_matches('/');
    let root = short.is_empty() || (drive && short.len() == 2);
    Some(if root { path } else { short.to_owned() })
}

pub fn native(path: &str) -> String {
    if is_windows(path) { path.replace('/', "\\") } else { path.to_owned() }
}

pub fn key(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

pub fn is_share(path: &str) -> bool {
    path.starts_with("//")
}

pub fn name(path: &str) -> &str {
    path.rsplit('/').find(|part| !part.is_empty()).unwrap_or(path)
}

pub fn parent(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) => "/",
        Some(at) if at == 2 && path.as_bytes()[1] == b':' => &path[..3],
        Some(at) => &path[..at],
        None => path,
    }
}

pub fn within(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

pub fn extension(path: &str) -> Option<String> {
    let (stem, ending) = name(path).rsplit_once('.')?;
    (!stem.is_empty() && !ending.is_empty()).then(|| ending.to_lowercase())
}

pub fn stem(item: &Item) -> &str {
    let name = name(&item.path);
    match name.rsplit_once('.') {
        Some((stem, _)) if !item.folder && !stem.is_empty() => stem,
        _ => name,
    }
}

pub fn numbered(stem: &str, ending: &str, number: usize) -> String {
    if number == 0 { format!("{stem}.{ending}") } else { format!("{stem} ({number}).{ending}") }
}

pub fn size_text(bytes: u64) -> String {
    let (mut unit, mut one) = (0, 1_u64);
    while bytes / one >= 1024 && unit + 1 < UNITS.len() {
        one *= 1024;
        unit += 1;
    }
    let tenths = (u128::from(bytes) * 10 + u128::from(one) / 2) / u128::from(one);
    if unit == 0 || tenths >= 100 {
        return format!("{} {}", (u128::from(bytes) + u128::from(one) / 2) / u128::from(one), UNITS[unit]);
    }
    format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
}
