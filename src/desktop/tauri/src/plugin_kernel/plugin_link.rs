use std::{
    sync::{Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use super::{
    market_link,
    plugin_id_list::PluginIdList,
    system_control_grants::{unix_millis, valid_plugin_id},
};

pub(crate) const APPROVALS_FILE_NAME: &str = "plugin-link-approvals.json";
pub(crate) const APPROVALS_CHANGED_EVENT: &str = "plugin-link-approvals-changed";
pub(crate) const URI_OPEN_METHOD: &str = "uriOpen";
const MAX_LINK_LENGTH: usize = 2048;
const HOST_WAIT: Duration = Duration::from_secs(30);
const HOST_POLL: Duration = Duration::from_millis(200);
const CALL_TIMEOUT: Duration = Duration::from_secs(40);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginLink {
    pub(crate) url: String,
    pub(crate) plugin: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notice {
    NotInstalled,
    Disabled,
    Unavailable,
    BadLink,
    NotListening,
    HostDown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostLinkApprovalClear {
    cleared: bool,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static APPROVALS: OnceLock<Mutex<PluginIdList>> = OnceLock::new();

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.starts_with('.')
        && !segment.contains("..")
        && segment.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '~' | '-'))
}

pub(crate) fn parse_plugin_link(link: &str) -> Option<PluginLink> {
    if link.len() > MAX_LINK_LENGTH || link.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return None;
    }
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(market_link::SCHEME) {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or(rest);
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    let mut parts = path.split('/');
    let (authority, scope, name) = (parts.next()?, parts.next()?, parts.next()?);
    if !authority.eq_ignore_ascii_case("plugin") || scope.starts_with('@') {
        return None;
    }
    let plugin = market_link::package_name(scope, name)?;
    let tail: Vec<&str> = parts.collect();
    let tail = match tail.split_last() {
        Some((&"", before)) => before,
        _ => tail.as_slice(),
    };
    if !tail.iter().all(|segment| valid_segment(segment)) {
        return None;
    }
    let mut url = format!("fuyu://plugin/{scope}/{name}");
    if !tail.is_empty() {
        url.push('/');
        url.push_str(&tail.join("/"));
    }
    if let Some(query) = query.filter(|query| !query.is_empty()) {
        url.push('?');
        url.push_str(query);
    }
    Some(PluginLink { url, plugin })
}

fn is_plugin_link(link: &str) -> bool {
    link.split_once("://").is_some_and(|(scheme, rest)| {
        scheme.eq_ignore_ascii_case(market_link::SCHEME) && rest.split(['/', '?', '#']).next().is_some_and(|authority| authority.eq_ignore_ascii_case("plugin"))
    })
}

pub(crate) fn find_in_args<I, S>(args: I) -> Option<Option<PluginLink>>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().find(|arg| is_plugin_link(arg.as_ref())).map(|arg| parse_plugin_link(arg.as_ref()))
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn split_opened_urls(urls: &[tauri::Url]) -> (Option<Option<PluginLink>>, Vec<tauri::Url>) {
    let mut found = None;
    let mut rest = Vec::new();
    for url in urls {
        if !is_plugin_link(url.as_str()) {
            rest.push(url.clone());
        } else if found.is_none() {
            found = Some(parse_plugin_link(url.as_str()));
        }
    }
    (found, rest)
}

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(app: &AppHandle, urls: &[tauri::Url]) -> Vec<tauri::Url> {
    let (found, rest) = split_opened_urls(urls);
    if let Some(link) = found {
        open(app, link);
    }
    rest
}

pub(crate) fn notice_of(status: &str) -> Option<Notice> {
    match status {
        "ok" | "delivered" => None,
        "not-installed" => Some(Notice::NotInstalled),
        "disabled" => Some(Notice::Disabled),
        "unavailable" => Some(Notice::Unavailable),
        "not-listening" => Some(Notice::NotListening),
        _ => Some(Notice::BadLink),
    }
}

fn chinese(locale: &str) -> bool {
    locale.starts_with("zh")
}

pub(crate) fn confirm_text(locale: &str, name: &str, url: &str) -> (String, String, String, String) {
    if chinese(locale) {
        (
            "打开插件链接".to_owned(),
            format!("有个链接要交给插件「{name}」处理：\n\n{url}\n\n只在你信任这个链接的来源时打开。允许后，以后指向这个插件的链接不再询问，可以在插件详情里撤销。"),
            "打开".to_owned(),
            "取消".to_owned(),
        )
    } else {
        (
            "Open a plugin link".to_owned(),
            format!("A link wants the plugin \u{201c}{name}\u{201d} to handle it:\n\n{url}\n\nOpen it only if you trust where the link came from. Once you allow it, later links to this plugin open without asking; you can take that back in the plugin's details."),
            "Open".to_owned(),
            "Cancel".to_owned(),
        )
    }
}

pub(crate) fn notice_text(locale: &str, notice: Notice, name: &str) -> String {
    let zh = chinese(locale);
    match (notice, zh) {
        (Notice::NotInstalled, true) => format!("没有安装插件 {name}，打不开这个链接。"),
        (Notice::NotInstalled, false) => format!("The plugin {name} is not installed, so this link cannot open."),
        (Notice::Disabled, true) => format!("插件「{name}」已停用，打不开这个链接。先在设置的插件页把它打开。"),
        (Notice::Disabled, false) => format!("The plugin \u{201c}{name}\u{201d} is turned off, so this link cannot open. Turn it on in Settings > Plugins first."),
        (Notice::Unavailable, true) => format!("插件「{name}」现在加载不了，打不开这个链接。"),
        (Notice::Unavailable, false) => format!("The plugin \u{201c}{name}\u{201d} cannot load right now, so this link cannot open."),
        (Notice::NotListening, true) => format!("插件「{name}」没有处理这个链接。"),
        (Notice::NotListening, false) => format!("The plugin \u{201c}{name}\u{201d} did not handle this link."),
        (Notice::BadLink, true) => "这个插件链接的格式不对，浮屿没有打开它。".to_owned(),
        (Notice::BadLink, false) => "This plugin link is malformed, so Fuyu did not open it.".to_owned(),
        (Notice::HostDown, true) => "插件平台还没准备好，没能打开这个链接，稍后再试一次。".to_owned(),
        (Notice::HostDown, false) => "The plugin platform is not ready yet, so the link did not open. Try again in a moment.".to_owned(),
    }
}

pub(crate) fn display_name(reply: &Value, locale: &str, fallback: &str) -> String {
    let names = reply.get("displayName");
    let pick = |key: &str| names.and_then(|names| names.get(key)).and_then(Value::as_str).filter(|name| !name.trim().is_empty());
    let (first, second) = if chinese(locale) { ("zh-CN", "en") } else { ("en", "zh-CN") };
    pick(first).or_else(|| pick(second)).unwrap_or(fallback).to_owned()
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

fn authorize_window(label: &str) -> Result<(), String> {
    if label == crate::settings_window::WINDOW_LABEL || label == crate::island::WINDOW_LABEL {
        Ok(())
    } else {
        Err("This window is not allowed to manage plugin link approvals.".to_owned())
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

#[cfg(test)]
#[path = "plugin_link_tests.rs"]
mod tests;
