use std::{
    sync::{Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

use fuyu_kernel::plugin_kernel::plugin_link::{
    authorize_window, chinese, confirm_text, display_name, notice_of, notice_text,
    HostLinkApprovalClear, Notice, APPROVALS_CHANGED_EVENT, APPROVALS_FILE_NAME, URI_OPEN_METHOD,
};
pub(crate) use fuyu_kernel::plugin_kernel::plugin_link::{find_in_args, PluginLink};
#[cfg(target_os = "macos")]
use fuyu_kernel::plugin_kernel::plugin_link::split_opened_urls;
use plugin_base::{host_service, ServeError};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use super::{
    plugin_id_list::PluginIdList,
    system_control_grants::{unix_millis, valid_plugin_id},
};

const HOST_WAIT: Duration = Duration::from_secs(30);
const HOST_POLL: Duration = Duration::from_millis(200);
const CALL_TIMEOUT: Duration = Duration::from_secs(40);

static APP: OnceLock<AppHandle> = OnceLock::new();
static APPROVALS: OnceLock<Mutex<PluginIdList>> = OnceLock::new();

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(app: &AppHandle, urls: &[tauri::Url]) -> Vec<tauri::Url> {
    let (found, rest) = split_opened_urls(urls);
    if let Some(link) = found {
        open(app, link);
    }
    rest
}

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = approvals();
}

fn approvals() -> &'static Mutex<PluginIdList> {
    APPROVALS.get_or_init(|| {
        let path = APP
            .get()
            .and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
            .map(|home| home.join(APPROVALS_FILE_NAME))
            .unwrap_or_else(|| std::env::temp_dir().join(APPROVALS_FILE_NAME));
        Mutex::new(PluginIdList::load(path))
    })
}

fn ready_supervisor() -> Option<std::sync::Arc<plugin_base::Supervisor>> {
    let deadline = Instant::now() + HOST_WAIT;
    loop {
        if let Some(supervisor) = super::supervisor().filter(|supervisor| super::ready_generation(supervisor).is_some()) {
            return Some(supervisor);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(HOST_POLL);
    }
}

fn tell(app: &AppHandle, text: String) {
    let locale = super::current_locale();
    app.dialog()
        .message(text)
        .title(if chinese(&locale) { "浮屿" } else { "Fuyu" })
        .kind(MessageDialogKind::Warning)
        .blocking_show();
}

fn ask(app: &AppHandle, name: &str, url: &str) -> bool {
    let (title, body, ok, cancel) = confirm_text(&super::current_locale(), name, url);
    app.dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(ok, cancel))
        .blocking_show()
}

fn approve(app: &AppHandle, plugin: &str) {
    let ids = {
        let mut store = approvals().lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = store.set(plugin, true, unix_millis()) {
            eprintln!("[plugins-v3] could not remember the link approval for {plugin}: {error}");
        }
        store.ids()
    };
    let _ = app.emit(APPROVALS_CHANGED_EVENT, ids);
}

fn deliver(app: &AppHandle, link: &PluginLink) {
    let Some(supervisor) = ready_supervisor() else {
        tell(app, notice_text(&super::current_locale(), Notice::HostDown, &link.plugin));
        return;
    };
    let call = |check: bool| supervisor.call(URI_OPEN_METHOD, json!({ "url": link.url, "check": check }), CALL_TIMEOUT);
    let checked = match call(true) {
        Ok(reply) => reply,
        Err(error) => {
            eprintln!("[plugins-v3] could not check the plugin link {}: {error}", link.url);
            tell(app, notice_text(&super::current_locale(), Notice::HostDown, &link.plugin));
            return;
        }
    };
    let locale = super::current_locale();
    let name = display_name(&checked, &locale, &link.plugin);
    if let Some(notice) = notice_of(checked.get("status").and_then(Value::as_str).unwrap_or("")) {
        tell(app, notice_text(&locale, notice, &name));
        return;
    }
    let approved = approvals().lock().unwrap_or_else(PoisonError::into_inner).contains(&link.plugin);
    if !approved {
        if !ask(app, &name, &link.url) {
            return;
        }
        approve(app, &link.plugin);
    }
    match call(false) {
        Ok(reply) => {
            if let Some(notice) = notice_of(reply.get("status").and_then(Value::as_str).unwrap_or("")) {
                tell(app, notice_text(&locale, notice, &name));
            }
        }
        Err(error) => eprintln!("[plugins-v3] could not hand {} to {}: {error}", link.url, link.plugin),
    }
}

pub(crate) fn open(app: &AppHandle, link: Option<PluginLink>) {
    let app = app.clone();
    let spawned = thread::Builder::new().name("plugin-link".into()).spawn(move || match link {
        Some(link) => deliver(&app, &link),
        None => tell(&app, notice_text(&super::current_locale(), Notice::BadLink, "")),
    });
    if let Err(error) = spawned {
        eprintln!("could not open a plugin link: {error}");
    }
}

#[tauri::command]
pub fn get_plugin_link_approvals(window: WebviewWindow) -> Result<Vec<String>, String> {
    authorize_window(window.label())?;
    Ok(approvals().lock().unwrap_or_else(PoisonError::into_inner).ids())
}

#[tauri::command]
pub fn revoke_plugin_link_approval(app: AppHandle, window: WebviewWindow, plugin_id: String) -> Result<Vec<String>, String> {
    authorize_window(window.label())?;
    let ids = {
        let mut store = approvals().lock().unwrap_or_else(PoisonError::into_inner);
        store.set(&plugin_id, false, unix_millis())?;
        store.ids()
    };
    let _ = app.emit(APPROVALS_CHANGED_EVENT, &ids);
    Ok(ids)
}

#[host_service("pluginLink.clearApproval")]
fn host_clear_approval(plugin_id: String) -> Result<HostLinkApprovalClear, ServeError> {
    let plugin_id = plugin_id.trim();
    if !valid_plugin_id(plugin_id) {
        return Ok(HostLinkApprovalClear { cleared: false });
    }
    let (cleared, ids) = {
        let mut store = approvals().lock().unwrap_or_else(PoisonError::into_inner);
        let cleared = store.set(plugin_id, false, unix_millis()).map_err(|error| ServeError::new("failed", error))?;
        (cleared, store.ids())
    };
    if cleared {
        if let Some(app) = APP.get() {
            let _ = app.emit(APPROVALS_CHANGED_EVENT, ids);
        }
    }
    Ok(HostLinkApprovalClear { cleared })
}
