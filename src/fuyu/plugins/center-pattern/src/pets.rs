use std::collections::BTreeSet;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_data::fs::{At, Fs, Kind, Read, Stat, State};
use serde_json::Value;

use crate::old::parse_disabled_plugins;
use crate::sheet::{
    HEADER_BYTES, MAX_MANIFEST_BYTES, MAX_SHEET_BYTES, parse_header, sheet_rows,
};

const MANIFEST_FILE: &str = "pet.json";
const DEFAULT_SHEETS: [&str; 2] = ["spritesheet.webp", "spritesheet.png"];
const PACKAGES_DIR: &str = "packages";
const PLUGINS_YML: &str = "plugins.yml";
const MAX_MASCOTS_PER_PLUGIN: usize = 8;
const MAX_DISPLAY_NAME_CHARS: usize = 64;
const MAX_PACKAGE_JSON_BYTES: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PetSource {
    App,
    Codex,
    Plugin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetEntry {
    pub id: String,
    pub display_name: String,
    pub source: PetSource,
    pub sheet_path: String,
    pub width: u32,
    pub height: u32,
    pub rows: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PetManifest {
    pub display_name: Option<String>,
    pub spritesheet_path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanResult {
    pub pets: Vec<PetEntry>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PetChoicesState<'a> {
    Loading,
    Failed,
    Ready(&'a [PetEntry]),
}

pub struct ChoiceLabels<'a> {
    pub unset: &'a str,
    pub none: &'a str,
    pub failed: &'a str,
    pub loading: &'a str,
    pub app: &'a str,
}

pub fn build_pet_options(
    state: PetChoicesState<'_>,
    current: &str,
    labels: &ChoiceLabels<'_>,
    format_missing: impl Fn(&str) -> String,
) -> Vec<PetOption> {
    match state {
        PetChoicesState::Loading => vec![PetOption {
            value: current.to_owned(),
            label: labels.loading.to_owned(),
        }],
        PetChoicesState::Failed => {
            let mut choices = vec![PetOption {
                value: String::new(),
                label: labels.failed.to_owned(),
            }];
            if !current.is_empty() {
                choices.push(PetOption {
                    value: current.to_owned(),
                    label: current.to_owned(),
                });
            }
            choices
        }
        PetChoicesState::Ready(list) => {
            let unset = if list.is_empty() { labels.none } else { labels.unset };
            let mut choices = vec![PetOption {
                value: String::new(),
                label: unset.to_owned(),
            }];
            for pet in list {
                let label = if pet.source == PetSource::App {
                    format!("{} · {}", pet.display_name, labels.app)
                } else {
                    pet.display_name.clone()
                };
                choices.push(PetOption {
                    value: pet.id.clone(),
                    label,
                });
            }
            if !current.is_empty() && !list.iter().any(|pet| pet.id == current) {
                choices.push(PetOption {
                    value: current.to_owned(),
                    label: format_missing(current),
                });
            }
            choices
        }
    }
}

pub fn is_valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && !id.starts_with('.')
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub fn is_valid_asset_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
}

pub fn is_valid_sheet_name(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." {
        return false;
    }
    if name.contains(['/', '\\', ':', '\0']) {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".webp") || lower.ends_with(".png")
}

pub fn is_safe_relative(path: &str) -> bool {
    if path.is_empty() || path.contains('\\') || path.contains('\0') || path.starts_with('/') {
        return false;
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return false;
    }
    path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

pub fn plugin_pet_id(plugin_name: &str, mascot_id: &str) -> String {
    let mut slug = String::from("plugin.");
    for ch in plugin_name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if matches!(ch, '-' | '_' | '.') {
            slug.push(ch);
        } else if ch == '/' && !slug.ends_with('.') {
            slug.push('.');
        }
    }
    if !slug.ends_with('.') {
        slug.push('.');
    }
    slug.push_str(mascot_id);
    slug.chars().take(64).collect()
}

pub fn trim_display_name(raw: &str) -> Option<String> {
    let trimmed: String = raw.trim().chars().take(MAX_DISPLAY_NAME_CHARS).collect();
    (!trimmed.is_empty()).then_some(trimmed)
}

pub fn extract_display_name(value: &Value, locale: &str) -> Option<String> {
    let raw = if let Some(text) = value.as_str() {
        Some(text)
    } else if let Some(obj) = value.as_object() {
        let zh_first = locale.starts_with("zh");
        let keys: [&str; 3] = if zh_first {
            ["zh-CN", "zh", "en"]
        } else {
            ["en", "zh-CN", "zh"]
        };
        keys.into_iter()
            .find_map(|key| obj.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()))
    } else {
        None
    }?;
    trim_display_name(raw)
}

