#[cfg(target_os = "macos")]
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use plugin_base::{host_service, ServeError};
use serde_json::{json, Value};

#[cfg(target_os = "macos")]
use fuyu_kernel::plugin_kernel::macos_widgets::{
    consume_verified_deep_link, drain_pending_requests, ensure_widget_secret, filter_confirmed_commands,
    find_in_args, load_bindings_file, prepare_card_variants, reconcile_installed_plugins, remove_card_snapshot,
    save_bindings_file, split_opened_urls, widget_bridge_enabled, write_prepared_card_snapshot, ActionBindingsTable, MacosWidgetVariants,
    PreparedCardSnapshotInput, ReloadCoalescer, ReloadDecision, ReloadReason, RequestDeduplicator,
    ResolvedWidgetCommand, WidgetDeepLink, WIDGET_BRIDGE_ENV, WIDGET_KIND,
};
#[cfg(target_os = "macos")]
use tauri::{AppHandle, Manager};
#[cfg(target_os = "macos")]
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

#[cfg(target_os = "macos")]
const BINDINGS_FILE_NAME: &str = "macos-widgets-bindings.json";
#[cfg(target_os = "macos")]
const HOST_WAIT_MAX: Duration = Duration::from_secs(20);
#[cfg(target_os = "macos")]
const HOST_WAIT_STEP: Duration = Duration::from_millis(200);
#[cfg(target_os = "macos")]
const ACTION_RPC_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(target_os = "macos")]
const MAX_PENDING_DEEP_LINKS: usize = 16;

#[cfg(target_os = "macos")]
struct RuntimeState {
    shared_dir: PathBuf,
    bindings_file: PathBuf,
    bindings: ActionBindingsTable,
    coalescer: ReloadCoalescer,
    dedup: RequestDeduplicator,
    user_triggered_cards: BTreeSet<String>,
    timer_scheduled: bool,
}

#[cfg(target_os = "macos")]
static STATE: OnceLock<Mutex<RuntimeState>> = OnceLock::new();
#[cfg(target_os = "macos")]
static PENDING_DEEP_LINKS: Mutex<Vec<WidgetDeepLink>> = Mutex::new(Vec::new());

#[cfg(target_os = "macos")]
pub(crate) fn has_startup_widget_link() -> bool {
    !find_in_args(std::env::args().skip(1)).is_empty()
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn has_startup_widget_link() -> bool {
    false
}

#[cfg(target_os = "macos")]
fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
static BRIDGE_ENABLED: OnceLock<bool> = OnceLock::new();

#[cfg(target_os = "macos")]
fn bridge_enabled() -> bool {
    *BRIDGE_ENABLED.get_or_init(|| {
        let flag = std::env::var(WIDGET_BRIDGE_ENV).ok();
        std::env::current_exe()
            .map(|exe| widget_bridge_enabled(&exe, flag.as_deref()))
            .unwrap_or(false)
    })
}

#[cfg(target_os = "macos")]
fn state() -> Option<&'static Mutex<RuntimeState>> {
    if !bridge_enabled() {
        return None;
    }
    if let Some(existing) = STATE.get() {
        return Some(existing);
    }
    let app = super::APP.get()?;
    let home = crate::home_dir::fuyu_home(app.path()).ok()?;
    let shared_dir = crate::macos::widgetkit::resolve_shared_widget_dir(&home);
    let _ = ensure_widget_secret(&shared_dir);
    let bindings_file = home.join(BINDINGS_FILE_NAME);
    let bindings = load_bindings_file(&bindings_file);
    let _ = STATE.set(Mutex::new(RuntimeState {
        shared_dir,
        bindings_file,
        bindings,
        coalescer: ReloadCoalescer::new(),
        dedup: RequestDeduplicator::new(),
        user_triggered_cards: BTreeSet::new(),
        timer_scheduled: false,
    }));
    STATE.get()
}

#[cfg(target_os = "macos")]
fn schedule_coalesced_reload() {
    let Some(lock) = state() else { return };
    let wait_ms = {
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.timer_scheduled {
            return;
        }
        let Some(deadline) = guard.coalescer.next_deadline_ms() else {
            return;
        };
        guard.timer_scheduled = true;
        deadline.saturating_sub(now_millis())
    };
    let _ = thread::Builder::new().name("macos-widget-reload".into()).spawn(move || {
        if wait_ms > 0 {
            thread::sleep(Duration::from_millis(wait_ms));
        }
        let Some(lock) = state() else { return };
        let should_reload = {
            let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            guard.timer_scheduled = false;
            !guard.coalescer.drain_due(now_millis()).is_empty()
        };
        if should_reload {
            crate::macos::widgetkit::reload_timelines(Some(WIDGET_KIND));
        }
        schedule_coalesced_reload();
    });
}

