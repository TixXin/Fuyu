mod account;
mod button;
mod chats;
mod filter;
mod gate;
mod instances;
mod main_window;
mod monitor;
mod reader;
mod shell_hub;
mod source;

#[cfg(test)]
mod tests;

use main_window::{activate_existing_wechat, activate_process};
use monitor::monitor;
use reader::PlainReason;
use serde::Serialize;
use source::installed_executable;
use std::{
    sync::{Arc, Mutex, OnceLock},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(test)]
use main_window::{existing_wechat_windows, preferred_window, WeChatWindow};
#[cfg(test)]
use reader::{ChatReader, Flash, Listing};
#[cfg(test)]
use std::time::Instant;
#[cfg(test)]
use windows::Win32::Foundation::HWND;

#[allow(unused_imports)]
pub(crate) use shell_hub::{subscribe_executables as subscribe_executable_attention, ShellSubscription};
#[allow(unused_imports)]
pub(crate) use source::{ReminderSignal, ShellMatcher};

use crate::messages_plugin::{self, SourceWorker};
use crate::plugin_kernel::worker::Worker;
use crate::user_error::UserError;

const EVENT_NAME: &str = "wechat-reminder-changed";

static SERVICE: OnceLock<Arc<ReminderService>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderSnapshot {
    revision: u64,
    enabled: bool,
    status: String,
    pending: bool,
    last_attention_at: Option<u64>,
    error: Option<UserError>,
    message: Option<ChatMessage>,
    items: Vec<ReminderItem>,
    expose_ui: bool,
    expose_status: Option<UserError>,
    hide_taskbar_button: bool,
    watch_contacts: Vec<String>,
    watch_allow_mentions: bool,
    accounts: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    chat: String,
    contact: String,
    preview: String,
    unread: Option<u32>,
    at: u64,
    account: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderItem {
    at: u64,
    message: Option<ChatMessage>,
    reason: Option<PlainReason>,
    account: Option<String>,
}

const MAX_ITEMS: usize = 20;
const PLAIN_REMIND_QUIET_MS: u64 = 10_000;

impl Default for ReminderSnapshot {
    fn default() -> Self {
        Self {
            revision: 0,
            enabled: false,
            status: "disabled".into(),
            pending: false,
            last_attention_at: None,
            error: None,
            message: None,
            items: Vec::new(),
            expose_ui: false,
            expose_status: None,
            hide_taskbar_button: false,
            watch_contacts: Vec::new(),
            watch_allow_mentions: true,
            accounts: 0,
        }
    }
}

#[derive(Default)]
struct ReminderState {
    snapshot: ReminderSnapshot,
    generation: u64,
    auto_clear: bool,
    contact_filter: filter::ContactFilter,
    last_flash_at: Option<u64>,
}

impl ReminderState {
    fn set_enabled(&mut self, enabled: bool) -> bool {
        if self.snapshot.enabled == enabled {
            return false;
        }
        self.generation += 1;
        self.last_flash_at = None;
        self.snapshot = ReminderSnapshot {
            revision: self.snapshot.revision + 1,
            enabled,
            status: if enabled { "waiting" } else { "disabled" }.into(),
            expose_ui: self.snapshot.expose_ui,
            expose_status: self.snapshot.expose_status.take(),
            hide_taskbar_button: self.snapshot.hide_taskbar_button,
            watch_contacts: self.snapshot.watch_contacts.clone(),
            watch_allow_mentions: self.snapshot.watch_allow_mentions,
            ..Default::default()
        };
        true
    }

    fn set_expose_ui(&mut self, on: bool) -> bool {
        if self.snapshot.expose_ui == on {
            return false;
        }
        self.snapshot.expose_ui = on;
        self.snapshot.revision += 1;
        true
    }

    fn set_hide_taskbar_button(&mut self, on: bool) -> bool {
        if self.snapshot.hide_taskbar_button == on {
            return false;
        }
        self.snapshot.hide_taskbar_button = on;
        self.snapshot.revision += 1;
        true
    }

    fn set_watch_filter(&mut self, contacts: Vec<String>, allow_mentions: bool) -> bool {
        let next = filter::ContactFilter::new(contacts, allow_mentions);
        if self.contact_filter == next
            && self.snapshot.watch_contacts == next.contacts()
            && self.snapshot.watch_allow_mentions == next.allow_mentions()
        {
            return false;
        }
        self.snapshot.watch_contacts = next.contacts().to_vec();
        self.snapshot.watch_allow_mentions = next.allow_mentions();
        self.contact_filter = next;
        self.snapshot.revision += 1;
        true
    }

    fn set_accounts(&mut self, accounts: usize) -> bool {
        if self.snapshot.accounts == accounts {
            return false;
        }
        self.snapshot.accounts = accounts;
        self.snapshot.revision += 1;
        true
    }

    fn set_expose_status(&mut self, status: Option<UserError>) -> bool {
        if self.snapshot.expose_status == status {
            return false;
        }
        self.snapshot.expose_status = status;
        self.snapshot.revision += 1;
        true
    }

    fn apply(
        &mut self,
        generation: u64,
        signal: ReminderSignal,
        account: Option<&str>,
        now: u64,
    ) -> bool {
        if !self.snapshot.enabled || self.generation != generation {
            return false;
        }
        match signal {
            ReminderSignal::Attention => {
                if !self.contact_filter.allows_plain() {
                    return false;
                }
                return self.remind(generation, now, None, None);
            }
            ReminderSignal::Activated => {
                self.last_flash_at = None;
                let acknowledged = std::mem::replace(&mut self.snapshot.pending, false);
                let forgot = self.auto_clear && self.forget_before(now, account);
                if !acknowledged && !forgot {
                    return false;
                }
            }
            _ => return false,
        }
        self.snapshot.revision += 1;
        true
    }

    fn clear(&mut self) -> bool {
        if self.snapshot.items.is_empty() && !self.snapshot.pending {
            return false;
        }
        self.snapshot.items.clear();
        self.snapshot.pending = false;
        self.last_flash_at = None;
        self.snapshot.revision += 1;
        true
    }

    fn forget_before(&mut self, at: u64, account: Option<&str>) -> bool {
        let before = self.snapshot.items.len();
        self.snapshot.items.retain(|item| {
            let other = account.is_some_and(|account| {
                item.account.as_deref().is_some_and(|own| own != account)
            });
            item.at > at || other
        });
        self.snapshot.items.len() != before
    }

    fn forget_seen(&mut self, at: u64, account: Option<&str>) -> bool {
        if !self.snapshot.enabled || !self.auto_clear || !self.forget_before(at, account) {
            return false;
        }
        self.snapshot.revision += 1;
        true
    }

    fn remind(
        &mut self,
        generation: u64,
        now: u64,
        reason: Option<PlainReason>,
        account: Option<String>,
    ) -> bool {
        if !self.snapshot.enabled || self.generation != generation {
            return false;
        }
        let recent_at = self.last_flash_at.or(self.snapshot.last_attention_at);
        if self.snapshot.pending
            && recent_at.is_some_and(|at| now.saturating_sub(at) < PLAIN_REMIND_QUIET_MS)
        {
            self.last_flash_at = Some(now);
            return false;
        }
        self.snapshot.pending = true;
        self.snapshot.last_attention_at = Some(now);
        self.last_flash_at = Some(now);
        self.remember(ReminderItem {
            at: now,
            message: None,
            reason,
            account,
        });
        self.snapshot.revision += 1;
        true
    }

    fn remember(&mut self, item: ReminderItem) {
        self.snapshot.items.insert(0, item);
        self.snapshot.items.truncate(MAX_ITEMS);
    }

    fn receive(&mut self, generation: u64, message: ChatMessage) -> bool {
        if !self.snapshot.enabled || self.generation != generation {
            return false;
        }
        self.snapshot.pending = true;
        self.snapshot.last_attention_at = Some(message.at);
        self.last_flash_at = Some(message.at);
        self.remember(ReminderItem {
            at: message.at,
            message: Some(message.clone()),
            reason: None,
            account: message.account.clone(),
        });
        self.snapshot.message = Some(message);
        self.snapshot.revision += 1;
        true
    }
}

struct ReminderService {
    app: AppHandle,
    state: Mutex<ReminderState>,
    gate: Mutex<gate::Keeper>,
    button: Mutex<button::Keepers>,
    accounts: Mutex<Vec<instances::Running>>,
}

pub fn init(app: &AppHandle) -> Result<(), String> {
    if SERVICE.get().is_some() {
        return Ok(());
    }
    let folder = crate::home_dir::fuyu_home(app.path())
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("wechat-gate");
    let service = Arc::new(ReminderService {
        app: app.clone(),
        state: Mutex::new(ReminderState::default()),
        gate: Mutex::new(gate::Keeper::new(folder)),
        button: Mutex::new(button::Keepers::default()),
        accounts: Mutex::new(Vec::new()),
    });
    if SERVICE.set(service.clone()).is_err() {
        return Ok(());
    }
    let listening = service.clone();
    let worker = Worker::new("wechat-reminders", move |stop| monitor(listening.clone(), &stop));
    let switched = service.clone();
    let source = SourceWorker::new(messages_plugin::WECHAT, worker, move |enabled| {
        set_enabled(&switched, enabled)
    })
    .after_stop(move || release(&service));
    messages_plugin::register(messages_plugin::WECHAT, source);
    Ok(())
}

fn release(service: &ReminderService) {
    let _ = service.gate.lock().map(|mut gate| gate.off());
    let _ = service.button.lock().map(|mut button| button.restore());
}

fn ready(app: &AppHandle) -> Result<&'static Arc<ReminderService>, UserError> {
    init(app)?;
    service()
}

