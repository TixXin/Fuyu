use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use plugin_base::host_service;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::system::download_mirrors;

const THEMES_URL: &str = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/themes.json";
const THEMES_VERSION: u32 = 1;
const MAX_THEMES_BYTES: u64 = 512 * 1024;
const MAX_PLUGIN_THEME_BYTES: u64 = 256 * 1024;
const MAX_THEMES: usize = 500;
const MAX_THEMES_PER_PLUGIN: usize = 16;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const PLUGINS_V3_DIR: &str = "plugins-v3";
const PACKAGES_DIR: &str = "packages";
const PLUGINS_YML: &str = "plugins.yml";

#[derive(Deserialize)]
struct ThemesFile {
    version: u32,
    #[serde(default)]
    themes: Vec<Value>,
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
    themes: Vec<PluginThemeEntry>,
}

#[derive(Deserialize)]
struct PluginThemeEntry {
    id: String,
    name: Value,
    #[serde(default)]
    description: Option<Value>,
    file: String,
}

fn is_theme_id(value: &Value) -> bool {
    value.as_str().is_some_and(is_valid_theme_id_str)
}

fn is_valid_theme_id_str(id: &str) -> bool {
    (3..=64).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-')
}

fn is_valid_asset_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-')
}

fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains('\0')
        && !path.starts_with('/')
        && !(path.len() >= 2 && path.as_bytes()[1] == b':' && path.as_bytes()[0].is_ascii_alphabetic())
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

fn normalize_localized(value: &Value) -> Option<Value> {
    if let Some(text) = value.as_str() {
        let trimmed = text.trim();
        return (!trimmed.is_empty()).then(|| json!({ "zh-CN": trimmed, "en": trimmed }));
    }
    let obj = value.as_object()?;
    let zh = obj.get("zh-CN").and_then(Value::as_str).map(str::trim).unwrap_or("");
    let en = obj.get("en").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if zh.is_empty() && en.is_empty() {
        return None;
    }
    Some(json!({ "zh-CN": if zh.is_empty() { en } else { zh }, "en": if en.is_empty() { zh } else { en } }))
}

fn plugin_slug_id(plugin_name: &str, theme_id: &str) -> String {
    let mut slug = String::new();
    for ch in plugin_name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if matches!(ch, '.' | '-') {
            slug.push(ch);
        } else if ch == '/' && !slug.is_empty() && !slug.ends_with('.') {
            slug.push('.');
        }
    }
    let combined = format!("{slug}.{theme_id}");
    combined.trim_matches(|c| c == '.' || c == '-').chars().take(64).collect()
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
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('@') {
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

pub(crate) fn scan_plugin_themes_in(plugins_root: &Path, disabled: &BTreeSet<String>) -> Vec<Value> {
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
        for theme in fuyu.themes.into_iter().take(MAX_THEMES_PER_PLUGIN) {
            if !is_valid_asset_id(&theme.id) || !is_safe_relative(&theme.file) || !theme.file.to_ascii_lowercase().ends_with(".json") {
                continue;
            }
            let Ok(file_path) = root.join(&theme.file).canonicalize() else {
                continue;
            };
            if !file_path.starts_with(&root) || !file_path.is_file() {
                continue;
            }
            let Ok(meta) = fs::metadata(&file_path) else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_PLUGIN_THEME_BYTES {
                continue;
            }
            let Ok(content) = fs::read_to_string(&file_path) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<Value>(content.trim_start_matches('\u{feff}')) else {
                continue;
            };
            let Some(appearance) = parsed.get("appearance").filter(|v| v.is_object()) else {
                continue;
            };
            let Some(name) = normalize_localized(&theme.name) else {
                continue;
            };
            let id = plugin_slug_id(plugin_name, &theme.id);
            if !is_valid_theme_id_str(&id) {
                continue;
            }
            let mut item = json!({
                "id": id,
                "name": name,
                "author": plugin_name,
                "plugin": plugin_name,
                "appearance": appearance,
            });
            if let Some(desc) = theme.description.as_ref().and_then(normalize_localized) {
                item["description"] = desc;
            }
            out.push(item);
        }
    }
    out
}