#[cfg(target_os = "macos")]
fn prompt_widget_action_confirm(app: &AppHandle, cmd: &ResolvedWidgetCommand) -> bool {
    let Some(confirm) = &cmd.confirm else {
        return true;
    };
    let zh = super::current_locale().to_ascii_lowercase().starts_with("zh");
    let title = format!("{} · {}", cmd.plugin_name, confirm.title);
    let body = match &confirm.message {
        Some(msg) if !msg.trim().is_empty() => format!("{msg}\n\n{} → {}", cmd.plugin_name, cmd.action_title),
        _ if zh => format!("小组件请求执行插件「{}」的动作「{}」，是否继续？", cmd.plugin_name, cmd.action_title),
        _ => format!("A widget wants to run \"{}\" from plugin \"{}\". Continue?", cmd.action_title, cmd.plugin_name),
    };
    let ok_label = confirm
        .confirm_label
        .clone()
        .unwrap_or_else(|| if zh { "继续".to_owned() } else { "Continue".to_owned() });
    let cancel_label = if zh { "取消".to_owned() } else { "Cancel".to_owned() };
    app.dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(ok_label, cancel_label))
        .blocking_show()
}

#[cfg(target_os = "macos")]
fn invoke_widget_action_on_host(cmd: &ResolvedWidgetCommand) {
    let Some(supervisor) = super::supervisor().filter(|s| super::ready_generation(s).is_some()) else {
        return;
    };
    let mut params = json!({
        "pluginId": cmd.plugin_id,
        "command": cmd.command,
    });
    if let Some(args) = &cmd.args {
        params["args"] = args.clone();
    }
    if let Err(error) = supervisor.call("macosWidgetAction", params, ACTION_RPC_TIMEOUT) {
        eprintln!(
            "[plugins-v3] could not execute macOS widget action {}:{}: {error}",
            cmd.plugin_id, cmd.command
        );
    }
}

#[cfg(target_os = "macos")]
fn dispatch_resolved_commands(commands: Vec<ResolvedWidgetCommand>) {
    if commands.is_empty() {
        return;
    }
    let _ = thread::Builder::new().name("macos-widget-action".into()).spawn(move || {
        let Some(app) = super::APP.get() else {
            return;
        };
        let confirmed = filter_confirmed_commands(commands, |cmd| prompt_widget_action_confirm(app, cmd));
        if confirmed.is_empty() {
            return;
        }
        if let Some(lock) = state() {
            let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            for cmd in &confirmed {
                guard.user_triggered_cards.insert(cmd.card_key.clone());
            }
        }
        let deadline = std::time::Instant::now() + HOST_WAIT_MAX;
        while super::supervisor().filter(|s| super::ready_generation(s).is_some()).is_none() {
            if std::time::Instant::now() >= deadline {
                return;
            }
            thread::sleep(HOST_WAIT_STEP);
        }
        for cmd in &confirmed {
            invoke_widget_action_on_host(cmd);
        }
    });
}

#[cfg(target_os = "macos")]
extern "C" fn on_darwin_widget_action() {
    let Some(lock) = state() else { return };
    let commands = {
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let shared = guard.shared_dir.clone();
        let bindings = guard.bindings.clone();
        drain_pending_requests(&shared, &bindings, &mut guard.dedup, now_millis())
    };
    dispatch_resolved_commands(commands);
}

#[cfg(target_os = "macos")]
fn handle_deep_links(links: Vec<WidgetDeepLink>) {
    if links.is_empty() || !bridge_enabled() {
        return;
    }
    let Some(lock) = state() else {
        let mut queued = PENDING_DEEP_LINKS.lock().unwrap_or_else(PoisonError::into_inner);
        for link in links {
            if queued.len() >= MAX_PENDING_DEEP_LINKS {
                queued.remove(0);
            }
            queued.push(link);
        }
        return;
    };
    let mut commands = Vec::new();
    {
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let now = now_millis();
        let shared = guard.shared_dir.clone();
        let bindings = guard.bindings.clone();
        for link in links {
            if let Some(cmd) = consume_verified_deep_link(&shared, &bindings, &mut guard.dedup, &link, now) {
                commands.push(cmd);
            }
        }
        commands.extend(drain_pending_requests(&shared, &bindings, &mut guard.dedup, now));
    }
    dispatch_resolved_commands(commands);
}

