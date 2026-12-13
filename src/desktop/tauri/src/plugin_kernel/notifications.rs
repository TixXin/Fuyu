use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, OnceLock, PoisonError},
};

use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::{
    plugin_id_list::PluginIdList,
    system_control_grants::{unix_millis, valid_plugin_id},
};

pub(crate) const ACTION_EVENT: &str = "notifications.action";
pub(crate) const MUTES_FILE_NAME: &str = "notification-plugin-mutes.json";
pub(crate) const MUTES_CHANGED_EVENT: &str = "notification-plugin-mutes-changed";
pub(crate) const TAG_PREFIX: &str = "fuyu-plugin-";
#[cfg(windows)]
pub(crate) const GROUP: &str = "plugins";
pub(crate) const MAX_ACTIONS: usize = 3;
const REMINDERS_OWNER: &str = "@reminders";
const MAX_ID: usize = 64;
const MAX_TITLE: usize = 200;
const MAX_BODY: usize = 1000;
const MAX_ACTION_TITLE: usize = 40;
const KEPT_TAGS: usize = 256;
pub(crate) const RATE_LIMIT_MAX: usize = 20;
const RATE_LIMIT_WINDOW_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct NotificationButton {
    pub(crate) id: String,
    pub(crate) title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostNotificationPermissions {
    granted: bool,
    os_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostNotificationShown {
    id: String,
    shown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostNotificationClosed {
    closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Toast {
    pub(crate) tag: String,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) actions: Vec<NotificationButton>,
    pub(crate) silent: bool,
}

pub(crate) fn tag_of(plugin_id: &str, id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in plugin_id.bytes().chain([0]).chain(id.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{TAG_PREFIX}{hash:016x}")
}

pub(crate) fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= MAX_ID
        && chars.next().is_some_and(|first| first.is_ascii_alphanumeric())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | ':' | '-'))
}

pub(crate) fn check_toast(id: &str, title: &str, body: &str, actions: &[NotificationButton]) -> Result<(), &'static str> {
    if !valid_id(id) {
        return Err("The notification id must be 1-64 letters, digits, '.', '_', ':' or '-'.");
    }
    if title.trim().is_empty() || title.chars().count() > MAX_TITLE {
        return Err("The notification title must be 1-200 characters.");
    }
    if body.chars().count() > MAX_BODY {
        return Err("The notification body is longer than 1000 characters.");
    }
    if actions.len() > MAX_ACTIONS {
        return Err("A notification takes at most 3 actions.");
    }
    for (index, action) in actions.iter().enumerate() {
        if !valid_id(&action.id) || actions[..index].iter().any(|other| other.id == action.id) {
            return Err("Each action needs its own id of 1-64 letters, digits, '.', '_', ':' or '-'.");
        }
        if action.title.trim().is_empty() || action.title.chars().count() > MAX_ACTION_TITLE {
            return Err("Each action title must be 1-40 characters.");
        }
    }
    Ok(())
}

#[cfg(any(windows, test))]
pub(crate) fn toast_xml(toast: &Toast) -> String {
    use crate::system::update_notifications::escape_xml;
    let body = if toast.body.is_empty() { String::new() } else { format!("<text>{}</text>", escape_xml(&toast.body)) };
    let actions = if toast.actions.is_empty() {
        String::new()
    } else {
        let buttons: String = toast
            .actions
            .iter()
            .map(|action| {
                format!(
                    "<action content=\"{}\" arguments=\"action:{}\" activationType=\"foreground\"/>",
                    escape_xml(&action.title),
                    escape_xml(&action.id)
                )
            })
            .collect();
        format!("<actions>{buttons}</actions>")
    };
    let audio = if toast.silent { "<audio silent=\"true\"/>" } else { "" };
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text>{body}</binding></visual>{actions}{audio}</toast>",
        escape_xml(&toast.title)
    )
}

#[cfg(any(windows, test))]
pub(crate) fn action_of_arguments(arguments: &str) -> Option<String> {
    arguments.strip_prefix("action:").filter(|id| valid_id(id)).map(str::to_owned)
}

#[derive(Debug, Default)]
pub(crate) struct ShownTags {
    tags: VecDeque<(String, String, String)>,
}

impl ShownTags {
    pub(crate) fn remember(&mut self, tag: &str, plugin_id: &str, id: &str) {
        self.forget(tag);
        if self.tags.len() >= KEPT_TAGS {
            self.tags.pop_front();
        }
        self.tags.push_back((tag.to_owned(), plugin_id.to_owned(), id.to_owned()));
    }

    pub(crate) fn lookup(&self, tag: &str) -> Option<(String, String)> {
        self.tags.iter().find(|(kept, _, _)| kept == tag).map(|(_, plugin, id)| (plugin.clone(), id.clone()))
    }