fn plugin_themes(app: &AppHandle) -> Vec<Value> {
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return Vec::new();
    };
    let plugins_root = home.join(PLUGINS_V3_DIR);
    let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins_root.join(PLUGINS_YML));
    scan_plugin_themes_in(&plugins_root, &disabled)
}

fn parse_themes(text: &str) -> Result<Vec<Value>, String> {
    let file: ThemesFile = serde_json::from_str(text).map_err(|error| format!("themes.json is not valid: {error}"))?;
    if file.version != THEMES_VERSION {
        return Err(format!("themes.json has format {}; this Fuyu reads format {THEMES_VERSION}. Update Fuyu.", file.version));
    }
    Ok(file
        .themes
        .into_iter()
        .filter(|theme| theme.get("id").is_some_and(is_theme_id) && theme.get("appearance").is_some_and(Value::is_object))
        .take(MAX_THEMES)
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostAppearance {
    pub(crate) jellyfish_style: String,
    pub(crate) theme_mode: String,
    pub(crate) resolved_theme: String,
    pub(crate) accent_color: Option<String>,
    pub(crate) appearance_mode: String,
    pub(crate) island_form: String,
}

#[cfg(windows)]
fn system_prefers_dark() -> bool {
    crate::win32::registry::read_u32(
        windows::Win32::System::Registry::HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .is_none_or(|value| value == 0)
}

#[cfg(target_os = "macos")]
fn system_prefers_dark() -> bool {
    std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .ok()
        .is_some_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim().eq_ignore_ascii_case("dark"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_prefers_dark() -> bool {
    true
}

pub(crate) fn appearance_from_settings(
    raw: Option<&str>,
    system_dark: impl FnOnce() -> bool,
    system_accent: impl FnOnce() -> Option<String>,
    is_macos: bool,
) -> HostAppearance {
    let map = raw
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    let str_field = |key: &str| map.get(key).and_then(Value::as_str);
    let jellyfish_style = match str_field("jellyfishStyle") {
        Some(style @ ("vector" | "flat" | "sticker" | "mono" | "neon" | "chunky" | "fine")) => style,
        _ => "vector",
    };
    let theme_mode = match str_field("themeMode") {
        Some(mode @ ("dark" | "light" | "system")) => mode,
        _ => "dark",
    };
    let resolved_theme = match theme_mode {
        "light" => "light",
        "dark" => "dark",
        _ => if system_dark() { "dark" } else { "light" },
    };
    let appearance_mode = match str_field("appearanceMode") {
        Some(mode @ ("classic" | "liquidGlass")) => mode,
        _ => "classic",
    };
    let island_form = match str_field("islandForm") {
        Some(form @ ("auto" | "top" | "pill" | "notch")) => form,
        _ if is_macos => "auto",
        _ => "top",
    };
    let accent_color = match str_field("accentMode") {
        Some("system") => system_accent(),
        Some("pick") => str_field("accentColor").map(str::trim).filter(|color| !color.is_empty()).map(str::to_owned),
        _ => None,
    };
    HostAppearance {
        jellyfish_style: jellyfish_style.to_owned(),
        theme_mode: theme_mode.to_owned(),
        resolved_theme: resolved_theme.to_owned(),
        accent_color,
        appearance_mode: appearance_mode.to_owned(),
        island_form: island_form.to_owned(),
    }
}

#[host_service("appearance.current")]
fn host_current_appearance() -> HostAppearance {
    let settings = crate::kernel::settings();
    appearance_from_settings(
        settings.text("fuyu-settings"),
        system_prefers_dark,
        crate::system::accent_color::get_windows_accent_color,
        cfg!(target_os = "macos"),
    )
}

#[tauri::command]
pub async fn get_theme_market(app: AppHandle) -> Result<Vec<Value>, String> {
    let local = plugin_themes(&app);
    let client = download_mirrors::client(concat!("Fuyu/", env!("CARGO_PKG_VERSION")), REQUEST_TIMEOUT)?;
    let downloaded = download_mirrors::first_success(THEMES_URL, |source| {
        let client = client.clone();
        async move { download_mirrors::fetch(&client, &source.url, MAX_THEMES_BYTES).await }
    })
    .await
    .map(|(bytes, _)| bytes);
    let mut remote = match downloaded {
        Ok(Some(bytes)) => parse_themes(&String::from_utf8_lossy(&bytes))?,
        Ok(None) => Vec::new(),
        Err(_) if !local.is_empty() => Vec::new(),
        Err(failed) => return Err(format!("Could not download {THEMES_URL}: {}", failed.summary())),
    };
    let seen: BTreeSet<String> = remote.iter().filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_owned)).collect();
    for theme in local {
        if let Some(id) = theme.get("id").and_then(Value::as_str) {
            if !seen.contains(id) {
                remote.push(theme);
            }
        }
    }
    Ok(remote)
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::theme_market::get_theme_market,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_themes_with_an_id_and_an_appearance() {
        let themes = parse_themes(
            r##"{ "version": 1, "themes": [
                { "id": "focusd.black", "appearance": { "islandBackgroundColor": "#000000" } },
                { "id": "Bad Id", "appearance": {} },
                { "id": "focusd.none" },
                { "id": "focusd.list", "appearance": [] }
            ] }"##,
        )
        .unwrap();
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0]["id"], "focusd.black");
    }

    #[test]
    fn a_newer_format_is_an_error() {
        assert!(parse_themes(r#"{ "version": 2, "themes": [] }"#).is_err());
        assert!(parse_themes("nope").is_err());
    }

    #[test]
    fn scans_enabled_plugin_themes_and_blocks_traversal() {
        let dir = std::env::temp_dir().join(format!("fuyu-theme-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let pkg = dir.join("packages").join("@acme").join("neon");
        fs::create_dir_all(pkg.join("themes")).unwrap();
        fs::write(
            pkg.join("themes").join("cyber.json"),
            r##"{ "app": "fuyu", "kind": "theme", "version": 1, "name": "Cyber", "appearance": { "islandBackgroundColor": "#101020" } }"##,
        )
        .unwrap();
        fs::write(
            pkg.join("package.json"),
            r#"{ "name": "@acme/neon", "fuyu": { "themes": [
                { "id": "cyber", "name": "Cyber", "file": "themes/cyber.json" },
                { "id": "escape", "name": "Escape", "file": "../secret.json" }
            ] } }"#,
        )
        .unwrap();
        let found = scan_plugin_themes_in(&dir, &BTreeSet::new());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["id"], "acme.neon.cyber");
        assert_eq!(found[0]["plugin"], "@acme/neon");
        let disabled = BTreeSet::from(["@acme/neon".to_string()]);
        assert!(scan_plugin_themes_in(&dir, &disabled).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_host_appearance_from_settings_without_the_island() {
        let defaults = appearance_from_settings(None, || false, || None, false);
        assert_eq!(defaults.jellyfish_style, "vector");
        assert_eq!(defaults.theme_mode, "dark");
        assert_eq!(defaults.resolved_theme, "dark");
        assert_eq!(defaults.island_form, "top");
        assert_eq!(defaults.accent_color, None);

        let custom = appearance_from_settings(
            Some(r##"{"jellyfishStyle":"neon","themeMode":"system","appearanceMode":"liquidGlass","islandForm":"notch","accentMode":"pick","accentColor":"#ff00aa"}"##),
            || false,
            || Some("#112233".into()),
            true,
        );
        assert_eq!(custom.jellyfish_style, "neon");
        assert_eq!(custom.resolved_theme, "light");
        assert_eq!(custom.appearance_mode, "liquidGlass");
        assert_eq!(custom.island_form, "notch");
        assert_eq!(custom.accent_color.as_deref(), Some("#ff00aa"));

        let system_accent = appearance_from_settings(
            Some(r#"{"themeMode":"system","accentMode":"system"}"#),
            || true,
            || Some("#336699".into()),
            true,
        );
        assert_eq!(system_accent.resolved_theme, "dark");
        assert_eq!(system_accent.island_form, "auto");
        assert_eq!(system_accent.accent_color.as_deref(), Some("#336699"));
    }
}
