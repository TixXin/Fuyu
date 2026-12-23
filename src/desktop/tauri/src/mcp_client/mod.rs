mod host;

use std::sync::{Mutex, OnceLock, PoisonError};

pub use fuyu_kernel::mcp_client::{McpAuditEntry, McpImportResult, McpServerInput, McpServerView};
use fuyu_kernel::mcp_client::{
    import, Store, SystemVault, FILE_NAME, HOST_CHANGED_EVENT, VAULT_SERVICE,
};
use serde_json::json;
use tauri::WebviewWindow;

use crate::user_error::UserError;

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn store_path() -> std::path::PathBuf {
    crate::home_dir::current()
        .map(|home| home.join(FILE_NAME))
        .unwrap_or_else(|| std::env::temp_dir().join(FILE_NAME))
}

pub(crate) fn with_store<T>(read: impl FnOnce(&mut Store) -> T) -> T {
    let mut store = STORE
        .get_or_init(|| Mutex::new(Store::load_with_service(store_path(), crate::dev_lane::service(VAULT_SERVICE))))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    store.read_if_unread();
    read(&mut store)
}

fn require_settings(window: &WebviewWindow) -> Result<(), UserError> {
    if window.label() == crate::settings_window::WINDOW_LABEL {
        Ok(())
    } else {
        Err(UserError::new("mcp.window", "Only the settings window can change MCP servers."))
    }
}

fn changed() {
    crate::plugin_kernel::emit_to_host(HOST_CHANGED_EVENT, json!({}));
}

#[tauri::command]
pub fn get_mcp_servers(window: WebviewWindow) -> Result<Vec<McpServerView>, UserError> {
    require_settings(&window)?;
    Ok(with_store(|store| store.views()))
}

#[tauri::command]
pub async fn save_mcp_server(window: WebviewWindow, server: McpServerInput) -> Result<Vec<McpServerView>, UserError> {
    require_settings(&window)?;
    let views = with_store(|store| store.save_server(&SystemVault, server, None).map(|_| store.views()))?;
    changed();
    Ok(views)
}

#[tauri::command]
pub async fn delete_mcp_server(window: WebviewWindow, id: String) -> Result<Vec<McpServerView>, UserError> {
    require_settings(&window)?;
    let views = with_store(|store| store.delete_server(&SystemVault, &id).map(|_| store.views()))?;
    changed();
    Ok(views)
}

#[tauri::command]
pub async fn import_mcp_servers(window: WebviewWindow) -> Result<McpImportResult, UserError> {
    require_settings(&window)?;
    let home = crate::home_dir::real_home().ok_or_else(|| UserError::new("mcp.home", "Could not find the home folder."))?;
    let codex_home = std::env::var_os("CODEX_HOME").map(std::path::PathBuf::from).filter(|path| path.is_absolute());
    let read_env = |name: &str| std::env::var(name).ok();
    let (candidates, skipped, sources) = import::collect(&home, codex_home, &read_env);
    let result = with_store(|store| import::apply(store, &SystemVault, candidates, skipped, sources))?;
    if !result.added.is_empty() {
        changed();
    }
    Ok(result)
}

#[tauri::command]
pub async fn set_mcp_server_grant(
    window: WebviewWindow,
    plugin_id: String,
    server_id: String,
    granted: bool,
) -> Result<Vec<McpServerView>, UserError> {
    require_settings(&window)?;
    let views = with_store(|store| store.set_grant(plugin_id.trim(), &server_id, granted).map(|_| store.views()))?;
    changed();
    Ok(views)
}

#[tauri::command]
pub async fn revoke_mcp_server_grants(window: WebviewWindow, plugin_id: String) -> Result<Vec<McpServerView>, UserError> {
    require_settings(&window)?;
    let (cleared, views) = with_store(|store| store.clear_grants(plugin_id.trim()).map(|cleared| (cleared, store.views())))?;
    if cleared {
        changed();
    }
    Ok(views)
}

#[tauri::command]
pub fn get_mcp_audit(window: WebviewWindow, plugin_id: Option<String>) -> Result<Vec<McpAuditEntry>, UserError> {
    require_settings(&window)?;
    Ok(with_store(|store| store.audit(plugin_id.as_deref())))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::mcp_client::get_mcp_servers,
            crate::mcp_client::save_mcp_server,
            crate::mcp_client::delete_mcp_server,
            crate::mcp_client::import_mcp_servers,
            crate::mcp_client::set_mcp_server_grant,
            crate::mcp_client::revoke_mcp_server_grants,
            crate::mcp_client::get_mcp_audit,
        ] $($rest)*)
    };
}

pub(crate) use tauri_commands;
