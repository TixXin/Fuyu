use std::path::PathBuf;

use plugin_base::{import_node_archive, official_download, ArchiveKind, DownloadError, ImportError, NodeDownload};
use serde::Serialize;
use tauri::{AppHandle, WebviewWindow};

use crate::user_error::UserError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NodeArchiveGuide {
    pub version: String,
    pub file_name: String,
    pub extension: &'static str,
    pub sha256: String,
    pub urls: Vec<String>,
}

fn guide_from(download: &NodeDownload) -> NodeArchiveGuide {
    let extension = match download.archive.kind {
        ArchiveKind::Zip => "zip",
        ArchiveKind::TarXz => "tar.xz",
    };
    NodeArchiveGuide {
        version: download.version.to_string(),
        file_name: download.archive.file.clone(),
        extension,
        sha256: download.archive.sha256.clone(),
        urls: download.sources.iter().map(|source| download.url(source)).collect(),
    }
}

fn map_import_error(error: ImportError) -> UserError {
    match error {
        ImportError::WrongVersion { expected, found } => {
            UserError::new("pluginsV3.nodeImportWrongVersion", "The Node.js archive version does not match.").arg("expected", expected).arg("found", found)
        }
        ImportError::WrongPlatform { expected, found } => {
            UserError::new("pluginsV3.nodeImportWrongPlatform", "The Node.js archive is for another system.").arg("expected", expected).arg("found", found)
        }
        ImportError::HashMismatch { expected, actual } => {
            UserError::new("pluginsV3.nodeImportHashMismatch", "The Node.js archive checksum did not match.")
                .arg("expected", expected)
                .arg("actual", actual)
        }
        ImportError::Broken(reason) => UserError::new("pluginsV3.nodeImportBroken", "The Node.js archive is damaged or unreadable.").detail(reason),
        ImportError::Disk { action, path, error } => {
            UserError::new("pluginsV3.nodeImportDisk", "Could not write the plugin runtime to disk.")
                .arg("path", path.display().to_string())
                .detail(format!("{action}: {error}"))
        }
        ImportError::Unsupported { os, arch } => {
            UserError::new("pluginsV3.nodeImportUnsupported", "No official Node.js archive is available for this system.")
                .arg("os", os)
                .arg("arch", arch)
        }
    }
}

fn require_settings_window(label: &str) -> Result<(), UserError> {
    if label == crate::settings_window::WINDOW_LABEL {
        Ok(())
    } else {
        Err(UserError::new("internal", "Only the settings window can import the plugin runtime.").detail(format!("window={label}")))
    }
}

#[tauri::command]
pub(crate) fn get_plugin_host_node_archive() -> Result<NodeArchiveGuide, UserError> {
    let download = official_download(None).map_err(|error| match error {
        DownloadError::Unsupported { os, arch } => map_import_error(ImportError::Unsupported { os, arch }),
        other => UserError::new("internal", "Could not read Node.js archive metadata.").detail(other),
    })?;
    Ok(guide_from(&download))
}

#[tauri::command]
pub(crate) async fn import_plugin_host_node(app: AppHandle, window: WebviewWindow, path: String) -> Result<bool, UserError> {
    require_settings_window(window.label())?;
    let trimmed = path.trim().to_owned();
    if trimmed.is_empty() {
        return Err(UserError::new("pluginsV3.nodeImportBroken", "No archive path was provided."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::home_dir::fuyu_home(tauri::Manager::path(&app)).map_err(|error| {
            UserError::new("pluginsV3.nodeImportDisk", "Could not locate Fuyu's data folder.").arg("path", ".fuyu").detail(error)
        })?;
        let download = official_download(None).map_err(|error| match error {
            DownloadError::Unsupported { os, arch } => map_import_error(ImportError::Unsupported { os, arch }),
            other => UserError::new("internal", "Could not read Node.js archive metadata.").detail(other),
        })?;
        import_node_archive(&home, &PathBuf::from(&trimmed), &download).map_err(map_import_error)?;
        Ok(super::node_status::gate().retry())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[cfg(test)]
mod tests {
    use super::{guide_from, map_import_error, require_settings_window};
    use plugin_base::{official_download, ImportError};
    use std::path::PathBuf;

    #[test]
    fn builds_guide_with_all_mirror_urls_and_sha256() {
        let download = official_download(None).unwrap();
        let guide = guide_from(&download);
        assert_eq!(guide.version, download.version.to_string());
        assert_eq!(guide.file_name, download.archive.file);
        assert_eq!(guide.sha256, download.archive.sha256);
        assert_eq!(guide.urls.len(), 3);
        assert!(guide.urls.iter().all(|url| url.ends_with(&guide.file_name)));
    }

    #[test]
    fn maps_all_import_errors_to_expected_user_error_codes() {
        assert_eq!(
            map_import_error(ImportError::WrongVersion { expected: "26.13.1".into(), found: "22.15.0".into() }).code(),
            "pluginsV3.nodeImportWrongVersion"
        );
        assert_eq!(
            map_import_error(ImportError::WrongPlatform { expected: "win-x64".into(), found: "darwin-arm64".into() }).code(),
            "pluginsV3.nodeImportWrongPlatform"
        );
        assert_eq!(
            map_import_error(ImportError::HashMismatch { expected: "a".repeat(64), actual: "b".repeat(64) }).code(),
            "pluginsV3.nodeImportHashMismatch"
        );
        assert_eq!(map_import_error(ImportError::Broken("bad".into())).code(), "pluginsV3.nodeImportBroken");
        assert_eq!(
            map_import_error(ImportError::Disk { action: "write", path: PathBuf::from("runtime"), error: "denied".into() }).code(),
            "pluginsV3.nodeImportDisk"
        );
        assert_eq!(
            map_import_error(ImportError::Unsupported { os: "linux".into(), arch: "x86_64".into() }).code(),
            "pluginsV3.nodeImportUnsupported"
        );
    }

    #[test]
    fn allows_only_settings_window_to_import_node() {
        assert!(require_settings_window(crate::settings_window::WINDOW_LABEL).is_ok());
        assert!(require_settings_window("plugin-window-1").is_err());
        assert!(require_settings_window("main").is_err());
    }
}