fn service() -> Result<&'static Arc<ReminderService>, UserError> {
    SERVICE
        .get()
        .ok_or_else(|| UserError::new("wechat.notReady", "The WeChat reminder service is not ready yet."))
}

fn unavailable() -> UserError {
    UserError::new("wechat.unavailable", "The WeChat reminder state is unavailable.")
}

fn publish(service: &ReminderService, snapshot: ReminderSnapshot) {
    let visible = crate::messages_plugin::island_banner_visible(&service.app);
    let arrival = snapshot.last_attention_at.map(|attention_at| {
        if let Some(message) = snapshot.message.as_ref().filter(|message| message.at == attention_at) {
            crate::messages_plugin::WeChatArrival {
                native_alert: crate::messages_plugin::NativeAlert::FuyuOnly,
                attention_at,
                chat: Some(message.chat.clone()),
                contact: Some(message.contact.clone()),
                preview: Some(message.preview.clone()),
                account: message.account.clone(),
                unread: message.unread,
            }
        } else {
            crate::messages_plugin::WeChatArrival {
                native_alert: crate::messages_plugin::NativeAlert::FuyuOnly,
                attention_at,
                chat: None,
                contact: None,
                preview: None,
                account: snapshot.items.first().and_then(|item| item.account.clone()),
                unread: None,
            }
        }
    });
    crate::messages_plugin::on_wechat_state(
        snapshot.enabled,
        snapshot.pending,
        snapshot.status == "listening",
        arrival,
    );
    let payload = serde_json::json!({"snapshot": snapshot, "windowVisible": visible});
    let _ = service.app.emit_to(
        crate::settings_window::WINDOW_LABEL,
        EVENT_NAME,
        payload.clone(),
    );
    let _ = crate::island::entry::tell(&service.app, EVENT_NAME, payload);
}