fn join_path(base: &str, child: &str) -> String {
    let mut out = String::with_capacity(base.len() + 1 + child.len());
    out.push_str(base);
    out.push('/');
    out.push_str(child);
    out
}

pub fn parse_manifest(bytes: &[u8]) -> Option<PetManifest> {
    let cleaned = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let value: Value = serde_json::from_slice(cleaned).ok()?;
    let obj = value.as_object()?;
    let display_name = match obj.get("displayName") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return None,
    };
    let spritesheet_path = match obj.get("spritesheetPath") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return None,
    };
    Some(PetManifest {
        display_name,
        spritesheet_path,
    })
}

fn content_bytes(content: Content) -> Option<Vec<u8>> {
    match content {
        Content::Bytes(bytes) => Some(bytes.0),
        Content::Text(text) => Some(text.into_bytes()),
        Content::Blob(_) => None,
    }
}

async fn safe_subpath(fs: &dyn Fs, root: &str, relative: &str) -> bool {
    let mut current = root.to_owned();
    let parts: Vec<&str> = relative.split('/').collect();
    if parts.len() <= 1 {
        return true;
    }
    let mut dirs = Vec::with_capacity(parts.len() - 1);
    for part in &parts[..parts.len() - 1] {
        current.push('/');
        current.push_str(part);
        dirs.push(current.clone());
    }
    let Ok(statuses) = fs.stat(Caller::default(), Stat { paths: dirs }).await else {
        return false;
    };
    statuses
        .iter()
        .all(|status| status.state == State::Present && !status.link && status.kind == Some(Kind::Dir))
}

async fn read_regular_capped(fs: &dyn Fs, path: &str, max_bytes: u64, pace: &mut Pace) -> Option<Vec<u8>> {
    let statuses = fs
        .stat(Caller::default(), Stat { paths: vec![path.to_owned()] })
        .await
        .ok()?;
    let status = statuses.first()?;
    if status.state != State::Present || status.link || status.kind != Some(Kind::File) || status.size > max_bytes {
        return None;
    }
    let read = fs
        .read(
            Caller::default(),
            Read {
                path: path.to_owned(),
                offset: 0,
                length: Some(max_bytes + 1),
                blob: false,
            },
        )
        .await
        .ok()?;
    let bytes = content_bytes(read.content)?;
    if bytes.len() as u64 > max_bytes {
        return None;
    }
    pace.spend(bytes.len().max(256)).await;
    Some(bytes)
}

async fn validate_sheet(fs: &dyn Fs, path: &str, pace: &mut Pace) -> Option<(u32, u32, u32)> {
    let statuses = fs
        .stat(Caller::default(), Stat { paths: vec![path.to_owned()] })
        .await
        .ok()?;
    let status = statuses.first()?;
    if status.state != State::Present
        || status.link
        || status.kind != Some(Kind::File)
        || status.size == 0
        || status.size > MAX_SHEET_BYTES
    {
        return None;
    }
    let read = fs
        .read(
            Caller::default(),
            Read {
                path: path.to_owned(),
                offset: 0,
                length: Some(HEADER_BYTES as u64),
                blob: false,
            },
        )
        .await
        .ok()?;
    let bytes = content_bytes(read.content)?;
    pace.spend(bytes.len().max(128)).await;
    let header = parse_header(&bytes)?;
    let rows = sheet_rows(header.width, header.height)?;
    Some((header.width, header.height, rows))
}

async fn load_pet(
    fs: &dyn Fs,
    source: PetSource,
    root: &str,
    id: &str,
    pace: &mut Pace,
) -> Option<PetEntry> {
    if !is_valid_id(id) {
        return None;
    }
    let dir = join_path(root, id);
    let dir_status = fs
        .stat(Caller::default(), Stat { paths: vec![dir.clone()] })
        .await
        .ok()?;
    let status = dir_status.first()?;
    if status.state != State::Present || status.link || status.kind != Some(Kind::Dir) {
        return None;
    }
    let manifest_bytes = read_regular_capped(fs, &join_path(&dir, MANIFEST_FILE), MAX_MANIFEST_BYTES, pace).await?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let mut candidates: Vec<&str> = Vec::with_capacity(3);
    if let Some(custom) = manifest.spritesheet_path.as_deref()
        && is_valid_sheet_name(custom)
    {
        candidates.push(custom);
    }
    candidates.extend(DEFAULT_SHEETS);
    let mut found_sheet = None;
    for name in candidates {
        let candidate = join_path(&dir, name);
        if let Some((width, height, rows)) = validate_sheet(fs, &candidate, pace).await {
            found_sheet = Some((candidate, width, height, rows));
            break;
        }
    }
    let (sheet_path, width, height, rows) = found_sheet?;
    let display_name = manifest
        .display_name
        .as_deref()
        .and_then(trim_display_name)
        .unwrap_or_else(|| id.to_owned());
    Some(PetEntry {
        id: id.to_owned(),
        display_name,
        source,
        sheet_path,
        width,
        height,
        rows,
    })
}

