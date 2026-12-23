use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::system::download_mirrors::{self, Exhausted, Failure, FailureKind, Source};

const THEMES_URL: &str = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/themes.json";
const THEMES_API_URL: &str = "https://api.github.com/repos/TixXin/fuyu-plugins/contents/themes.json?ref=main";
const THEMES_SITE_URL: &str = "https://fuyu.tix.xin/lists/themes.json";
const RAW_CONTENT: &str = "application/vnd.github.raw+json";
const THEMES_VERSION: u32 = 1;
const MAX_THEMES_BYTES: u64 = 512 * 1024;
const MAX_PLUGIN_THEME_BYTES: u64 = 256 * 1024;
const MAX_THEMES: usize = 500;
const MAX_THEMES_PER_PLUGIN: usize = 16;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const SWITCH_AFTER: Duration = Duration::from_secs(3);
pub const PLUGINS_V3_DIR: &str = "plugins-v3";
const PACKAGES_DIR: &str = "packages";
pub const PLUGINS_YML: &str = "plugins.yml";

#[derive(Deserialize)]
struct ThemesFile {
    version: u32,
    #[serde(default)]
    themes: Vec<Value>,
}

pub const THEMES_COPY_FILE: &str = "theme-market-copy.json";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThemesCopy {
    version: u32,
    saved_at: i64,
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

pub fn scan_plugin_themes_in(plugins_root: &Path, disabled: &BTreeSet<String>) -> Vec<Value> {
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

pub fn theme_sources() -> Vec<Source> {
    vec![
        Source { name: download_mirrors::config::DIRECT, url: THEMES_URL.to_owned() },
        Source { name: "api.github.com", url: THEMES_API_URL.to_owned() },
        Source { name: download_mirrors::config::SITE, url: THEMES_SITE_URL.to_owned() },
    ]
}

pub async fn download_themes(user_agent: &str) -> Result<Result<Vec<Value>, Exhausted>, String> {
    let client = download_mirrors::client(user_agent, REQUEST_TIMEOUT)?;
    Ok(read_first(&client, theme_sources(), SWITCH_AFTER).await)
}

async fn read_first(client: &reqwest::Client, sources: Vec<Source>, switch_after: Duration) -> Result<Vec<Value>, Exhausted> {
    let found = download_mirrors::first_success_of(sources, |source| {
        let on_site = source.name == download_mirrors::config::SITE;
        let patience = if on_site { REQUEST_TIMEOUT } else { switch_after };
        let request = client.get(&source.url).header(reqwest::header::ACCEPT, RAW_CONTENT).timeout(patience);
        async move {
            match download_mirrors::read(request, MAX_THEMES_BYTES).await? {
                Some(bytes) => parse_themes(&String::from_utf8_lossy(&bytes)).map_err(|error| Failure::new(FailureKind::Invalid, error)),
                None if on_site => Err(Failure::new(FailureKind::Status, "answered 404 Not Found")),
                None => Ok(Vec::new()),
            }
        }
    })
    .await;
    found.map(|(themes, _)| themes)
}

pub fn parse_themes(text: &str) -> Result<Vec<Value>, String> {
    let file: ThemesFile = serde_json::from_str(text).map_err(|error| format!("themes.json is not valid: {error}"))?;
    if file.version != THEMES_VERSION {
        return Err(format!("themes.json has format {}; this Fuyu reads format {THEMES_VERSION}. Update Fuyu.", file.version));
    }
    Ok(usable_themes(file.themes))
}

fn usable_themes(themes: Vec<Value>) -> Vec<Value> {
    themes
        .into_iter()
        .filter(|theme| theme.get("id").is_some_and(is_theme_id) && theme.get("appearance").is_some_and(Value::is_object))
        .take(MAX_THEMES)
        .collect()
}

fn save_themes_copy(path: &Path, themes: &[Value], now: i64) {
    let copy = ThemesCopy { version: THEMES_VERSION, saved_at: now, themes: themes.to_vec() };
    let Ok(bytes) = serde_json::to_vec(&copy) else {
        return;
    };
    if let Err(error) = fuyu_base::fs_write::replace_file(path, &bytes) {
        eprintln!("Could not keep a copy of the theme list: {error}");
    }
}

fn read_themes_copy(path: &Path) -> Option<ThemesCopy> {
    if fs::metadata(path).ok()?.len() > MAX_THEMES_BYTES * 2 {
        return None;
    }
    let copy: ThemesCopy = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    (copy.version == THEMES_VERSION).then(|| ThemesCopy { themes: usable_themes(copy.themes), ..copy })
}

pub fn merge_themes(mut remote: Vec<Value>, local: Vec<Value>) -> Vec<Value> {
    let seen: BTreeSet<String> = remote.iter().filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_owned)).collect();
    for theme in local {
        if let Some(id) = theme.get("id").and_then(Value::as_str) {
            if !seen.contains(id) {
                remote.push(theme);
            }
        }
    }
    remote
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeMarket {
    pub themes: Vec<Value>,
    pub offline: bool,
    pub saved_at: Option<i64>,
}

pub fn market_with_plugin_themes(downloaded: Result<Vec<Value>, String>, local: Vec<Value>, copy: Option<&Path>, now: i64) -> Result<ThemeMarket, String> {
    let error = match downloaded {
        Ok(remote) => {
            if let Some(path) = copy.filter(|_| !remote.is_empty()) {
                save_themes_copy(path, &remote, now);
            }
            return Ok(ThemeMarket { themes: merge_themes(remote, local), offline: false, saved_at: None });
        }
        Err(error) => error,
    };
    match copy.and_then(read_themes_copy) {
        Some(copy) => Ok(ThemeMarket { themes: merge_themes(copy.themes, local), offline: true, saved_at: Some(copy.saved_at) }),
        None if local.is_empty() => Err(error),
        None => Ok(ThemeMarket { themes: local, offline: true, saved_at: None }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostAppearance {
    pub jellyfish_style: String,
    pub theme_mode: String,
    pub resolved_theme: String,
    pub accent_color: Option<String>,
    pub appearance_mode: String,
    pub island_form: String,
}

pub fn appearance_from_settings(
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
    let one_of = |key: &str, allowed: &[&'static str]| str_field(key).and_then(|value| allowed.iter().copied().find(|known| *known == value));
    let jellyfish_style = one_of("jellyfishStyle", &["vector", "flat", "sticker", "mono", "neon", "chunky", "fine"]).unwrap_or("vector");
    let theme_mode = one_of("themeMode", &["dark", "light", "system"]).unwrap_or("dark");
    let resolved_theme = match theme_mode {
        "light" => "light",
        "dark" => "dark",
        _ => if system_dark() { "dark" } else { "light" },
    };
    let appearance_mode = one_of("appearanceMode", &["classic", "liquidGlass"]).unwrap_or("classic");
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

#[cfg(test)]
mod copy_tests;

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

    fn answering(name: &'static str, reply: Option<&'static str>) -> Source {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/themes.json", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0; 4096];
            let _ = stream.read(&mut buffer);
            match reply {
                Some(reply) => stream.write_all(reply.as_bytes()).unwrap(),
                None => while stream.read(&mut buffer).is_ok_and(|count| count > 0) {},
            }
        });
        Source { name, url }
    }

    fn read_from(replies: [Option<&'static str>; 3]) -> Result<Vec<Value>, Exhausted> {
        let names = [download_mirrors::config::DIRECT, "api.github.com", download_mirrors::config::SITE];
        let sources = names.into_iter().zip(replies).map(|(name, reply)| answering(name, reply)).collect();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(read_first(&client, sources, Duration::from_millis(300)))
    }

    const FOUND: Option<&str> = Some("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{ \"version\": 1, \"themes\": [{ \"id\": \"site\", \"appearance\": {} }] }");
    const SIGN_IN_PAGE: Option<&str> = Some("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n<html>Sign in to this network</html>");
    const MISSING: Option<&str> = Some("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    const LIMITED: Option<&str> = Some("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");

    #[test]
    fn the_website_answers_when_github_is_silent_or_refuses() {
        assert_eq!(read_from([None, LIMITED, FOUND]).unwrap()[0]["id"], "site");
        assert_eq!(read_from([LIMITED, None, FOUND]).unwrap()[0]["id"], "site");
    }

    #[test]
    fn a_website_without_the_list_is_a_failure_and_not_an_empty_market() {
        assert_eq!(read_from([None, LIMITED, MISSING]).unwrap_err().tried(), "GitHub, api.github.com, fuyu.tix.xin");
        assert!(read_from([MISSING, LIMITED, FOUND]).unwrap().is_empty());
    }

    #[test]
    fn an_answer_that_is_not_the_theme_list_makes_the_next_address_answer() {
        assert_eq!(read_from([SIGN_IN_PAGE, LIMITED, FOUND]).unwrap()[0]["id"], "site");
    }

    #[test]
    fn themes_are_only_read_from_github_and_our_website() {
        let hosts: Vec<_> = theme_sources().iter().map(|source| download_mirrors::config::https_host(&source.url).unwrap()).collect();
        assert_eq!(hosts, ["raw.githubusercontent.com", "api.github.com", "fuyu.tix.xin"]);
    }

    #[test]
    fn a_newer_format_is_an_error() {
        assert!(parse_themes(r#"{ "version": 2, "themes": [] }"#).is_err());
        assert!(parse_themes("nope").is_err());
    }

    #[test]
    fn themes_from_plugins_show_without_a_connection_and_say_the_market_is_missing() {
        let theme = |id: &str| json!({ "id": id, "appearance": {} });
        let local = || vec![theme("acme.neon.cyber")];
        let answer = market_with_plugin_themes(Ok(vec![theme("focusd.black")]), local(), None, 0).unwrap();
        assert_eq!((answer.themes.len(), answer.offline), (2, false));
        assert_eq!(market_with_plugin_themes(Err("timed out".into()), local(), None, 0).unwrap(), ThemeMarket { themes: local(), offline: true, saved_at: None });
        assert_eq!(market_with_plugin_themes(Err("timed out".into()), Vec::new(), None, 0).unwrap_err(), "timed out");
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
