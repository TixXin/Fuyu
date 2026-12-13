use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{ipc::Response, AppHandle, Manager};

use crate::user_error::UserError;

pub(crate) const PACKS_DIR: &str = "sound-packs";
pub(crate) const PLUGINS_V3_DIR: &str = "plugins-v3";
const PACKAGES_DIR: &str = "packages";
pub(crate) const PLUGINS_YML: &str = "plugins.yml";
const MANIFEST: &str = "pack.json";
pub(crate) const SOUND_EVENTS: [&str; 12] = [
    "start", "complete", "error", "approval", "question", "ack", "compact", "idle", "quotaLow", "quotaReset", "notify", "warning",
];
const EXTENSIONS: [&str; 5] = ["wav", "mp3", "ogg", "m4a", "flac"];
const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 120;
const MAX_PACKS_PER_PLUGIN: usize = 8;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SoundPack {
    pub id: String,
    pub name: String,
    pub author: String,
    pub license: String,
    pub sounds: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_en: Option<String>,
    #[serde(default)]
    pub from_plugin: bool,
}

const PLUGIN_PACK_PREFIX: &str = "plugin:";

#[derive(Deserialize)]
struct PluginPackageJson {
    name: Option<String>,
    license: Option<String>,
    #[serde(default)]
    fuyu: Option<PluginFuyuSection>,
}

#[derive(Deserialize)]
struct PluginFuyuSection {
    #[serde(default, rename = "soundPacks")]
    sound_packs: Vec<PluginSoundPackEntry>,
}

#[derive(Deserialize)]
struct PluginSoundPackEntry {
    id: String,
    name: Value,
    dir: String,
    #[serde(default)]
    events: BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct SoundPackImport {
    name: String,
    author: String,
    license: String,
    files: Vec<SoundPackFile>,
}

#[derive(Deserialize)]
pub struct SoundPackFile {
    event: String,
    name: String,
    bytes: Vec<u8>,
}

fn packs_dir(app: &AppHandle) -> Result<PathBuf, UserError> {
    crate::home_dir::fuyu_home(app.path())
        .map(|dir| dir.join(PACKS_DIR))
        .map_err(|error| UserError::new("soundPack.noDataDir", "Could not find the app data folder.").detail(error))
}

fn plugins_v3_dir(app: &AppHandle) -> Result<PathBuf, UserError> {
    crate::home_dir::fuyu_home(app.path())
        .map(|dir| dir.join(PLUGINS_V3_DIR))
        .map_err(|error| UserError::new("soundPack.noDataDir", "Could not find the app data folder.").detail(error))
}

fn clean_text(value: &str) -> String {
    value.trim().chars().filter(|c| !c.is_control()).take(MAX_TEXT_CHARS).collect()
}

pub(crate) fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_valid_asset_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
}

fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains('\0')
        && !path.starts_with('/')
        && !(path.len() >= 2 && path.as_bytes()[1] == b':' && path.as_bytes()[0].is_ascii_alphabetic())
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

fn extract_names(value: &Value, fallback: &str) -> (String, Option<String>) {
    if let Some(text) = value.as_str() {
        let cleaned = clean_text(text);
        return (if cleaned.is_empty() { fallback.to_owned() } else { cleaned }, None);
    }
    if let Some(obj) = value.as_object() {
        let zh = obj.get("zh-CN").and_then(Value::as_str).map(clean_text).filter(|s| !s.is_empty());
        let en = obj.get("en").and_then(Value::as_str).map(clean_text).filter(|s| !s.is_empty());
        let primary = zh.or_else(|| en.clone()).unwrap_or_else(|| fallback.to_owned());
        return (primary, en);
    }
    (fallback.to_owned(), None)
}

pub(crate) fn pack_id(name: &str, now_ms: u128) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
        if slug.len() >= 32 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "pack" } else { slug };
    format!("{slug}-{now_ms:x}")
}

pub(crate) fn sound_extension(name: &str) -> Option<String> {
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    EXTENSIONS.contains(&extension.as_str()).then_some(extension)
}

type PackFile = (String, Vec<u8>);