    pub(crate) fn forget(&mut self, tag: &str) {
        self.tags.retain(|(kept, _, _)| kept != tag);
    }
}

#[derive(Debug, Default)]
pub(crate) struct ShowRates {
    calls: BTreeMap<String, VecDeque<i64>>,
}

impl ShowRates {
    pub(crate) fn allow(&mut self, plugin_id: &str, now_ms: i64) -> bool {
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry(plugin_id.to_owned()).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= RATE_LIMIT_MAX {
            return false;
        }
        window.push_back(now_ms);
        true
    }
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static MUTES: OnceLock<Mutex<PluginIdList>> = OnceLock::new();
static SHOWN: Mutex<ShownTags> = Mutex::new(ShownTags { tags: VecDeque::new() });
static RATES: Mutex<ShowRates> = Mutex::new(ShowRates { calls: BTreeMap::new() });

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = mutes();
    #[cfg(target_os = "macos")]
    crate::macos::notifications::install_plugin_handler(TAG_PREFIX, |tag, action| activated(&tag, action));
}

fn mutes() -> &'static Mutex<PluginIdList> {
    MUTES.get_or_init(|| {
        let path = APP
            .get()
            .and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
            .map(|home| home.join(MUTES_FILE_NAME))
            .unwrap_or_else(|| std::env::temp_dir().join(MUTES_FILE_NAME));
        Mutex::new(PluginIdList::load(path))
    })
}

pub(super) fn is_muted(plugin_id: &str) -> bool {
    mutes().lock().unwrap_or_else(PoisonError::into_inner).contains(plugin_id)
}

pub(crate) fn activated(tag: &str, action: Option<String>) {
    let found = SHOWN.lock().unwrap_or_else(PoisonError::into_inner).lookup(tag);
    if let Some((plugin_id, id)) = found {
        if plugin_id == REMINDERS_OWNER {
            crate::kernel::shell::toast_clicked(&id, action.as_deref());
            return;
        }
        super::emit_to_host(ACTION_EVENT, serde_json::json!({ "pluginId": plugin_id, "id": id, "action": action, "at": unix_millis() }));
    }
}

pub(super) fn within_rate(plugin_id: &str) -> bool {
    RATES.lock().unwrap_or_else(PoisonError::into_inner).allow(plugin_id, unix_millis())
}

pub(crate) fn show_reminder(id: &str, title: &str, body: &str, actions: Vec<NotificationButton>) -> Result<bool, String> {
    let tag = tag_of(REMINDERS_OWNER, id);
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).remember(&tag, REMINDERS_OWNER, id);
    let cut = |text: &str, most: usize| text.chars().take(most).collect();
    native_show(&Toast { tag, title: cut(title, MAX_TITLE), body: cut(body, MAX_BODY), actions, silent: false })
}

pub(crate) fn close_reminder(id: &str) {
    let tag = tag_of(REMINDERS_OWNER, id);
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).forget(&tag);
    native_close(&tag);
}

pub(super) fn require_plugin_id(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if valid_plugin_id(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("forbidden", "A valid plugin id is required."))
    }
}

#[cfg(windows)]
fn app_id() -> Option<String> {
    APP.get().map(|app| app.config().identifier.clone())
}

