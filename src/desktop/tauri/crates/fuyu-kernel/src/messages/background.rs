use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::{
    engine::{
        evaluate_health_notices, forget_health_entry, format_health_reminder, im_source_label, mail_web_url,
        merged_auto_clear, otp_copy_enabled, parse_mail_accounts, parse_wechat_watch_contacts,
        ActionEffect, DeliveryPolicy, EngineOutput, HealthNoticeInput, HealthSection,
        IncomingMessage, LockScreenPreview, MessageEngine, MessageOpenTarget, MessageSourceKind,
        NativeAlert, HEALTH_REMINDER_SOURCE, MESSAGE_REMINDER_SOURCE,
    },
    host::MessagesHost,
    otp::{extract_verification_code, has_verification_clue},
    source_on, MAIL, PLUGIN_ID, WECHAT,
};
use crate::{
    builtins,
    integration_health::IntegrationHealth,
    locale::Locale,
    outlet,
    plugin_kernel::notifications::NotificationButton,
    reminders::ReminderAction,
    settings::{
        Settings, INTEGRATION_HEALTH_DISMISSED_KEY, MAIL_SETTINGS_KEY, WECHAT_EXPOSE_UI_KEY,
        WECHAT_HIDE_TASKBAR_BUTTON_KEY, WECHAT_WATCH_ALLOW_MENTIONS_KEY, WECHAT_WATCH_CONTACTS_KEY,
    },
};

pub const STATE_FILE: &str = "messages-background.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedState {
    #[serde(default)]
    pub health_dismissed: BTreeMap<String, String>,
}

#[derive(Default)]
struct Hub {
    home: Option<PathBuf>,
    engine: MessageEngine,
    persisted: PersistedState,
    health_entries: BTreeMap<String, HealthNoticeInput>,
    wechat_last_attention_at: Option<u64>,
}

static HUB: OnceLock<Mutex<Hub>> = OnceLock::new();
static HOST: OnceLock<Arc<dyn MessagesHost>> = OnceLock::new();

fn host() -> &'static dyn MessagesHost {
    static FALLBACK: super::host::NoMessagesHost = super::host::NoMessagesHost;
    match HOST.get() {
        Some(host) => host.as_ref(),
        None => &FALLBACK,
    }
}

fn hub() -> &'static Mutex<Hub> {
    HUB.get_or_init(|| Mutex::new(Hub::default()))
}

fn lock() -> MutexGuard<'static, Hub> {
    hub().lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn load_state(home: &Path, settings: &Settings) -> PersistedState {
    let mut state = std::fs::read_to_string(home.join(STATE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<PersistedState>(&text).ok())
        .unwrap_or_default();
    if state.health_dismissed.is_empty() {
        if let Some(raw) = settings.text(INTEGRATION_HEALTH_DISMISSED_KEY) {
            if let Ok(saved) = serde_json::from_str::<BTreeMap<String, String>>(raw) {
                state.health_dismissed = saved
                    .into_iter()
                    .filter(|(key, _)| key.starts_with("mail:") || key.starts_with("im:"))
                    .collect();
            }
        }
    }
    state
}

pub fn save_state(home: &Path, state: &PersistedState) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let text = serde_json::to_string_pretty(state).map_err(|error| error.to_string())?;
    fuyu_base::fs_write::replace_file(&home.join(STATE_FILE), text.as_bytes())
        .map_err(|error| error.to_string())
}

fn current_policy(source_enabled: bool) -> DeliveryPolicy {
    let config = builtins::config(PLUGIN_ID);
    let (locked, lock_screen_preview) = host().lock_screen_policy();
    DeliveryPolicy {
        plugin_enabled: builtins::is_enabled(PLUGIN_ID),
        source_enabled,
        muted: host().plugin_notices_muted(PLUGIN_ID),
        yielding: host().yielding(),
        island_open: host().island_open(),
        otp_copy_enabled: otp_copy_enabled(&config),
        locked,
        lock_screen_preview,
        locale: host().locale(),
    }
}