pub(crate) fn plan_import(pack: SoundPackImport, id: String) -> Result<(SoundPack, Vec<PackFile>), UserError> {
    let mut sounds = BTreeMap::new();
    let mut files = Vec::new();
    for file in pack.files {
        if !SOUND_EVENTS.contains(&file.event.as_str()) || sounds.contains_key(&file.event) {
            continue;
        }
        let extension = sound_extension(&file.name).ok_or_else(|| {
            UserError::new("soundPack.format", format!("Unsupported sound format: {}", file.name)).arg("name", file.name.as_str())
        })?;
        if file.bytes.is_empty() || file.bytes.len() > MAX_FILE_BYTES {
            return Err(UserError::new(
                "soundPack.sizeOrEmpty",
                format!("The sound file is empty or too large: {} (at most 4 MB).", file.name),
            )
            .arg("name", file.name.as_str()));
        }
        let stored = format!("{}.{extension}", file.event);
        sounds.insert(file.event, stored.clone());
        files.push((stored, file.bytes));
    }
    if sounds.is_empty() {
        return Err(UserError::new("soundPack.empty", "There are no usable sounds in this folder."));
    }
    let name = clean_text(&pack.name);
    let pack = SoundPack {
        id,
        name: if name.is_empty() { "音效包".into() } else { name },
        author: clean_text(&pack.author),
        license: clean_text(&pack.license),
        sounds,
        name_en: None,
        from_plugin: false,
    };
    Ok((pack, files))
}

fn read_pack(dir: &Path) -> Option<SoundPack> {
    let pack: SoundPack = serde_json::from_slice(&fs::read(dir.join(MANIFEST)).ok()?).ok()?;
    let folder_id = dir.file_name()?.to_str()?;
    (pack.id == folder_id && is_valid_id(&pack.id)).then_some(pack)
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

pub(crate) fn scan_plugin_sound_packs(plugins_root: &Path, disabled: &BTreeSet<String>) -> Vec<(SoundPack, PathBuf)> {
    let packages_root = plugins_root.join(PACKAGES_DIR);
    let mut out = Vec::new();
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
        let license = pkg.license.as_deref().map(clean_text).unwrap_or_default();
        for entry in fuyu.sound_packs.into_iter().take(MAX_PACKS_PER_PLUGIN) {
            if !is_valid_asset_id(&entry.id) || !is_safe_relative(&entry.dir) {
                continue;
            }
            let Ok(pack_dir) = root.join(&entry.dir).canonicalize() else {
                continue;
            };
            if !pack_dir.starts_with(&root) || !pack_dir.is_dir() {
                continue;
            }
            let mut sounds = BTreeMap::new();
            for (event, rel_file) in entry.events {
                if !SOUND_EVENTS.contains(&event.as_str()) || !is_safe_relative(&rel_file) || sound_extension(&rel_file).is_none() {
                    continue;
                }
                let Ok(file_path) = pack_dir.join(&rel_file).canonicalize() else {
                    continue;
                };
                if !file_path.starts_with(&pack_dir) || !file_path.is_file() {
                    continue;
                }
                let Ok(meta) = fs::metadata(&file_path) else {
                    continue;
                };
                if meta.len() == 0 || meta.len() > MAX_FILE_BYTES as u64 {
                    continue;
                }
                sounds.insert(event, rel_file);
            }
            if sounds.is_empty() {
                continue;
            }
            let (name, name_en) = extract_names(&entry.name, &entry.id);
            let pack = SoundPack {
                id: format!("{PLUGIN_PACK_PREFIX}{plugin_name}:{}", entry.id),
                name,
                author: clean_text(plugin_name),
                license: license.clone(),
                sounds,
                name_en,
                from_plugin: true,
            };
            out.push((pack, pack_dir));
        }
    }
    out
}

pub(crate) fn resolve_pack_in(local_root: &Path, plugins_root: &Path, disabled: &BTreeSet<String>, id: &str) -> Result<(SoundPack, PathBuf), UserError> {
    if id.starts_with(PLUGIN_PACK_PREFIX) {
        scan_plugin_sound_packs(plugins_root, disabled)
            .into_iter()
            .find(|(pack, _)| pack.id == id)
            .ok_or_else(|| UserError::new("soundPack.pluginGone", "This sound pack was not found; the plugin may be disabled or uninstalled."))
    } else if is_valid_id(id) {
        let dir = local_root.join(id);
        let pack = read_pack(&dir).ok_or_else(|| UserError::new("soundPack.notFound", "This sound pack was not found."))?;
        Ok((pack, dir))
    } else {
        Err(UserError::new("soundPack.badId", "The sound pack id is not valid."))
    }
}

pub(crate) fn read_pack_file_in(local_root: &Path, plugins_root: &Path, disabled: &BTreeSet<String>, id: &str, file: &str) -> Result<Vec<u8>, UserError> {
    let (pack, dir) = resolve_pack_in(local_root, plugins_root, disabled, id)?;
    if !is_safe_relative(file) || !pack.sounds.values().any(|listed| listed == file) {
        return Err(UserError::new("soundPack.fileMissing", "This file is not in the sound pack."));
    }
    let root = dir.canonicalize().map_err(|error| {
        UserError::new("soundPack.readSound", format!("Could not read sound {file}.")).arg("name", file).detail(error)
    })?;
    let path = root.join(file).canonicalize().map_err(|error| {
        UserError::new("soundPack.readSound", format!("Could not read sound {file}.")).arg("name", file).detail(error)
    })?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err(UserError::new("soundPack.fileMissing", "This file is not in the sound pack."));
    }
    let bytes = fs::read(&path).map_err(|error| {
        UserError::new("soundPack.readSound", format!("Could not read sound {file}.")).arg("name", file).detail(error)
    })?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(UserError::new("soundPack.tooLarge", format!("The sound file is too large: {file} (at most 4 MB).")).arg("name", file));
    }
    Ok(bytes)
}

