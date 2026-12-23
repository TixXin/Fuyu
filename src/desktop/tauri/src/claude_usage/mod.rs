pub use fuyu_kernel::claude_usage::*;

use fuyu_kernel::claude_usage::{plan::PlanKeyState, relay::RelayKeyState};

use crate::user_error::UserError;

pub(crate) fn init() {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::init();
}

#[tauri::command]
pub async fn refresh_claude_usage() -> Result<Option<u64>, String> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::refresh_claude_usage().await
}

#[tauri::command]
pub async fn get_plan_usage(provider: String, refresh: bool) -> Result<AgentUsage, String> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::get_plan_usage(provider, refresh).await
}

#[tauri::command]
pub async fn get_antigravity_usage(refresh: bool) -> Result<AgentUsage, String> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::get_antigravity_usage(refresh).await
}

#[tauri::command]
pub async fn get_cursor_usage(refresh: bool) -> Result<AgentUsage, String> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::get_cursor_usage(refresh).await
}

#[tauri::command]
pub async fn get_hover_usage(provider: String, refresh: bool) -> Result<HoverUsage, String> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::get_hover_usage(provider, refresh).await
}

#[tauri::command]
pub async fn get_workbuddy_balance(refresh: bool) -> Option<WorkbuddyBalance> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::get_workbuddy_balance(refresh).await
}

#[tauri::command]
pub async fn set_plan_key(provider: String, key: String, platform: Option<String>) -> Result<bool, UserError> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::set_plan_key(provider, key, platform).await
}

#[tauri::command]
pub async fn has_plan_key(provider: String) -> Result<bool, UserError> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::has_plan_key(provider).await
}

#[tauri::command]
pub async fn get_plan_key(provider: String) -> Result<PlanKeyState, UserError> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::get_plan_key(provider).await
}

#[tauri::command]
pub async fn set_relay_key(provider: String, key: String, url: Option<String>, refresh_token: Option<String>) -> Result<bool, UserError> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::set_relay_key(provider, key, url, refresh_token).await
}

#[tauri::command]
pub async fn get_relay_key(provider: String) -> Result<RelayKeyState, UserError> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::get_relay_key(provider).await
}

#[tauri::command]
pub async fn has_plan_config_key(provider: String) -> Result<bool, UserError> {
    crate::shell_hooks::install();
    fuyu_kernel::claude_usage::has_plan_config_key(provider).await
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::claude_usage::refresh_claude_usage,
            crate::claude_usage::get_plan_usage,
            crate::claude_usage::get_antigravity_usage,
            crate::claude_usage::get_cursor_usage,
            crate::claude_usage::get_hover_usage,
            crate::claude_usage::get_workbuddy_balance,
            crate::claude_usage::set_plan_key,
            crate::claude_usage::has_plan_key,
            crate::claude_usage::get_plan_key,
            crate::claude_usage::has_plan_config_key,
            crate::claude_usage::set_relay_key,
            crate::claude_usage::get_relay_key,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
