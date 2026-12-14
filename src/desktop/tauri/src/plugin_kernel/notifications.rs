use std::sync::{Mutex, OnceLock, PoisonError};

use fuyu_kernel::plugin_kernel::notifications::{
    authorize_window, check_toast, tag_of, valid_id, HostNotificationClosed,
    HostNotificationPermissions, HostNotificationShown, ShowRates, ShownTags, ACTION_EVENT,
    MAX_BODY, MAX_TITLE, MUTES_CHANGED_EVENT, MUTES_FILE_NAME, REMINDERS_OWNER,
};
#[cfg(target_os = "macos")]
use fuyu_kernel::plugin_kernel::notifications::TAG_PREFIX;
#[cfg(windows)]
pub(crate) use fuyu_kernel::plugin_kernel::notifications::{action_of_arguments, toast_xml, GROUP};
pub(crate) use fuyu_kernel::plugin_kernel::notifications::{require_plugin_id, NotificationButton, Toast};
use fuyu_kernel::plugin_kernel::message_notices::NoticeToast;
use plugin_base::{host_service, ServeError};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::{
    plugin_id_list::PluginIdList,
    system_control_grants::{unix_millis, valid_plugin_id},
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static MUTES: OnceLock<Mutex<PluginIdList>> = OnceLock::new();
static SHOWN: Mutex<ShownTags> = Mutex::new(ShownTags::new());
static RATES: Mutex<ShowRates> = Mutex::new(ShowRates::new());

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

pub(super) fn show_notice(toast: NoticeToast) -> Result<bool, String> {
    show_reminder(&toast.id, &toast.title, &toast.body, toast.actions, toast.silent)
}

pub(crate) fn show_reminder(id: &str, title: &str, body: &str, actions: Vec<NotificationButton>, silent: bool) -> Result<bool, String> {
    let tag = tag_of(REMINDERS_OWNER, id);
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).remember(&tag, REMINDERS_OWNER, id);
    let cut = |text: &str, most: usize| text.chars().take(most).collect();
    native_show(&Toast { tag, title: cut(title, MAX_TITLE), body: cut(body, MAX_BODY), actions, silent })
}

pub(crate) fn close_reminder(id: &str) {
    let tag = tag_of(REMINDERS_OWNER, id);
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).forget(&tag);
    native_close(&tag);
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