fn is_not_found(failure: &Failure) -> bool {
    failure.code == Failure::NOT_FOUND
}

async fn collect_package_dirs(fs: &dyn Fs, packages_root: &str, pace: &mut Pace) -> Vec<String> {
    let Ok(listing) = fs.list(Caller::default(), At { path: packages_root.to_owned() }).await else {
        return Vec::new();
    };
    pace.spend(listing.entries.len() * 64 + 128).await;
    let mut dirs = Vec::new();
    for entry in listing.entries {
        if entry.kind != Kind::Dir {
            continue;
        }
        let path = join_path(packages_root, &entry.name);
        if entry.name.starts_with('@') {
            if let Ok(scoped) = fs.list(Caller::default(), At { path: path.clone() }).await {
                pace.spend(scoped.entries.len() * 64 + 128).await;
                for sub in scoped.entries {
                    if sub.kind == Kind::Dir {
                        dirs.push(join_path(&path, &sub.name));
                    }
                }
            }
        } else {
            dirs.push(path);
        }
    }
    dirs.sort();
    dirs
}

async fn scan_plugin_pets(
    fs: &dyn Fs,
    plugins_root: &str,
    locale: &str,
    pace: &mut Pace,
) -> Vec<PetEntry> {
    let disabled: BTreeSet<String> = match read_regular_capped(fs, &join_path(plugins_root, PLUGINS_YML), 512 * 1024, pace).await {
        Some(bytes) => String::from_utf8(bytes)
            .map(|text| parse_disabled_plugins(&text))
            .unwrap_or_default(),
        None => BTreeSet::new(),
    };
    let packages_root = join_path(plugins_root, PACKAGES_DIR);
    let mut found = Vec::new();
    for pkg_dir in collect_package_dirs(fs, &packages_root, pace).await {
        let Some(pkg_bytes) = read_regular_capped(fs, &join_path(&pkg_dir, "package.json"), MAX_PACKAGE_JSON_BYTES, pace).await else {
            continue;
        };
        let cleaned = pkg_bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&pkg_bytes);
        let Ok(pkg) = serde_json::from_slice::<Value>(cleaned) else {
            continue;
        };
        let Some(plugin_name) = pkg.get("name").and_then(Value::as_str) else {
            continue;
        };
        if disabled.contains(plugin_name) {
            continue;
        }
        let Some(mascots) = pkg
            .get("fuyu")
            .and_then(|fuyu| fuyu.get("mascots"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for entry in mascots.iter().take(MAX_MASCOTS_PER_PLUGIN) {
            let Some(entry_id) = entry.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(entry_kind) = entry.get("kind").and_then(Value::as_str) else {
                continue;
            };
            let Some(entry_file) = entry.get("file").and_then(Value::as_str) else {
                continue;
            };
            let Some(entry_name) = entry.get("name") else {
                continue;
            };
            let entry_sheet = entry.get("sheet").and_then(Value::as_str);
            if entry_kind != "pixel"
                || !is_valid_asset_id(entry_id)
                || !is_safe_relative(entry_file)
                || !entry_file.to_ascii_lowercase().ends_with(".json")
            {
                continue;
            }
            if !safe_subpath(fs, &pkg_dir, entry_file).await {
                continue;
            }
            let manifest_path = join_path(&pkg_dir, entry_file);
            let Some(manifest_bytes) = read_regular_capped(fs, &manifest_path, MAX_MANIFEST_BYTES, pace).await else {
                continue;
            };
            let Some(manifest) = parse_manifest(&manifest_bytes) else {
                continue;
            };
            let mut sheet = None;
            if let Some(rel) = entry_sheet {
                let lower = rel.to_ascii_lowercase();
                if is_safe_relative(rel)
                    && (lower.ends_with(".webp") || lower.ends_with(".png"))
                    && safe_subpath(fs, &pkg_dir, rel).await
                {
                    let path = join_path(&pkg_dir, rel);
                    if let Some((w, h, rows)) = validate_sheet(fs, &path, pace).await {
                        sheet = Some((path, w, h, rows));
                    }
                }
            }
            if sheet.is_none() {
                let dir = manifest_path.rsplit_once('/').map_or(pkg_dir.as_str(), |(parent, _)| parent);
                let mut names: Vec<&str> = Vec::with_capacity(3);
                if let Some(custom) = manifest.spritesheet_path.as_deref()
                    && is_valid_sheet_name(custom)
                {
                    names.push(custom);
                }
                names.extend(DEFAULT_SHEETS);
                for name in names {
                    let path = join_path(dir, name);
                    if let Some((w, h, rows)) = validate_sheet(fs, &path, pace).await {
                        sheet = Some((path, w, h, rows));
                        break;
                    }
                }
            }
            let Some((sheet_path, width, height, rows)) = sheet else {
                continue;
            };
            let id = plugin_pet_id(plugin_name, entry_id);
            if !is_valid_id(&id) || found.iter().any(|known: &PetEntry| known.id.eq_ignore_ascii_case(&id)) {
                continue;
            }
            let display_name = extract_display_name(entry_name, locale)
                .or_else(|| manifest.display_name.as_deref().and_then(trim_display_name))
                .unwrap_or_else(|| entry_id.to_owned());
            found.push(PetEntry {
                id,
                display_name,
                source: PetSource::Plugin,
                sheet_path,
                width,
                height,
                rows,
            });
        }
    }
    found.sort_by_key(|pet| pet.display_name.to_ascii_lowercase());
    found
}

pub async fn scan_roots_from_fs(
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    legacy_home: Option<String>,
    locale: String,
) -> ScanResult {
    let known = fs.known_dirs(Caller::default(), ()).await.unwrap_or_default();
    let mut roots = Vec::new();
    if let Some(data) = known.data.as_deref().filter(|path| !path.is_empty()) {
        roots.push((PetSource::App, join_path(data.replace('\\', "/").trim_end_matches('/'), "pets")));
    } else {
        roots.push((PetSource::App, "pets".to_owned()));
    }
    if let Some(home) = legacy_home.as_deref().filter(|path| !path.is_empty()) {
        let legacy_pets = join_path(home.replace('\\', "/").trim_end_matches('/'), "pets");
        if roots.iter().all(|(_, existing)| existing != &legacy_pets) {
            roots.push((PetSource::App, legacy_pets));
        }
    }
    if let Some(home) = known.home.as_deref().filter(|path| !path.is_empty()) {
        roots.push((
            PetSource::Codex,
            join_path(home.replace('\\', "/").trim_end_matches('/'), ".codex/pets"),
        ));
    }
    let legacy_plugins = legacy_home
        .as_deref()
        .filter(|path| !path.is_empty())
        .map(|home| join_path(home.replace('\\', "/").trim_end_matches('/'), "plugins-v3"));
    scan_all(fs, timer, roots, legacy_plugins, locale).await
}

pub async fn scan_all(
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    roots: Vec<(PetSource, String)>,
    legacy_plugins_root: Option<String>,
    locale: String,
) -> ScanResult {
    let mut pace = Pace::new(timer);
    let mut pets: Vec<PetEntry> = Vec::new();
    let mut first_error: Option<String> = None;
    let mut succeeded_any = false;

    for (source, root) in roots {
        let root = root.replace('\\', "/").trim_end_matches('/').to_owned();
        if root.is_empty() {
            continue;
        }
        let entries = match fs.list(Caller::default(), At { path: root.clone() }).await {
            Ok(listing) => {
                succeeded_any = true;
                listing.entries
            }
            Err(failure) if is_not_found(&failure) => {
                succeeded_any = true;
                continue;
            }
            Err(failure) => {
                if first_error.is_none() {
                    first_error = Some(failure.message);
                }
                continue;
            }
        };
        pace.spend(entries.len() * 64 + 128).await;
        let mut found = Vec::new();
        for entry in entries {
            if entry.kind != Kind::Dir {
                continue;
            }
            if pets.iter().any(|known| known.id.eq_ignore_ascii_case(&entry.name)) {
                continue;
            }
            if let Some(pet) = load_pet(&*fs, source, &root, &entry.name, &mut pace).await {
                found.push(pet);
            }
        }
        found.sort_by_key(|pet| pet.display_name.to_ascii_lowercase());
        for pet in found {
            if pets.iter().all(|known| !known.id.eq_ignore_ascii_case(&pet.id)) {
                pets.push(pet);
            }
        }
    }

    if let Some(plugins_root) = legacy_plugins_root {
        let plugins_root = plugins_root.replace('\\', "/").trim_end_matches('/').to_owned();
        if !plugins_root.is_empty() {
            for pet in scan_plugin_pets(&*fs, &plugins_root, &locale, &mut pace).await {
                if pets.iter().all(|known| !known.id.eq_ignore_ascii_case(&pet.id)) {
                    pets.push(pet);
                }
            }
        }
    }

    let error = if !succeeded_any && pets.is_empty() {
        first_error
    } else {
        None
    };
    ScanResult { pets, error }
}
