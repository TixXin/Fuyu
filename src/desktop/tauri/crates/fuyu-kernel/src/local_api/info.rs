use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalApiInfo {
    running: bool,
    url: String,
    config_path: String,
    outdated_copy: Option<String>,
}

impl LocalApiInfo {
    pub(super) fn with_outdated_copy(self, copy: Option<PathBuf>) -> Self {
        Self { outdated_copy: copy.map(|path| path.display().to_string()), ..self }
    }
}

pub(super) fn of(status: super::LocalApiStatus) -> LocalApiInfo {
    LocalApiInfo { running: super::server::running_port().is_some(), url: status.url, config_path: status.config_path, outdated_copy: None }
}
