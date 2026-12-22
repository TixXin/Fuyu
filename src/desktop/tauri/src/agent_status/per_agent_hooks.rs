use std::path::PathBuf;

use tauri::{AppHandle, Manager};

pub use fuyu_kernel::agent_status::per_agent_hooks::AgentHooksBatchResult;
pub(crate) use fuyu_kernel::agent_status::per_agent_hooks::{install_in_with_mode, uninstall_in};

use fuyu_kernel::agent_status::hook_turn;

use crate::{system::windows_home_dir, user_error::UserError};

fn agent_dir(app: &AppHandle) -> Result<PathBuf, String> {
    crate::home_dir::agent_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))
}

#[tauri::command]
pub async fn install_agent_hooks(
    app: AppHandle,
    providers: Vec<String>,
    automatic: Option<bool>,
) -> Result<AgentHooksBatchResult, UserError> {
    let automatic = automatic.unwrap_or(false);
    let allow_auto = super::may_auto_change_hooks();
    if automatic && !allow_auto {
        return Ok(AgentHooksBatchResult { results: Vec::new(), dsh_bridge: None });
    }
    let app_dir = agent_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        install_in_with_mode(&app_dir, &windows_home_dir()?, &providers, automatic, allow_auto)
    })
    .await
    .map_err(|error| format!("Failed to join the agent hooks task: {error}"))?
    .map_err(hook_turn::user_error)
}

#[tauri::command]
pub async fn uninstall_agent_hooks(app: AppHandle, provider: String) -> Result<(), UserError> {
    crate::dev_lane::refuse_in_preview("remove the agents' hooks")?;
    let app_dir = agent_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || uninstall_in(&app_dir, &windows_home_dir()?, &provider))
        .await
        .map_err(|error| format!("Failed to join the agent hooks task: {error}"))?
        .map_err(hook_turn::user_error)
}