fn apply_output(output: EngineOutput) {
    for id in output.dismiss {
        outlet::act(&id, ReminderAction::Dismiss);
    }
    for reminder in output.push {
        outlet::push(reminder);
    }
}

fn mail_source_on() -> bool {
    let config = builtins::config(PLUGIN_ID);
    !matches!(config.get(MAIL), Some(serde_json::Value::Bool(false)))
}

fn source_label_mail(locale: Locale) -> String {
    match locale {
        Locale::Chinese => "邮箱".to_owned(),
        Locale::English => "Mail".to_owned(),
    }
}

fn source_label_wechat(locale: Locale) -> String {
    match locale {
        Locale::Chinese => "微信".to_owned(),
        Locale::English => "WeChat".to_owned(),
    }
}

fn wechat_plain_body(unread: Option<u32>, locale: Locale) -> String {
    match (unread, locale) {
        (Some(n), Locale::Chinese) if n > 0 => format!("{n} 条未读消息"),
        (Some(n), Locale::English) if n > 0 => format!("{n} unread"),
        (_, Locale::Chinese) => "收到新消息提醒".to_owned(),
        (_, Locale::English) => "New message reminder".to_owned(),
    }
}

fn im_flash_body(locale: Locale) -> String {
    match locale {
        Locale::Chinese => "任务栏闪动提醒".to_owned(),
        Locale::English => "Taskbar attention reminder".to_owned(),
    }
}

fn flush_health(state: &mut Hub) -> (Vec<crate::reminders::Reminder>, Vec<String>, Option<(PathBuf, PersistedState)>) {
    if !builtins::is_enabled(PLUGIN_ID) {
        return (Vec::new(), Vec::new(), None);
    }
    let entries: Vec<HealthNoticeInput> = state.health_entries.values().cloned().collect();
    let eval = evaluate_health_notices(&entries, now_ms(), &state.persisted.health_dismissed);
    let mut to_save = None;
    if eval.changed {
        state.persisted.health_dismissed = eval.next_dismissed;
        if let Some(home) = state.home.clone() {
            to_save = Some((home, state.persisted.clone()));
        }
    }
    let locale = host().locale();
    let push = eval
        .to_notify
        .iter()
        .map(|candidate| format_health_reminder(candidate, locale))
        .collect();
    (push, eval.recovered_ids, to_save)
}

fn update_health_entry(source_key: String, entry: Option<HealthNoticeInput>) {
    let (push, dismiss, to_save) = {
        let mut guard = lock();
        let state = &mut *guard;
        let mut forgotten = None;
        match entry {
            Some(item) => {
                state.health_entries.insert(source_key, item);
            }
            None => {
                forgotten = forget_health_entry(&mut state.health_entries, &mut state.persisted.health_dismissed, &source_key);
            }
        }
        let (push, mut dismiss, mut to_save) = flush_health(state);
        if let Some(id) = forgotten {
            dismiss.push(id);
            to_save = state.home.clone().map(|home| (home, state.persisted.clone()));
        }
        (push, dismiss, to_save)
    };
    apply_output(EngineOutput { push, dismiss });
    if let Some((home, saved)) = to_save {
        if let Err(error) = save_state(&home, &saved) {
            eprintln!("could not save messages background state: {error}");
        }
    }
}

pub fn on_mail_arrival(
    email: String,
    message_id: String,
    sender: String,
    subject: String,
) {
    let policy = current_policy(mail_source_on());
    if !policy.plugin_enabled
        || !policy.source_enabled
        || policy.muted
        || policy.yielding
        || policy.island_open
    {
        return;
    }
    let hide_content =
        policy.locked && policy.lock_screen_preview == LockScreenPreview::HideContent;
    let subject_otp = if policy.otp_copy_enabled && !hide_content {
        extract_verification_code(&subject, "", false)
    } else {
        None
    };
    let should_fetch_body = policy.otp_copy_enabled
        && !hide_content
        && subject_otp.is_none()
        && has_verification_clue(&subject, &sender);

    if should_fetch_body {
        let _ = std::thread::Builder::new()
            .name("fuyu-mail-otp".into())
            .spawn(move || {
                let body_otp = crate::mail::fetch_content_for_otp(&email, &message_id)
                    .and_then(|(content, is_html)| {
                        extract_verification_code(&subject, &content, is_html)
                    });
                deliver_mail_notice(email, sender, subject, body_otp);
            });
    } else {
        deliver_mail_notice(email, sender, subject, subject_otp);
    }
}

