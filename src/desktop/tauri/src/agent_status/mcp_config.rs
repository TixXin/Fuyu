use tauri::AppHandle;

#[allow(unused_imports)]
pub use fuyu_kernel::agent_status::mcp_config::{McpClient, McpClientState, McpSetup, McpState};

#[tauri::command]
pub async fn get_mcp_setup(app: AppHandle) -> Result<McpSetup, String> {
    let fuyu_home = crate::home_dir::fuyu_home(tauri::Manager::path(&app)).ok();
    fuyu_kernel::agent_status::mcp_config::get_setup_in(fuyu_home.as_deref())
}

#[tauri::command]
pub async fn install_mcp_client(app: AppHandle, client: McpClient) -> Result<McpSetup, String> {
    let fuyu_home = crate::home_dir::fuyu_home(tauri::Manager::path(&app)).ok();
    fuyu_kernel::agent_status::mcp_config::install_client_in(fuyu_home.as_deref(), client)
}

#[tauri::command]
pub async fn uninstall_mcp_client(app: AppHandle, client: McpClient) -> Result<McpSetup, String> {
    let fuyu_home = crate::home_dir::fuyu_home(tauri::Manager::path(&app)).ok();
    fuyu_kernel::agent_status::mcp_config::uninstall_client_in(fuyu_home.as_deref(), client)
}