#[cfg(windows)]
fn native_show(toast: &Toast) -> Result<bool, String> {
    let app_id = app_id().ok_or("Fuyu is still starting.")?;
    super::notifications_toast::show(&app_id, toast).map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
fn native_show(toast: &Toast) -> Result<bool, String> {
    let actions: Vec<(String, String)> = toast.actions.iter().map(|action| (action.id.clone(), action.title.clone())).collect();
    Ok(crate::macos::notifications::show_plugin(&toast.tag, &toast.title, &toast.body, &actions, toast.silent))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn native_show(_toast: &Toast) -> Result<bool, String> {
    Ok(false)
}

#[cfg(windows)]
fn native_close(tag: &str) -> bool {
    app_id().is_some_and(|app_id| super::notifications_toast::close(&app_id, tag).unwrap_or(false))
}

#[cfg(target_os = "macos")]
fn native_close(tag: &str) -> bool {
    crate::macos::notifications::remove(tag)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn native_close(_tag: &str) -> bool {
    false
}

#[cfg(windows)]
fn native_os_ready() -> bool {
    app_id().is_some_and(|app_id| super::notifications_toast::os_ready(&app_id))
}

#[cfg(target_os = "macos")]
fn native_os_ready() -> bool {
    crate::macos::notifications::authorized()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn native_os_ready() -> bool {
    false
}

pub(crate) fn allowed_by_system() -> bool {
    native_os_ready()
}

#[cfg(target_os = "macos")]
pub(crate) fn ask_the_system() -> Result<bool, String> {
    if crate::macos::notifications::ask_for_access() {
        return Ok(true);
    }
    open_system_page("x-apple.systempreferences:com.apple.Notifications-Settings.extension")
}

#[cfg(windows)]
pub(crate) fn ask_the_system() -> Result<bool, String> {
    if native_os_ready() {
        return Ok(true);
    }
    open_system_page("ms-settings:notifications")
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn ask_the_system() -> Result<bool, String> {
    Ok(false)
}

#[cfg(any(windows, target_os = "macos"))]
fn open_system_page(page: &str) -> Result<bool, String> {
    tauri_plugin_opener::open_url(page, None::<&str>).map(|()| false).map_err(|error| error.to_string())
}

fn emit_mutes_changed(app: &AppHandle, ids: &[String]) {
    let _ = app.emit(MUTES_CHANGED_EVENT, ids);
}

fn authorize_window(label: &str) -> Result<(), String> {
    if label == crate::settings_window::WINDOW_LABEL || label == crate::island::WINDOW_LABEL {
        Ok(())
    } else {
        Err("This window is not allowed to manage plugin notifications.".to_owned())
    }
}

#[tauri::command]
pub fn get_plugin_notification_mutes(window: WebviewWindow) -> Result<Vec<String>, String> {
    authorize_window(window.label())?;
    Ok(mutes().lock().unwrap_or_else(PoisonError::into_inner).ids())
}

#[tauri::command]
pub fn set_plugin_notifications_enabled(app: AppHandle, window: WebviewWindow, plugin_id: String, enabled: bool) -> Result<Vec<String>, String> {
    authorize_window(window.label())?;
    let ids = {
        let mut store = mutes().lock().unwrap_or_else(PoisonError::into_inner);
        store.set(&plugin_id, !enabled, unix_millis())?;
        store.ids()
    };
    emit_mutes_changed(&app, &ids);
    Ok(ids)
}

#[host_service("notifications.permissions")]
fn host_permissions(plugin_id: String) -> Result<HostNotificationPermissions, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    Ok(HostNotificationPermissions { granted: !is_muted(plugin_id), os_ready: native_os_ready() })
}

#[host_service("notifications.show")]
fn host_show(
    plugin_id: String,
    id: String,
    title: String,
    body: Option<String>,
    actions: Option<Vec<NotificationButton>>,
    silent: Option<bool>,
) -> Result<HostNotificationShown, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let body = body.unwrap_or_default();
    let actions = actions.unwrap_or_default();
    check_toast(&id, &title, &body, &actions).map_err(|message| ServeError::new("bad-params", message))?;
    if is_muted(plugin_id) {
        return Ok(HostNotificationShown { id, shown: false });
    }
    if !within_rate(plugin_id) {
        return Err(ServeError::new("rate-limited", "Too many notifications from this plugin in the last minute."));
    }
    let tag = tag_of(plugin_id, &id);
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).remember(&tag, plugin_id, &id);
    let toast = Toast { tag, title, body, actions, silent: silent.unwrap_or(false) };
    let shown = native_show(&toast).map_err(|message| ServeError::new("failed", message))?;
    Ok(HostNotificationShown { id, shown })
}

#[host_service("notifications.close", timeout_ms = 10_000)]
fn host_close(plugin_id: String, id: String) -> Result<HostNotificationClosed, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if !valid_id(&id) {
        return Err(ServeError::new("bad-params", "The notification id must be 1-64 letters, digits, '.', '_', ':' or '-'."));
    }
    let tag = tag_of(plugin_id, &id);
    let known = SHOWN.lock().unwrap_or_else(PoisonError::into_inner).lookup(&tag).is_some();
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).forget(&tag);
    Ok(HostNotificationClosed { closed: native_close(&tag) && known })
}

#[host_service("notifications.clearPlugin")]
fn host_clear_plugin(plugin_id: String) -> Result<HostNotificationClosed, ServeError> {
    let plugin_id = plugin_id.trim();
    if !valid_plugin_id(plugin_id) {
        return Ok(HostNotificationClosed { closed: false });
    }
    let (changed, ids) = {
        let mut store = mutes().lock().unwrap_or_else(PoisonError::into_inner);
        let changed = store.set(plugin_id, false, unix_millis()).map_err(|error| ServeError::new("failed", error))?;
        (changed, store.ids())
    };
    if changed {
        if let Some(app) = APP.get() {
            emit_mutes_changed(app, &ids);
        }
    }
    Ok(HostNotificationClosed { closed: changed })
}

#[cfg(test)]
#[path = "notifications_tests.rs"]
mod tests;