fn resolve_pack(app: &AppHandle, id: &str) -> Result<(SoundPack, PathBuf), UserError> {
    let local = packs_dir(app)?;
    let plugins = plugins_v3_dir(app)?;
    let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins.join(PLUGINS_YML));
    resolve_pack_in(&local, &plugins, &disabled, id)
}

pub(crate) fn list_local_packs_in(dir: &Path) -> Vec<SoundPack> {
    let mut packs: Vec<SoundPack> = fs::read_dir(dir)
        .map(|entries| entries.flatten().filter_map(|entry| read_pack(&entry.path())).collect())
        .unwrap_or_default();
    packs.sort_by_key(|pack| pack.name.to_lowercase());
    packs
}

#[tauri::command]
pub async fn list_sound_packs(app: AppHandle) -> Result<Vec<SoundPack>, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = packs_dir(&app)?;
        let mut packs = list_local_packs_in(&dir);
        if let Ok(plugins) = plugins_v3_dir(&app) {
            let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins.join(PLUGINS_YML));
            packs.extend(scan_plugin_sound_packs(&plugins, &disabled).into_iter().map(|(pack, _)| pack));
        }
        packs.sort_by_key(|pack| pack.name.to_lowercase());
        Ok(packs)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn import_sound_pack(app: AppHandle, pack: SoundPackImport) -> Result<SoundPack, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or_default();
        let id = pack_id(&pack.name, now_ms);
        let (pack, files) = plan_import(pack, id)?;
        let dir = packs_dir(&app)?;
        let staging = dir.join(format!("{}.importing", pack.id));
        let write = || -> Result<(), UserError> {
            fs::create_dir_all(&staging).map_err(|error| {
                UserError::new("file.create", format!("Could not create {}.", staging.display()))
                    .arg("path", staging.display().to_string())
                    .detail(error)
            })?;
            for (name, bytes) in &files {
                fs::write(staging.join(name), bytes).map_err(|error| {
                    UserError::new("soundPack.writeSound", format!("Could not write sound {name}."))
                        .arg("name", name.as_str())
                        .detail(error)
                })?;
            }
            let manifest = serde_json::to_vec_pretty(&pack)
                .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
            fs::write(staging.join(MANIFEST), manifest).map_err(|error| {
                UserError::new("file.write", format!("Could not write {MANIFEST}.")).arg("path", MANIFEST).detail(error)
            })?;
            fs::rename(&staging, dir.join(&pack.id))
                .map_err(|error| UserError::new("soundPack.save", "Could not save the sound pack.").detail(error))
        };
        if let Err(error) = write() {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
        crate::kernel::send(crate::kernel::events::Target::PluginHost, "sounds.packsChanged", serde_json::json!({}));
        Ok(pack)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn remove_sound_pack(app: AppHandle, id: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        if id.starts_with(PLUGIN_PACK_PREFIX) {
            return Err(UserError::new(
                "soundPack.fromPlugin",
                "This sound pack comes from a plugin; disable or uninstall it on the Plugins page.",
            ));
        }
        if !is_valid_id(&id) {
            return Err(UserError::new("soundPack.badId", "The sound pack id is not valid."));
        }
        let dir = packs_dir(&app)?.join(&id);
        if read_pack(&dir).is_none() {
            return Err(UserError::new("soundPack.notFound", "This sound pack was not found."));
        }
        fs::remove_dir_all(&dir)
            .map_err(|error| UserError::new("soundPack.delete", "Could not delete the sound pack.").detail(error))?;
        crate::kernel::send(crate::kernel::events::Target::PluginHost, "sounds.packsChanged", serde_json::json!({}));
        Ok(())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn open_sound_pack_folder(app: AppHandle, id: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, dir) = resolve_pack(&app, &id)?;
        tauri_plugin_opener::open_path(&dir, None::<&str>)
            .map_err(|error| UserError::new("soundPack.openFolder", "Could not open the folder.").detail(error))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn read_sound_pack_file(app: AppHandle, id: String, file: String) -> Result<Response, UserError> {
    let bytes = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>, UserError> {
        let local = packs_dir(&app)?;
        let plugins = plugins_v3_dir(&app)?;
        let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins.join(PLUGINS_YML));
        read_pack_file_in(&local, &plugins, &disabled, &id, &file)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    Ok(Response::new(bytes))
}

#[cfg(test)]
#[path = "sound_packs_tests.rs"]
mod tests;
