use fuyu_kernel::agent_status::quota::{
    alerts::{QuotaWindowSub, ReminderTarget},
    runner::{self, QUOTA_RESET_SUBS_UPDATED_EVENT},
    runner_io,
};
pub(crate) use fuyu_kernel::agent_status::{
    quota::runner::{is_running, opens_on_body_click, reminder_action_label, settings_changed, start, stop, wake},
    tide,
};
pub(super) use fuyu_kernel::agent_status::{
    auto_hooks::provider_label,
    quota::runner_io::CC_CONNECT_PLUGIN,
    quota_prefs::{
        is_away, AgentPushChannel, AgentPushSettings, AgentSoundSettings, AGENT_PUSH_STORAGE_KEY, AGENT_SOUNDS_STORAGE_KEY,
    },
};
use tauri::{AppHandle, Emitter, Manager};

use crate::{kernel::reminders::ReminderAction, user_error::UserError};

const PUSH_GROUP: &str = "Fuyu";

pub(super) async fn send_bark(settings: &AgentPushSettings, title: String, body: String) -> Result<(), UserError> {
    crate::phone_push::send_bark_push(settings.server.clone(), title, body, PUSH_GROUP.to_owned()).await
}

pub(super) async fn send_cc_connect(host: String, project: String, key: String, text: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || runner_io::send_cc_connect(&host, project, key, text))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub(crate) fn handle_reminder_action(app: &AppHandle, id: &str, action: ReminderAction) {
    if let Some(target) = runner::take_reminder_target(id, action) {
        execute_reminder_target(app, target);
    }
}

fn execute_reminder_target(app: &AppHandle, target: ReminderTarget) {
    match target {
        ReminderTarget::Url(url) => {
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = tauri_plugin_opener::open_url(&url, None::<&str>) {
                    eprintln!("failed to open agent reset link: {error}");
                }
            });
        }
        ReminderTarget::AgentsPage => {
            let _ = crate::island::entry::open(app, crate::island::entry::Reveal::Show, "agent-notification-opened", "quota");
        }
        ReminderTarget::AgentConnectSettings => {
            if let Err(error) = crate::settings_window::open_section(app, "agentConnect") {
                eprintln!("failed to open agent connect settings: {error}");
            }
        }
    }
}

pub(crate) fn init(app: &AppHandle) {
    crate::shell_hooks::install();
    let Ok(fuyu_home) = crate::home_dir::fuyu_home(app.path()) else { return };
    let agent_dir = crate::home_dir::agent_home(app.path()).unwrap_or_else(|_| fuyu_home.clone());
    runner::init(fuyu_home, agent_dir);
    super::ensure_status_watch(app);
}

#[tauri::command]
pub async fn get_agent_tide(app: AppHandle) -> Result<tide::TideDay, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    Ok(runner::today_tide(&home))
}

#[tauri::command]
pub async fn get_quota_reset_subs(app: AppHandle) -> Result<Vec<QuotaWindowSub>, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    Ok(runner::window_subs(&home))
}

#[tauri::command]
pub async fn set_quota_reset_subs(
    app: AppHandle,
    subs: Vec<QuotaWindowSub>,
) -> Result<Vec<QuotaWindowSub>, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let normalized = runner::set_window_subs(&home, subs)?;
    let _ = app.emit(QUOTA_RESET_SUBS_UPDATED_EVENT, &normalized);
    Ok(normalized)
}
