use fuyu_kernel::ssh_tunnel::{self as kernel, local_proxy::LocalProxy, TunnelHost};
pub(crate) use kernel::{remote_proxy, shutdown};
use tauri::{AppHandle, Manager};

use crate::user_error::UserError;

pub fn init(app: &AppHandle) -> Result<(), String> {
    let dir = crate::home_dir::fuyu_home(app.path()).map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    kernel::init(dir)
}

#[tauri::command]
pub async fn get_ssh_tunnels() -> Result<Vec<TunnelHost>, UserError> {
    kernel::get_ssh_tunnels()
}

#[tauri::command]
pub async fn set_ssh_tunnel(host: String, enabled: bool, remote_port: Option<u16>) -> Result<Vec<TunnelHost>, UserError> {
    kernel::set_ssh_tunnel(&host, enabled, remote_port)
}

#[tauri::command]
pub async fn get_ssh_tunnel_proxy() -> Result<Option<LocalProxy>, UserError> {
    Ok(kernel::get_ssh_tunnel_proxy())
}

#[tauri::command]
pub async fn check_ssh_tunnel_port(host: String, remote_port: u16) -> Result<bool, UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::check_ssh_tunnel_port(&host, remote_port))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::ssh_tunnel::get_ssh_tunnels,
            crate::ssh_tunnel::get_ssh_tunnel_proxy,
            crate::ssh_tunnel::set_ssh_tunnel,
            crate::ssh_tunnel::check_ssh_tunnel_port,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
