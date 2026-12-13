use fuyu_base::user_error::UserError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use super::{snippets::ClipboardSnippet, ClipboardHistoryItem};

pub const APP: &str = "fuyu-clipboard";
pub const LEGACY_APPS: [&str; 1] = ["fly-island-clipboard"];
pub const VERSION: u32 = 1;
pub const MAX_IMPORT_BYTES: usize = 512 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedEntry {
    #[serde(flatten)]
    pub item: ClipboardHistoryItem,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_png: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFile {
    pub app: String,
    pub version: u32,
    pub exported_at: i64,
    pub items: Vec<ExportedEntry>,
    #[serde(default)]
    pub snippets: Vec<ClipboardSnippet>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub items: usize,
    pub snippets: usize,
}

pub fn free_path(dir: &std::path::Path, stamp: &str) -> PathBuf {
    let base = format!("{APP}-{stamp}");
    (1..)
        .map(|n| dir.join(if n == 1 { format!("{base}.json") } else { format!("{base} ({n}).json") }))
        .find(|path| !path.exists())
        .unwrap_or_else(|| dir.join(format!("{base}.json")))
}

pub fn parse_export(content: &str) -> Result<ExportFile, UserError> {
    let file: ExportFile = serde_json::from_str(content)
        .map_err(|_| UserError::new("clipboard.notExport", "This is not a clipboard file exported from Fuyu."))?;
    let known = file.app == APP || LEGACY_APPS.contains(&file.app.as_str());
    if !known || file.version > VERSION {
        return Err(UserError::new(
            "clipboard.newerExport",
            "This is not a clipboard file exported from Fuyu, or it comes from a newer version.",
        ));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::{free_path, parse_export};

    #[test]
    fn export_names_do_not_overwrite() {
        let dir = std::env::temp_dir().join(format!("fuyu-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let first = free_path(&dir, "2026-11-09-1430");
        assert!(first.ends_with("fuyu-clipboard-2026-11-09-1430.json"));
        std::fs::write(&first, "{}").expect("write");
        assert!(free_path(&dir, "2026-11-09-1430").ends_with("fuyu-clipboard-2026-11-09-1430 (2).json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn file(app: &str, version: u32) -> String {
        format!(r#"{{"app":"{app}","version":{version},"exportedAt":0,"items":[]}}"#)
    }

    #[test]
    fn imports_new_and_legacy_files() {
        assert!(parse_export(&file("fuyu-clipboard", 1)).is_ok());
        assert!(parse_export(&file("fly-island-clipboard", 1)).is_ok());
    }

    #[test]
    fn rejects_unknown_apps_and_newer_versions() {
        assert_eq!(parse_export(&file("other-clipboard", 1)).err().map(|e| e.code()), Some("clipboard.newerExport"));
        assert_eq!(parse_export(&file("fuyu-clipboard", 2)).err().map(|e| e.code()), Some("clipboard.newerExport"));
        assert_eq!(parse_export("not json").err().map(|e| e.code()), Some("clipboard.notExport"));
    }
}