fn deliver_mail_notice(
    email: String,
    sender: String,
    subject: String,
    otp: Option<String>,
) {
    let policy = current_policy(mail_source_on());
    let msg = IncomingMessage {
        source: MessageSourceKind::Mail,
        slot_key: email.clone(),
        native_alert: NativeAlert::FuyuOnly,
        source_label: source_label_mail(policy.locale),
        title: sender,
        body: subject,
        otp,
        open_target: MessageOpenTarget::Mail { email },
        now_ms: now_ms(),
    };
    let output = lock().engine.on_message(msg, &policy);
    apply_output(output);
}

pub fn on_mail_health(email: &str, active: bool, health: IntegrationHealth) {
    let source_key = format!("mail:{email}");
    let entry = (active && mail_source_on()).then(|| HealthNoticeInput {
        source_key: source_key.clone(),
        section: HealthSection::Mail,
        label: email.to_owned(),
        health,
    });
    update_health_entry(source_key, entry);
}

pub fn on_mail_cleared(email: &str) {
    let dismissed = lock()
        .engine
        .on_source_cleared(MessageSourceKind::Mail, Some(email));
    apply_output(EngineOutput {
        push: Vec::new(),
        dismiss: dismissed,
    });
}

pub struct WeChatArrival {
    pub native_alert: NativeAlert,
    pub attention_at: u64,
    pub chat: Option<String>,
    pub contact: Option<String>,
    pub preview: Option<String>,
    pub account: Option<String>,
    pub unread: Option<u32>,
}

pub fn on_wechat_state(enabled: bool, pending: bool, listening: bool, arrival: Option<WeChatArrival>) {
    if !enabled || !pending {
        let dismissed = {
            let mut state = lock();
            if !enabled {
                state.wechat_last_attention_at = None;
            }
            state.engine.on_source_cleared(MessageSourceKind::WeChat, None)
        };
        apply_output(EngineOutput {
            push: Vec::new(),
            dismiss: dismissed,
        });
        return;
    }
    let Some(arrival) = arrival else {
        return;
    };
    if !listening {
        return;
    }
    let is_new = {
        let mut state = lock();
        if state.wechat_last_attention_at == Some(arrival.attention_at) {
            false
        } else {
            state.wechat_last_attention_at = Some(arrival.attention_at);
            true
        }
    };
    if !is_new {
        return;
    }
    let config = builtins::config(PLUGIN_ID);
    let policy = current_policy(source_on(&config, WECHAT));
    let locale = policy.locale;
    let source_label = source_label_wechat(locale);
    let has_chat = arrival.chat.as_deref().is_some_and(|c| !c.is_empty());
    let title = arrival
        .contact
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| source_label.clone());
    let body = arrival
        .preview
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| wechat_plain_body(arrival.unread, locale));
    let otp = if has_chat && policy.otp_copy_enabled {
        extract_verification_code(&title, &body, false)
    } else {
        None
    };
    let slot_key = match (&arrival.account, &arrival.chat) {
        (Some(acc), Some(chat)) => format!("{acc}:{chat}"),
        (None, Some(chat)) => chat.clone(),
        (Some(acc), None) => format!("{acc}:plain"),
        (None, None) => "plain".to_owned(),
    };
    let msg = IncomingMessage {
        source: MessageSourceKind::WeChat,
        slot_key,
        native_alert: arrival.native_alert,
        source_label,
        title,
        body,
        otp,
        open_target: MessageOpenTarget::WeChat {
            chat: arrival.chat,
            account: arrival.account,
        },
        now_ms: now_ms(),
    };
    let output = lock().engine.on_message(msg, &policy);
    apply_output(output);
}

