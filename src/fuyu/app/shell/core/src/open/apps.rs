use serde::{Deserialize, Serialize};

pub const APPS_MAX: usize = 50;
const TEXT_MAX: usize = 128;
const NOT_A_PROGRAM: [&str; 3] = [".lnk", ".url", ".app"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppAction {
    Tuck,
    Quiet,
    #[default]
    Both,
}

impl AppAction {
    pub fn tucks(self) -> bool {
        self != Self::Quiet
    }

    pub fn quiets(self) -> bool {
        self != Self::Tuck
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppRule {
    pub process: String,
    pub name: String,
    pub action: AppAction,
    pub only_when_filled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppName {
    pub process: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotAdd {
    Unusable,
    Listed,
    Full,
}

pub trait Listed: Clone {
    fn new(process: &str, name: &str) -> Self;
    fn process(&self) -> &str;
    fn named(self, process: String, name: String) -> Self;
    fn name(&self) -> &str;
}

impl Listed for AppRule {
    fn new(process: &str, name: &str) -> Self {
        Self {
            process: process.to_owned(),
            name: name.to_owned(),
            ..Self::default()
        }
    }

    fn process(&self) -> &str {
        &self.process
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn named(self, process: String, name: String) -> Self {
        Self {
            process,
            name,
            ..self
        }
    }
}

impl Listed for AppName {
    fn new(process: &str, name: &str) -> Self {
        Self {
            process: process.to_owned(),
            name: name.to_owned(),
        }
    }

    fn process(&self) -> &str {
        &self.process
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn named(self, process: String, name: String) -> Self {
        Self { process, name }
    }
}

fn short(text: &str) -> String {
    text.trim().chars().take(TEXT_MAX).collect()
}

fn key(process: &str) -> String {
    let lower = process.trim().to_lowercase();
    lower
        .strip_suffix(".exe")
        .map(str::to_owned)
        .unwrap_or(lower)
}

fn before_arguments(written: &str) -> &str {
    let lower = written.to_ascii_lowercase();
    lower
        .match_indices(".exe")
        .map(|(at, found)| at + found.len())
        .find(|end| written[*end..].starts_with(char::is_whitespace))
        .map_or(written, |end| &written[..end])
}

pub fn process_name(written: &str) -> String {
    let written = written.trim();
    let path = match written.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default(),
        None => before_arguments(written),
    };
    let last = path.rsplit(['\\', '/']).next().unwrap_or_default();
    last.trim().to_owned()
}

pub fn cleaned<T: Listed>(apps: Vec<T>) -> Vec<T> {
    let mut kept: Vec<T> = Vec::new();
    for app in apps {
        let process = short(&process_name(app.process()));
        if key(&process).is_empty() || find(&kept, &process).is_some() {
            continue;
        }
        let name = short(app.name());
        let name = if name.is_empty() || name == short(app.process()) {
            process.clone()
        } else {
            name
        };
        kept.push(app.named(process, name));
        if kept.len() == APPS_MAX {
            break;
        }
    }
    kept
}

pub fn find<'a, T: Listed>(apps: &'a [T], process: &str) -> Option<&'a T> {
    let wanted = key(process);
    if wanted.is_empty() {
        return None;
    }
    apps.iter().find(|app| key(app.process()) == wanted)
}

pub fn cannot_add<T: Listed>(apps: &[T], written: &str) -> Option<CannotAdd> {
    let process = process_name(written);
    let lower = process.to_lowercase();
    let unusable = key(&process).is_empty()
        || process.contains(['<', '>', ':', '"', '|', '?', '*'])
        || NOT_A_PROGRAM.iter().any(|end| lower.ends_with(end));
    if unusable {
        Some(CannotAdd::Unusable)
    } else if find(apps, &process).is_some() {
        Some(CannotAdd::Listed)
    } else {
        (apps.len() >= APPS_MAX).then_some(CannotAdd::Full)
    }
}

pub fn add<T: Listed>(apps: &[T], written: &str, name: &str) -> Vec<T> {
    let mut apps = apps.to_vec();
    if cannot_add(&apps, written).is_none() {
        let name = if name.is_empty() { written } else { name };
        apps.push(T::new(written, name));
    }
    cleaned(apps)
}
