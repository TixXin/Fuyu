mod sheet;
#[cfg(test)]
mod tests;

use base64::{engine::general_purpose, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

use crate::system::windows_home_dir;
use sheet::{image_header, sheet_rows, HEADER_BYTES};

const MANIFEST_FILE_NAME: &str = "pet.json";
const DEFAULT_SHEETS: [&str; 2] = ["spritesheet.webp", "spritesheet.png"];
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_SHEET_BYTES: u64 = 4 * 1024 * 1024;
const PLUGINS_V3_DIR: &str = "plugins-v3";
const PACKAGES_DIR: &str = "packages";
const PLUGINS_YML: &str = "plugins.yml";
const MAX_MASCOTS_PER_PLUGIN: usize = 8;
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(target_os = "macos")]
const O_NOFOLLOW: i32 = 0x0100;
const MAX_DISPLAY_NAME_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PetSource {
    App,
    Codex,
    Plugin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetInfo {
    pub id: String,
    pub display_name: String,
    pub source: PetSource,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PetManifest {
    display_name: Option<String>,
    spritesheet_path: Option<String>,
}

#[derive(Deserialize)]
struct PluginPackageJson {
    name: Option<String>,
    #[serde(default)]
    fuyu: Option<PluginFuyuSection>,
}

#[derive(Deserialize)]
struct PluginFuyuSection {
    #[serde(default)]
    mascots: Vec<PluginMascotEntry>,
}

#[derive(Deserialize)]
struct PluginMascotEntry {
    id: String,
    name: Value,
    kind: String,
    file: String,
    #[serde(default)]
    sheet: Option<String>,
}

pub(crate) struct Pet {
    pub(crate) info: PetInfo,
    sheet: PathBuf,
    mime: &'static str,
}

#[tauri::command]
pub async fn list_pets(app: AppHandle) -> Result<Vec<PetInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut pets = list_pets_in(&pet_roots(&app));
        for pet in plugin_pets(&app) {
            if pets.iter().all(|known| !known.id.eq_ignore_ascii_case(&pet.info.id)) {
                pets.push(pet.info);
            }
        }
        Ok(pets)
    })
    .await
    .map_err(|error| format!("Failed to join the list pets task: {error}"))?
}

#[tauri::command]
pub async fn get_pet_spritesheet(app: AppHandle, id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let roots = pet_roots(&app);
        let plugins = plugin_pets(&app);
        read_spritesheet_with_plugins(&roots, &plugins, &id)
    })
    .await
    .map_err(|error| format!("Failed to join the pet spritesheet task: {error}"))?
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::pets::list_pets,
            crate::pets::get_pet_spritesheet,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

fn pet_roots(app: &AppHandle) -> Vec<(PetSource, PathBuf)> {
    let mut roots = Vec::new();
    if let Ok(dir) = crate::home_dir::fuyu_home(app.path()) {
        roots.push((PetSource::App, dir.join("pets")));
    }
    if let Ok(home) = windows_home_dir() {
        roots.push((PetSource::Codex, home.join(".codex").join("pets")));
    }
    roots
}

fn plugin_pets(app: &AppHandle) -> Vec<Pet> {
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return Vec::new();
    };
    let plugins_root = home.join(PLUGINS_V3_DIR);
    let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins_root.join(PLUGINS_YML));
    scan_plugin_pets_in(&plugins_root, &disabled)
}

pub(crate) fn list_pets_in(roots: &[(PetSource, PathBuf)]) -> Vec<PetInfo> {
    let mut pets: Vec<PetInfo> = Vec::new();
    for (source, root) in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let mut found: Vec<PetInfo> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter_map(|id| load_pet(*source, root, &id).map(|pet| pet.info))
            .filter(|pet| {
                pets.iter()
                    .all(|known| !known.id.eq_ignore_ascii_case(&pet.id))
            })
            .collect();
        found.sort_by_key(|pet| pet.display_name.to_lowercase());
        pets.extend(found);
    }
    pets
}

