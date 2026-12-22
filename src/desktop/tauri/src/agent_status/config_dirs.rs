use tauri::{AppHandle, Manager, WebviewWindow};

pub use fuyu_kernel::agent_status::config_dirs::AgentConfigDirEntry;

use crate::user_error::UserError;

fn agent_home(app: &AppHandle) -> Result<std::path::PathBuf, UserError> {
    crate::home_dir::agent_home(app.path())
        .map_err(|error| UserError::new("agentConfigDirs.save", "Could not locate Fuyu's data folder.").detail(error))
}

#[tauri::command]
pub fn get_agent_config_dirs(app: AppHandle) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    let fuyu_home = crate::home_dir::fuyu_home(app.path()).ok();
    fuyu_kernel::agent_status::config_dirs::get_in(fuyu_home.as_deref())
}

#[tauri::command]
pub fn set_agent_config_dir(
    app: AppHandle,
    window: WebviewWindow,
    provider: String,
    path: Option<String>,
) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    let fuyu_home = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| UserError::new("agentConfigDirs.save", "Could not locate Fuyu's data folder.").detail(error))?;
    fuyu_kernel::agent_status::config_dirs::set_in(window.label(), &fuyu_home, &agent_home(&app)?, provider, path)
}

#[tauri::command]
pub fn reset_agent_config_dirs(app: AppHandle, window: WebviewWindow) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    let fuyu_home = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| UserError::new("agentConfigDirs.save", "Could not locate Fuyu's data folder.").detail(error))?;
    fuyu_kernel::agent_status::config_dirs::reset_in(window.label(), &fuyu_home, &agent_home(&app)?)
}