pub fn on_qq_cleared() {
    let dismissed = lock().engine.on_source_cleared(MessageSourceKind::Qq, None);
    apply_output(EngineOutput {
        push: Vec::new(),
        dismiss: dismissed,
    });
}

pub fn on_im_state(
    source: &'static str,
    enabled: bool,
    health: IntegrationHealth,
    newest_flash: Option<String>,
    replaced_flash: bool,
    empty: bool,
) {
    let locale = host().locale();
    let label = im_source_label(source, locale);
    let health_key = format!("im:{source}");
    let health_entry = enabled.then(|| HealthNoticeInput {
        source_key: health_key.clone(),
        section: HealthSection::Messages,
        label: label.to_owned(),
        health,
    });
    update_health_entry(health_key, health_entry);

    if !enabled || empty || replaced_flash {
        let dismissed = lock()
            .engine
            .on_source_cleared(MessageSourceKind::Im(source), None);
        apply_output(EngineOutput {
            push: Vec::new(),
            dismiss: dismissed,
        });
        if !enabled || replaced_flash {
            return;
        }
    }
    if let Some(_flash_id) = newest_flash {
        let config = builtins::config(PLUGIN_ID);
        let policy = current_policy(source_on(&config, source));
        let msg = IncomingMessage {
            source: MessageSourceKind::Im(source),
            slot_key: source.to_owned(),
            native_alert: NativeAlert::FuyuOnly,
            source_label: label.to_owned(),
            title: label.to_owned(),
            body: im_flash_body(policy.locale),
            otp: None,
            open_target: MessageOpenTarget::Im { source },
            now_ms: now_ms(),
        };
        let output = lock().engine.on_message(msg, &policy);
        apply_output(output);
    }
}

pub fn reminder_buttons(id: &str, locale: Locale) -> Option<Vec<NotificationButton>> {
    lock()
        .engine
        .reminder_buttons(id, locale)
        .map(|items| {
            items
                .into_iter()
                .map(|(id, title)| NotificationButton { id, title })
                .collect()
        })
}

pub fn handle_custom_toast_action(id: &str, action: &str) -> bool {
    let effect = lock().engine.on_custom_action(id, action);
    match effect {
        ActionEffect::CopyOtp(code) => {
            if HOST.get().is_some() {
                host().copy_text(code);
            }
            true
        }
        _ => false,
    }
}

pub fn handle_reminder_action(has_app: bool, id: &str, action: ReminderAction) {
    let effect = lock().engine.on_action(id, action);
    match effect {
        ActionEffect::None => {}
        ActionEffect::OpenSettings(section) => {
            if has_app {
                if let Err(error) = host().open_settings_section(section.settings_section()) {
                    eprintln!("failed to open messages settings section: {error}");
                }
            }
        }
        ActionEffect::Open(target) => {
            if has_app {
                open_target(target);
            }
        }
        ActionEffect::CopyOtp(code) => {
            if has_app {
                host().copy_text(code);
            }
        }
    }
}

#[doc(hidden)]
pub fn register_test_message_for_shell(
    slot_key: &str,
    otp: Option<&str>,
    now_ms: i64,
) -> Option<crate::reminders::Reminder> {
    let policy = DeliveryPolicy {
        plugin_enabled: true,
        source_enabled: true,
        muted: false,
        yielding: false,
        island_open: false,
        otp_copy_enabled: true,
        locked: false,
        lock_screen_preview: LockScreenPreview::ShowContent,
        locale: Locale::Chinese,
    };
    let msg = IncomingMessage {
        source: MessageSourceKind::Mail,
        slot_key: slot_key.to_owned(),
        native_alert: NativeAlert::FuyuOnly,
        source_label: "邮箱".to_owned(),
        title: "Test Sender".to_owned(),
        body: "Test body".to_owned(),
        otp: otp.map(str::to_owned),
        open_target: MessageOpenTarget::Mail {
            email: slot_key.to_owned(),
        },
        now_ms,
    };
    let output = lock().engine.on_message(msg, &policy);
    output.push.into_iter().next()
}