fn read_pet_data_url(pet: &Pet, id: &str) -> Result<String, String> {
    let bytes = read_capped(&pet.sheet, MAX_SHEET_BYTES)
        .map_err(|error| format!("Failed to read the spritesheet of {id}: {error}"))?;
    let header = image_header(&bytes).filter(|h| sheet_rows(h.width, h.height).is_some());
    if header.map(|header| header.mime) != Some(pet.mime) {
        return Err(format!(
            "The spritesheet of {id} changed while it was read."
        ));
    }
    Ok(format!(
        "data:{};base64,{}",
        pet.mime,
        general_purpose::STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
pub(crate) fn read_spritesheet_in(
    roots: &[(PetSource, PathBuf)],
    id: &str,
) -> Result<String, String> {
    read_spritesheet_with_plugins(roots, &[], id)
}

pub(crate) fn read_spritesheet_with_plugins(
    roots: &[(PetSource, PathBuf)],
    plugin_pets: &[Pet],
    id: &str,
) -> Result<String, String> {
    if !is_valid_id(id) {
        return Err(format!("Invalid pet id: {id}"));
    }
    if let Some(pet) = roots.iter().find_map(|(source, root)| load_pet(*source, root, id)) {
        return read_pet_data_url(&pet, id);
    }
    if let Some(pet) = plugin_pets.iter().find(|pet| pet.info.id == id) {
        return read_pet_data_url(pet, id);
    }
    Err(format!("Pet not found or invalid: {id}"))
}

pub(crate) fn is_valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn is_valid_asset_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
}

fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains('\0')
        && !path.starts_with('/')
        && !(path.len() >= 2 && path.as_bytes()[1] == b':' && path.as_bytes()[0].is_ascii_alphabetic())
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

fn plugin_pet_id(plugin_name: &str, mascot_id: &str) -> String {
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

fn extract_display_name(value: &Value) -> Option<String> {
    let raw = if let Some(text) = value.as_str() {
        Some(text)
    } else if let Some(obj) = value.as_object() {
        obj.get("zh-CN")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| obj.get("en").and_then(Value::as_str))
    } else {
        None
    }?;
    let trimmed: String = raw.trim().chars().take(MAX_DISPLAY_NAME_CHARS).collect();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn collect_package_dirs(packages_root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(entries) = fs::read_dir(packages_root) else {
        return dirs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('@') {
            if let Ok(scoped) = fs::read_dir(&path) {
                for sub in scoped.flatten() {
                    if sub.path().is_dir() {
                        dirs.push(sub.path());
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

fn check_sheet_path(root: &Path, candidate: PathBuf) -> Option<(PathBuf, &'static str)> {
    let path = candidate.canonicalize().ok()?;
    if !path.starts_with(root) {
        return None;
    }
    let mut file = open_regular_file(&path).ok()?;
    if file.metadata().ok()?.len() > MAX_SHEET_BYTES {
        return None;
    }
    let mut header = [0u8; HEADER_BYTES];
    file.read_exact(&mut header).ok()?;
    let header = image_header(&header)?;
    sheet_rows(header.width, header.height)?;
    Some((path, header.mime))
}

pub(crate) fn scan_plugin_pets_in(plugins_root: &Path, disabled: &BTreeSet<String>) -> Vec<Pet> {
    let packages_root = plugins_root.join(PACKAGES_DIR);
    let mut pets = Vec::new();
    for pkg_dir in collect_package_dirs(&packages_root) {
        let Ok(root) = pkg_dir.canonicalize() else {
            continue;
        };
        let Ok(pkg_text) = fs::read_to_string(root.join("package.json")) else {
            continue;
        };
        let Ok(pkg) = serde_json::from_str::<PluginPackageJson>(&pkg_text) else {
            continue;
        };
        let Some(plugin_name) = pkg.name.as_deref() else {
            continue;
        };
        if disabled.contains(plugin_name) {
            continue;
        }
        let Some(fuyu) = pkg.fuyu else {
            continue;
        };
        for entry in fuyu.mascots.into_iter().take(MAX_MASCOTS_PER_PLUGIN) {
            if entry.kind != "pixel" || !is_valid_asset_id(&entry.id) || !is_safe_relative(&entry.file) || !entry.file.to_ascii_lowercase().ends_with(".json") {
                continue;
            }
            let Ok(manifest_path) = root.join(&entry.file).canonicalize() else {
                continue;
            };
            if !manifest_path.starts_with(&root) {
                continue;
            }
            let Ok(manifest_text) = read_capped(&manifest_path, MAX_MANIFEST_BYTES) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_slice::<PetManifest>(&manifest_text) else {
                continue;
            };
            let explicit_sheet = entry.sheet.as_deref().and_then(|rel| {
                let lower = rel.to_ascii_lowercase();
                if !is_safe_relative(rel) || !(lower.ends_with(".webp") || lower.ends_with(".png")) {
                    return None;
                }
                check_sheet_path(&root, root.join(rel))
            });
            let sheet_pair = explicit_sheet.or_else(|| {
                let dir = manifest_path.parent()?;
                manifest
                    .spritesheet_path
                    .as_deref()
                    .into_iter()
                    .chain(DEFAULT_SHEETS)
                    .find_map(|name| check_sheet(&root, dir, name))
            });
            let Some((sheet, mime)) = sheet_pair else {
                continue;
            };
            let id = plugin_pet_id(plugin_name, &entry.id);
            if !is_valid_id(&id) || pets.iter().any(|known: &Pet| known.info.id.eq_ignore_ascii_case(&id)) {
                continue;
            }
            let display_name = extract_display_name(&entry.name)
                .or_else(|| {
                    manifest
                        .display_name
                        .map(|n| n.trim().chars().take(MAX_DISPLAY_NAME_CHARS).collect::<String>())
                        .filter(|n| !n.is_empty())
                })
                .unwrap_or_else(|| entry.id.clone());
            pets.push(Pet {
                info: PetInfo {
                    id,
                    display_name,
                    source: PetSource::Plugin,
                },
                sheet,
                mime,
            });
        }
    }
    pets.sort_by_key(|pet| pet.info.display_name.to_lowercase());
    pets
}

fn is_valid_sheet_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    Path::new(name).file_name().and_then(|n| n.to_str()) == Some(name)
        && !name.contains(['/', '\\', ':'])
        && (lower.ends_with(".webp") || lower.ends_with(".png"))
}

fn load_pet(source: PetSource, root: &Path, id: &str) -> Option<Pet> {
    if !is_valid_id(id) {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let dir = root.join(id).canonicalize().ok()?;
    if !dir.starts_with(&root) || !dir.is_dir() {
        return None;
    }
    let manifest_path = dir.join(MANIFEST_FILE_NAME).canonicalize().ok()?;
    if !manifest_path.starts_with(&root) {
        return None;
    }
    let manifest_text = read_capped(&manifest_path, MAX_MANIFEST_BYTES).ok()?;
    let manifest: PetManifest = serde_json::from_slice(&manifest_text).ok()?;
    let (sheet, mime) = manifest
        .spritesheet_path
        .as_deref()
        .into_iter()
        .chain(DEFAULT_SHEETS)
        .find_map(|name| check_sheet(&root, &dir, name))?;
    let display_name = manifest
        .display_name
        .map(|name| {
            name.trim()
                .chars()
                .take(MAX_DISPLAY_NAME_CHARS)
                .collect::<String>()
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| id.to_string());
    Some(Pet {
        info: PetInfo {
            id: id.to_string(),
            display_name,
            source,
        },
        sheet,
        mime,
    })
}

fn check_sheet(root: &Path, dir: &Path, name: &str) -> Option<(PathBuf, &'static str)> {
    if !is_valid_sheet_name(name) {
        return None;
    }
    check_sheet_path(root, dir.join(name))
}

fn open_regular_file(path: &Path) -> Result<fs::File, String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    #[cfg(target_os = "macos")]
    options.custom_flags(O_NOFOLLOW);
    let file = options
        .open(path)
        .map_err(|error| error.to_string())?;
    if !file
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("not a regular file".to_string());
    }
    Ok(file)
}

fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let file = open_regular_file(path)?;
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > max {
        return Err(format!("larger than {max} bytes"));
    }
    Ok(bytes)
}