#[cfg(target_os = "macos")]
pub(super) fn init(app: &AppHandle) {
    if !bridge_enabled() {
        return;
    }
    let _ = super::APP.set(app.clone());
    let _ = state();
    crate::macos::widgetkit::register_darwin_observer(on_darwin_widget_action);
    let mut initial_links = {
        let mut queued = PENDING_DEEP_LINKS.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *queued)
    };
    initial_links.extend(find_in_args(std::env::args().skip(1)));
    if !initial_links.is_empty() {
        handle_deep_links(initial_links);
    } else {
        on_darwin_widget_action();
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(_app: &AppHandle, urls: &[tauri::Url]) -> Vec<tauri::Url> {
    let (links, rest) = split_opened_urls(urls);
    if !links.is_empty() {
        handle_deep_links(links);
    }
    rest
}

#[host_service("pluginKernel.macosWidgetSetView")]
pub(crate) fn macos_widget_set_view(
    plugin_id: String,
    plugin_name: String,
    card_id: String,
    locale: String,
    variants: Value,
) -> Result<Value, ServeError> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (plugin_id, plugin_name, card_id, locale, variants);
        Ok(json!({ "supported": false, "accepted": false }))
    }
    #[cfg(target_os = "macos")]
    {
        if !bridge_enabled() {
            return Ok(json!({ "supported": false, "accepted": false }));
        }
        let parsed: MacosWidgetVariants = serde_json::from_value(variants)
            .map_err(|e| ServeError::new("bad-params", format!("invalid macOS widget variants: {e}")))?;
        let prepared = prepare_card_variants(parsed).map_err(|msg| ServeError::new("bad-params", msg))?;
        let lock = state().ok_or_else(|| ServeError::new("not-ready", "macOS widget bridge is not initialized"))?;
        let now = now_millis();
        let (card_key, decision) = {
            let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let shared_dir = guard.shared_dir.clone();
            let bindings_file = guard.bindings_file.clone();
            let (key, bindings_changed) = write_prepared_card_snapshot(
                &shared_dir,
                &mut guard.bindings,
                PreparedCardSnapshotInput {
                    plugin_id: &plugin_id,
                    plugin_name: &plugin_name,
                    card_id: &card_id,
                    locale: &locale,
                    prepared,
                    now_ms: now,
                },
            )
            .map_err(|msg| ServeError::new("bad-params", msg))?;
            if bindings_changed {
                let _ = save_bindings_file(&bindings_file, &guard.bindings);
            }
            let reason = if guard.user_triggered_cards.remove(&key) {
                ReloadReason::UserInteraction
            } else {
                ReloadReason::PluginPush
            };
            let decision = guard.coalescer.record_update(&key, now, reason);
            (key, decision)
        };
        match decision {
            ReloadDecision::ReloadNow => {
                crate::macos::widgetkit::reload_timelines(Some(WIDGET_KIND));
                Ok(json!({ "supported": true, "accepted": true, "cardKey": card_key, "reloaded": true }))
            }
            ReloadDecision::DeferUntil(until_ms) => {
                schedule_coalesced_reload();
                Ok(json!({
                    "supported": true,
                    "accepted": true,
                    "cardKey": card_key,
                    "reloaded": false,
                    "coalesced": true,
                    "nextReloadAtMs": until_ms
                }))
            }
        }
    }
}

#[host_service("pluginKernel.macosWidgetRemoveView")]
pub(crate) fn macos_widget_remove_view(plugin_id: String, card_id: Option<String>) -> Result<Value, ServeError> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (plugin_id, card_id);
        Ok(json!({ "supported": false, "removed": false }))
    }
    #[cfg(target_os = "macos")]
    {
        if !bridge_enabled() {
            return Ok(json!({ "supported": false, "removed": false }));
        }
        let lock = state().ok_or_else(|| ServeError::new("not-ready", "macOS widget bridge is not initialized"))?;
        let now = now_millis();
        let removed_keys = {
            let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let shared_dir = guard.shared_dir.clone();
            let bindings_file = guard.bindings_file.clone();
            let keys = remove_card_snapshot(&shared_dir, &mut guard.bindings, &plugin_id, card_id.as_deref(), now)
                .map_err(|msg| ServeError::new("bad-params", msg))?;
            if !keys.is_empty() {
                let _ = save_bindings_file(&bindings_file, &guard.bindings);
                for key in &keys {
                    let _ = guard.coalescer.record_update(key, now, ReloadReason::PluginRemoved);
                }
            }
            keys
        };
        if !removed_keys.is_empty() {
            crate::macos::widgetkit::reload_timelines(Some(WIDGET_KIND));
        }
        Ok(json!({ "supported": true, "removed": !removed_keys.is_empty(), "keys": removed_keys }))
    }
}

#[host_service("pluginKernel.macosWidgetReconcile")]
pub(crate) fn macos_widget_reconcile(installed_plugin_ids: Vec<String>, locale: String) -> Result<Value, ServeError> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (installed_plugin_ids, locale);
        Ok(json!({ "supported": false, "reconciled": false }))
    }
    #[cfg(target_os = "macos")]
    {
        if !bridge_enabled() {
            return Ok(json!({ "supported": false, "reconciled": false }));
        }
        let lock = state().ok_or_else(|| ServeError::new("not-ready", "macOS widget bridge is not initialized"))?;
        let now = now_millis();
        let affected = {
            let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let shared_dir = guard.shared_dir.clone();
            let bindings_file = guard.bindings_file.clone();
            let keys = reconcile_installed_plugins(&shared_dir, &mut guard.bindings, &installed_plugin_ids, &locale, now)
                .map_err(|msg| ServeError::new("failed", msg))?;
            if !keys.is_empty() {
                let _ = save_bindings_file(&bindings_file, &guard.bindings);
                for key in &keys {
                    let _ = guard.coalescer.record_update(key, now, ReloadReason::PluginRemoved);
                }
            }
            keys
        };
        if !affected.is_empty() {
            crate::macos::widgetkit::reload_timelines(Some(WIDGET_KIND));
        }
        Ok(json!({ "supported": true, "reconciled": true, "removedKeys": affected }))
    }
}
