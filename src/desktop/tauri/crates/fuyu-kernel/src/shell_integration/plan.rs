use serde::{Deserialize, Serialize};

pub const PROG_ID: &str = "Fuyu.File.Open";
pub const PROG_ID_KEY: &str = r"Software\Classes\Fuyu.File.Open";
pub const MENU_KEY: &str = r"Software\Classes\*\shell\Fuyu";
pub const MAX_EXTENSIONS: usize = 128;
const MAX_EXTENSION_CHARS: usize = 16;
const MAX_LABEL_CHARS: usize = 64;
const DEFAULT_LABEL: &str = "Handle with Fuyu…";
const DANGEROUS: &[&str] = &[
    "exe", "com", "scr", "pif", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "cpl", "msi", "msp", "msc", "lnk", "url",
    "reg", "dll", "sys", "jar", "appx", "msix", "app", "command", "sh", "terminal", "workflow", "action", "pkg", "dmg",
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncRequest {
    pub enabled: bool,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub menu_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueRef {
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub key: String,
    pub name: String,
    pub data: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desired {
    pub writes: Vec<Write>,
    pub trees: Vec<String>,
    pub values: Vec<ValueRef>,
    pub extensions: Vec<String>,
}

pub fn is_dangerous(extension: &str) -> bool {
    DANGEROUS.contains(&extension.trim_start_matches('.').to_ascii_lowercase().as_str())
}

pub fn normalize_extensions(raw: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = raw
        .iter()
        .map(|item| item.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|item| {
            !item.is_empty()
                && item.chars().count() <= MAX_EXTENSION_CHARS
                && item.chars().next().is_some_and(|first| first.is_ascii_alphanumeric())
                && item.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
                && !is_dangerous(item)
        })
        .collect();
    kept.sort();
    kept.dedup();
    kept.truncate(MAX_EXTENSIONS);
    kept
}

pub fn menu_label(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control() && *ch != '&').take(MAX_LABEL_CHARS).collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        DEFAULT_LABEL.to_string()
    } else {
        cleaned.to_string()
    }
}

pub fn applies_to(extensions: &[String]) -> String {
    extensions.iter().map(|extension| format!("System.FileExtension:=\".{extension}\"")).collect::<Vec<_>>().join(" OR ")
}

fn write(key: &str, name: &str, data: &str) -> Write {
    Write { key: key.to_string(), name: name.to_string(), data: data.to_string() }
}

pub fn desired(exe: &str, request: &SyncRequest, can_join_open_with: &mut dyn FnMut(&str) -> bool) -> Result<Desired, String> {
    let extensions = if request.enabled { normalize_extensions(&request.extensions) } else { Vec::new() };
    if extensions.is_empty() {
        return Ok(Desired::default());
    }
    if exe.is_empty() || exe.contains('"') || exe.chars().any(char::is_control) {
        return Err("The program path cannot be written into the registry.".to_string());
    }
    let open = format!(r#""{exe}" --shell-open "%1""#);
    let menu = format!(r#""{exe}" --shell-open --context-menu "%1""#);
    let icon = format!(r#""{exe}",0"#);
    let mut writes = vec![
        write(PROG_ID_KEY, "", "Fuyu"),
        write(&format!(r"{PROG_ID_KEY}\DefaultIcon"), "", &icon),
        write(&format!(r"{PROG_ID_KEY}\shell\open"), "FriendlyAppName", "Fuyu"),
        write(&format!(r"{PROG_ID_KEY}\shell\open\command"), "", &open),
        write(MENU_KEY, "", &menu_label(&request.menu_label)),
        write(MENU_KEY, "Icon", &icon),
        write(MENU_KEY, "MultiSelectModel", "Player"),
        write(MENU_KEY, "AppliesTo", &applies_to(&extensions)),
        write(&format!(r"{MENU_KEY}\command"), "", &menu),
    ];
    let mut values = Vec::new();
    for extension in extensions.iter().filter(|extension| can_join_open_with(extension)) {
        let key = format!(r"Software\Classes\.{extension}\OpenWithProgids");
        writes.push(write(&key, PROG_ID, ""));
        values.push(ValueRef { key, name: PROG_ID.to_string() });
    }
    Ok(Desired { writes, trees: vec![PROG_ID_KEY.to_string(), MENU_KEY.to_string()], values, extensions })
}