pub(crate) fn diagnostic_state() -> Result<serde_json::Value, String> {
    let state = service()
        .map_err(|error| error.to_string())?
        .state
        .lock()
        .map_err(|_| unavailable().to_string())?;
    Ok(serde_json::json!({
        "enabled": state.snapshot.enabled,
        "status": state.snapshot.status,
        "pending": state.snapshot.pending,
        "lastAttentionAt": state.snapshot.last_attention_at,
        "error": state.snapshot.error,
    }))
}

fn set_enabled(service: &ReminderService, enabled: bool) {
    update(service, |state| state.set_enabled(enabled));
}

#[tauri::command]
pub fn set_wechat_expose_ui(app: AppHandle, enabled: bool) -> Result<ReminderSnapshot, UserError> {
    let service = ready(&app)?;
    if !enabled {
        let _ = service.gate.lock().map(|mut gate| gate.off());
    }
    let (snapshot, changed) = {
        let mut state = service.state.lock().map_err(|_| unavailable())?;
        let mut changed = state.set_expose_ui(enabled);
        if !enabled {
            changed |= state.set_expose_status(None);
        }
        (state.snapshot.clone(), changed)
    };
    if changed {
        publish(service, snapshot.clone());
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn set_wechat_hide_taskbar_button(
    app: AppHandle,
    enabled: bool,
) -> Result<ReminderSnapshot, UserError> {
    let service = ready(&app)?;
    let (snapshot, changed) = {
        let mut state = service.state.lock().map_err(|_| unavailable())?;
        let changed = state.set_hide_taskbar_button(enabled);
        (state.snapshot.clone(), changed)
    };
    if changed {
        publish(service, snapshot.clone());
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn set_wechat_auto_clear(app: AppHandle, enabled: bool) -> Result<ReminderSnapshot, UserError> {
    let mut state = ready(&app)?.state.lock().map_err(|_| unavailable())?;
    state.auto_clear = enabled;
    Ok(state.snapshot.clone())
}

pub(crate) fn apply_auto_clear(enabled: bool) {
    if let Ok(service) = service() {
        if let Ok(mut state) = service.state.lock() {
            state.auto_clear = enabled;
        }
    }
}

pub(crate) fn apply_settings(
    expose_ui: bool,
    hide_taskbar_button: bool,
    watch_contacts: Vec<String>,
    watch_allow_mentions: bool,
) {
    let Ok(service) = service() else { return };
    if !expose_ui {
        let _ = service.gate.lock().map(|mut gate| gate.off());
    }
    let snapshot = {
        let Ok(mut state) = service.state.lock() else { return };
        let mut changed = state.set_expose_ui(expose_ui);
        if !expose_ui {
            changed |= state.set_expose_status(None);
        }
        changed |= state.set_hide_taskbar_button(hide_taskbar_button);
        changed |= state.set_watch_filter(watch_contacts, watch_allow_mentions);
        changed.then(|| state.snapshot.clone())
    };
    if let Some(snapshot) = snapshot {
        publish(service, snapshot);
    }
}

pub(crate) fn open_from_reminder(chat: Option<String>, account: Option<String>) {
    let asked_at = now_ms();
    let _ = thread::Builder::new().name("fuyu-open-wechat".into()).spawn(move || {
        let Ok(executable) = installed_executable() else { return };
        let target = account.as_deref().and_then(target_process);
        let window = match target {
            Some(process_id) => activate_process(&executable, process_id).ok(),
            None => {
                if !activate_existing_wechat(&executable).unwrap_or(false) {
                    return;
                }
                None
            }
        };
        if let Some(chat) = chat {
            thread::sleep(Duration::from_millis(300));
            if let Some(window) = window.or_else(|| main_window::main_window(&executable)) {
                let _ = chats::open(window, &chat);
            }
        }
        if let Ok(service) = service() {
            update(service, |state| state.forget_seen(asked_at, account.as_deref()));
        }
    });
}

#[tauri::command]
pub fn set_wechat_watch_filter(
    app: AppHandle,
    contacts: Vec<String>,
    allow_mentions: bool,
) -> Result<ReminderSnapshot, UserError> {
    let service = ready(&app)?;
    let (snapshot, changed) = {
        let mut state = service.state.lock().map_err(|_| unavailable())?;
        let changed = state.set_watch_filter(contacts, allow_mentions);
        (state.snapshot.clone(), changed)
    };
    if changed {
        publish(service, snapshot.clone());
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn clear_wechat_reminders() -> Result<ReminderSnapshot, UserError> {
    let service = service()?;
    let snapshot = {
        let mut state = service.state.lock().map_err(|_| unavailable())?;
        if !state.clear() {
            return Ok(state.snapshot.clone());
        }
        state.snapshot.clone()
    };
    publish(service, snapshot.clone());
    Ok(snapshot)
}

pub(crate) fn shutdown() {
    if let Some(service) = SERVICE.get() {
        release(service);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn update(service: &ReminderService, change: impl FnOnce(&mut ReminderState) -> bool) {
    let snapshot = {
        let Ok(mut state) = service.state.lock() else {
            return;
        };
        if !change(&mut state) {
            return;
        }
        state.snapshot.clone()
    };
    publish(service, snapshot);
}

fn target_process(account: &str) -> Option<u32> {
    let accounts = service().ok()?.accounts.lock().ok()?;
    if accounts.len() < 2 {
        return None;
    }
    accounts
        .iter()
        .find(|running| running.account == account)
        .map(|running| running.process_id)
}

#[tauri::command]
pub async fn open_wechat(chat: Option<String>, account: Option<String>) -> Result<(), UserError> {
    let asked_at = now_ms();
    tauri::async_runtime::spawn_blocking(move || {
        let executable = installed_executable().map_err(shell_hub::source_user_error)?;
        let target = account.as_deref().and_then(target_process);
        let window = match target {
            Some(process_id) => Some(activate_process(&executable, process_id)?),
            None if activate_existing_wechat(&executable)? => None,
            None => {
                return Err(UserError::new(
                    "wechat.notRunning",
                    "No running WeChat window was found; open and sign in to desktop WeChat first.",
                ))
            }
        };
        if let Some(chat) = chat {
            thread::sleep(Duration::from_millis(300));
            let opened = window
                .or_else(|| main_window::main_window(&executable))
                .ok_or("no main window")
                .and_then(|window| chats::open(window, &chat));
            if let Err(why) = opened {
                eprintln!(
                    "WeChat reminders: could not open the chat ({why}); WeChat shows its last chat"
                );
            }
        }
        if let Ok(service) = service() {
            update(service, |state| state.forget_seen(asked_at, account.as_deref()));
        }
        Ok(())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::wechat_reminders::open_wechat,
            crate::wechat_reminders::set_wechat_expose_ui,
            crate::wechat_reminders::set_wechat_hide_taskbar_button,
            crate::wechat_reminders::clear_wechat_reminders,
            crate::wechat_reminders::set_wechat_auto_clear,
            crate::wechat_reminders::set_wechat_watch_filter,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
