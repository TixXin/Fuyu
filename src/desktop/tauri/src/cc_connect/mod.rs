pub(crate) mod local;
#[allow(unused_imports)]
pub(crate) mod locate {
    pub(crate) use fuyu_kernel::cc_connect::locate::*;
}
pub(crate) mod remote;
pub(crate) mod remote_feishu;

use fuyu_kernel::cc_connect::{agents, bots, join_error};
pub(crate) use fuyu_kernel::cc_connect::find_command;
use tauri::{AppHandle, Manager};

use crate::user_error::UserError;

pub fn init(app: &AppHandle) -> Result<(), String> {
    let dir = crate::home_dir::fuyu_home(app.path()).map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    fuyu_kernel::cc_connect::init(dir);
    Ok(())
}

#[tauri::command]
pub async fn check_cc_connect_bot(platform: String, token: String) -> Result<bots::BotCheck, UserError> {
    bots::check(&platform, &token).await
}

#[tauri::command]
pub async fn detect_cc_connect_agents(host: Option<String>) -> Result<Vec<agents::FoundAgent>, UserError> {
    match host {
        None => tauri::async_runtime::spawn_blocking(agents::find_local).await.map_err(join_error),
        Some(host) => tauri::async_runtime::spawn_blocking(move || fuyu_kernel::cc_connect::remote::detect_agents(&host))
            .await
            .map_err(join_error)?,
    }
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::cc_connect::local::get_cc_connect_status,
            crate::cc_connect::local::send_cc_connect_message,
            crate::cc_connect::local::install_cc_connect,
            crate::cc_connect::check_cc_connect_bot,
            crate::cc_connect::detect_cc_connect_agents,
            crate::cc_connect::local::add_cc_connect_project,
            crate::cc_connect::local::get_cc_connect_feishu_setup,
            crate::cc_connect::local::cancel_cc_connect_feishu_setup,
            crate::cc_connect::remote::get_cc_connect_remote_status,
            crate::cc_connect::remote::send_cc_connect_remote_message,
            crate::cc_connect::remote::install_cc_connect_remote,
            crate::cc_connect::remote::add_cc_connect_remote_project,
            crate::cc_connect::remote::restart_cc_connect_remote,
            crate::cc_connect::remote_feishu::start_cc_connect_remote_feishu_setup,
            crate::cc_connect::remote_feishu::get_cc_connect_remote_feishu_setup,
            crate::cc_connect::remote_feishu::cancel_cc_connect_remote_feishu_setup,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