#[doc(hidden)]
pub fn has_active_target(id: &str) -> bool {
    lock().engine.has_target(id)
}

fn open_target(target: MessageOpenTarget) {
    match target {
        MessageOpenTarget::Mail { email } => host().open_url(&mail_web_url(&email)),
        MessageOpenTarget::WeChat { chat, account } => host().open_wechat(chat, account),
        MessageOpenTarget::Im { source } => host().open_im(source),
    }
}

fn sync_auto_clear_and_wechat(settings: &Settings) {
    let config = builtins::config(PLUGIN_ID);
    let auto_clear = merged_auto_clear(&config, None, None);
    host().apply_auto_clear(auto_clear);

    let expose_ui = settings.text(WECHAT_EXPOSE_UI_KEY) == Some("true");
    let hide_taskbar = settings.text(WECHAT_HIDE_TASKBAR_BUTTON_KEY) != Some("false");
    let watch_contacts = settings
        .text(WECHAT_WATCH_CONTACTS_KEY)
        .map(parse_wechat_watch_contacts)
        .unwrap_or_default();
    let watch_allow_mentions = settings.text(WECHAT_WATCH_ALLOW_MENTIONS_KEY) != Some("false");
    host().apply_wechat_settings(
        expose_ui,
        hide_taskbar,
        watch_contacts,
        watch_allow_mentions,
    );
}

fn sync_mail_accounts(settings: &Settings) {
    if HOST.get().is_none() {
        return;
    }
    let raw = settings.text(MAIL_SETTINGS_KEY).map(str::to_owned);
    let accounts = raw.as_deref().map(parse_mail_accounts).unwrap_or_default();
    let enabled = builtins::is_enabled(PLUGIN_ID) && mail_source_on();
    if accounts.is_empty() {
        return;
    }
    let saved: Vec<(String, String, bool)> = accounts
        .into_iter()
        .map(|item| (item.email, item.host, item.enabled))
        .collect();
    let _ = std::thread::Builder::new()
        .name("fuyu-mail-restore".into())
        .spawn(move || {
            crate::mail::apply_saved_accounts(&saved, enabled);
        });
}

pub fn on_plugin_config_changed() {
    let settings = host().settings();
    sync_auto_clear_and_wechat(&settings);
    if !builtins::is_enabled(PLUGIN_ID) {
        let _ = lock().engine.clear_all();
        outlet::replace_source(MESSAGE_REMINDER_SOURCE, Vec::new());
        outlet::replace_source(HEALTH_REMINDER_SOURCE, Vec::new());
        return;
    }
    sync_mail_accounts(&settings);
}

pub fn settings_changed(keys: &BTreeSet<&'static str>) {
    let settings = host().settings();
    let wechat_changed = keys.contains(WECHAT_EXPOSE_UI_KEY)
        || keys.contains(WECHAT_HIDE_TASKBAR_BUTTON_KEY)
        || keys.contains(WECHAT_WATCH_CONTACTS_KEY)
        || keys.contains(WECHAT_WATCH_ALLOW_MENTIONS_KEY);
    if wechat_changed {
        sync_auto_clear_and_wechat(&settings);
    }
    if keys.contains(MAIL_SETTINGS_KEY) {
        sync_mail_accounts(&settings);
    }
}

pub fn init(host: Arc<dyn MessagesHost>) {
    let _ = HOST.set(host);
    let settings = self::host().settings();
    if let Some(home) = self::host().home_dir() {
        let initial = load_state(&home, &settings);
        let mut state = lock();
        state.home = Some(home);
        state.persisted = initial;
    }
    sync_auto_clear_and_wechat(&settings);
    sync_mail_accounts(&settings);
}
