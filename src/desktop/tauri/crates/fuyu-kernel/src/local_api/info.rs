use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalApiInfo {
    running: bool,
    url: String,
    config_path: String,
}

pub(super) fn of(status: super::LocalApiStatus) -> LocalApiInfo {
    LocalApiInfo { running: super::server::running_port().is_some(), url: status.url, config_path: status.config_path }
}
