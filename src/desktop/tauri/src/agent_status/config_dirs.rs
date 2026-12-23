use std::path::PathBuf;

use fuyu_kernel::agent_status::config_dirs;
use tauri::{AppHandle, Manager, WebviewWindow};

pub use fuyu_kernel::agent_status::config_dirs::AgentConfigDirEntry;

use crate::user_error::UserError;

type Entries = Result<Vec<AgentConfigDirEntry>, UserError>;

fn homes(app: &AppHandle) -> Result<(PathBuf, PathBuf), UserError> {
    let missing = |error: String| UserError::new("agentConfigDirs.save", "Could not locate Fuyu's data folder.").detail(error);
    let fuyu_home = crate::home_dir::fuyu_home(app.path()).map_err(|error| missing(error.to_string()))?;
    let agent_home = crate::home_dir::agent_home(app.path()).map_err(|error| missing(error.to_string()))?;
    Ok((fuyu_home, agent_home))
}

async fn off_the_main_thread(run: impl FnOnce() -> Entries + Send + 'static) -> Entries {
    tauri::async_runtime::spawn_blocking(run)
        .await
        .map_err(|error| UserError::new("internal", "The agent folders task stopped.").detail(error))?
}

#[tauri::command]
pub async fn get_agent_config_dirs(app: AppHandle) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    let fuyu_home = crate::home_dir::fuyu_home(app.path()).ok();
    off_the_main_thread(move || config_dirs::get_in(fuyu_home.as_deref())).await
}

#[tauri::command]
pub async fn set_agent_config_dir(
    app: AppHandle,
    window: WebviewWindow,
    provider: String,
    path: Option<String>,
) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    let (fuyu_home, agent_home) = homes(&app)?;
    off_the_main_thread(move || config_dirs::set_in(window.label(), &fuyu_home, &agent_home, provider, path)).await
}

#[tauri::command]
pub async fn reset_agent_config_dirs(app: AppHandle, window: WebviewWindow) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    let (fuyu_home, agent_home) = homes(&app)?;
    off_the_main_thread(move || config_dirs::reset_in(window.label(), &fuyu_home, &agent_home)).await
}
