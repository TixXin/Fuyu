use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{At, Fs, Kind};
use serde_json::Value;

use crate::memory::text_of;

const MOST_TITLE: usize = 120;

const EXTENSION_IDS: [&str; 2] = ["tixxin.fuyu", "tixxin.focusd-island"];

const EDITORS: &[(&str, &str, &str)] = &[
    ("code", "vscode", ".vscode"),
    ("code - insiders", "vscode-insiders", ".vscode-insiders"),
    ("cursor", "cursor", ".cursor"),
    ("windsurf", "windsurf", ".windsurf"),
    ("vscodium", "vscodium", ".vscode-oss"),
    ("trae", "trae", ".trae"),
    ("kiro", "kiro", ".kiro"),
    ("visual studio code", "vscode", ".vscode"),
    ("visual studio code - insiders", "vscode-insiders", ".vscode-insiders"),
];

pub fn editor_of_app(app: &str) -> Option<(&'static str, &'static str)> {
    EDITORS.iter().find(|(name, _, _)| *name == app).map(|&(_, scheme, folder)| (scheme, folder))
}

pub fn extension_among<'a>(folders: &[&'a str], obsolete: &Value) -> Option<&'static str> {
    EXTENSION_IDS.into_iter().find(|id| {
        let prefix = format!("{id}-");
        folders.iter().any(|name: &&'a str| {
            let version = name.to_lowercase();
            let version = version.strip_prefix(&prefix);
            version.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())) && obsolete[*name] != true
        })
    })
}

pub async fn installed_extension(fs: &dyn Fs, folder: &str) -> Option<&'static str> {
    let home = fs.known_dirs(Caller::default(), ()).await.ok()?.home?;
    let extensions = format!("{}/{folder}/extensions", home.replace('\\', "/").trim_end_matches('/'));
    let listing = fs.list(Caller::default(), At { path: extensions.clone() }).await.ok()?;
    let folders: Vec<&str> =
        listing.entries.iter().filter(|one| one.kind != Kind::File).map(|one| one.name.as_str()).collect();
    let obsolete = text_of(fs, &format!("{extensions}/.obsolete"))
        .await
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    extension_among(&folders, &obsolete)
}

pub fn focus_link(scheme: &str, extension: &str, pids: &[u32], title: &str) -> String {
    let pids = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let mut link = format!("{scheme}://{extension}/focus?pids={pids}");
    if !title.is_empty() {
        link.push_str("&title=");
        match title.char_indices().nth(MOST_TITLE) {
            Some((at, _)) => link.push_str(&percent_encode(&format!("{}…", title[..at].trim_end()))),
            None => link.push_str(&percent_encode(title)),
        }
    }
    link
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
