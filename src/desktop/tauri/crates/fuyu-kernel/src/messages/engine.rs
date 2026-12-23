use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    integration_health::{IntegrationHealth, IntegrationHealthStatus},
    locale::Locale,
    reminders::{Reminder, ReminderAction, ReminderIcon},
};

pub const MESSAGE_REMINDER_PREFIX: &str = "msg:";
pub const HEALTH_REMINDER_PREFIX: &str = "messages.health.";
pub const MESSAGE_REMINDER_SOURCE: &str = "@messages";
pub const HEALTH_REMINDER_SOURCE: &str = "messages.health";
pub const COPY_OTP_ACTION: &str = "copy-otp";

pub const BURST_WINDOW_MS: i64 = 5_000;
pub const BURST_LIMIT_MS: i64 = 10_000;
pub const FAILURE_COUNT_THRESHOLD: u32 = 3;
pub const FAILURE_DURATION_MS: i64 = 30 * 60_000;
pub const UNREACHABLE_COUNT_THRESHOLD: u32 = 8;
const MAIL_STOPPED: [&str; 2] = ["mail.imapRefused", "mail.readCode"];
const MAX_MAIL_ACCOUNTS: usize = 5;
const MAX_TARGETS: usize = 64;

const IM_SOURCE_IDS: [&str; 8] = [
    "telegram", "discord", "whatsapp", "tim", "feishu", "dingtalk", "wecom", "line",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeAlert {
    FuyuOnly,
    NativeToast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockScreenPreview {
    ShowContent,
    HideContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageSourceKind {
    Mail,
    WeChat,
    Qq,
    Im(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HealthSection {
    Mail,
    Messages,
}

impl HealthSection {
    pub fn settings_section(self) -> &'static str {
        match self {
            Self::Mail => "mail",
            Self::Messages => "messages",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageOpenTarget {
    Mail { email: String },
    WeChat { chat: Option<String>, account: Option<String> },
    Im { source: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionEffect {
    None,
    Open(MessageOpenTarget),
    OpenSettings(HealthSection),
    CopyOtp(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingMessage {
    pub source: MessageSourceKind,
    pub slot_key: String,
    pub native_alert: NativeAlert,
    pub source_label: String,
    pub title: String,
    pub body: String,
    pub otp: Option<String>,
    pub open_target: MessageOpenTarget,
    pub now_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryPolicy {
    pub plugin_enabled: bool,
    pub source_enabled: bool,
    pub muted: bool,
    pub yielding: bool,
    pub island_open: bool,
    pub otp_copy_enabled: bool,
    pub locked: bool,
    pub lock_screen_preview: LockScreenPreview,
    pub locale: Locale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BurstTiming {
    pub burst_started_at: i64,
    pub last_arrival_at: i64,
}

pub fn next_preview_timing(
    previous: Option<BurstTiming>,
    now_ms: i64,
) -> (BurstTiming, Option<i64>) {
    let burst_started_at = match previous {
        Some(prev) if now_ms - prev.last_arrival_at <= BURST_WINDOW_MS => prev.burst_started_at,
        _ => now_ms,
    };
    let deadline = burst_started_at + BURST_LIMIT_MS;
    let expires_at = (now_ms < deadline).then(|| (now_ms + BURST_WINDOW_MS).min(deadline));
    (
        BurstTiming {
            burst_started_at,
            last_arrival_at: now_ms,
        },
        expires_at,
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiveRecord {
    source: MessageSourceKind,
    slot_key: String,
    open_target: MessageOpenTarget,
    visible_otp: Option<String>,
    count: u32,
    last_at_ms: i64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct EngineOutput {
    pub push: Vec<Reminder>,
    pub dismiss: Vec<String>,
}

#[derive(Debug, Default)]
pub struct MessageEngine {
    timings: HashMap<MessageSourceKind, BurstTiming>,
    targets: HashMap<String, ActiveRecord>,
}

pub fn hash_key(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn message_reminder_id(source: MessageSourceKind, slot_key: &str) -> String {
    match source {
        MessageSourceKind::Mail => format!("{MESSAGE_REMINDER_PREFIX}mail:{}", hash_key(slot_key)),
        MessageSourceKind::WeChat => format!("{MESSAGE_REMINDER_PREFIX}wechat:{}", hash_key(slot_key)),
        MessageSourceKind::Qq => format!("{MESSAGE_REMINDER_PREFIX}qq"),
        MessageSourceKind::Im(id) => format!("{MESSAGE_REMINDER_PREFIX}im:{id}"),
    }
}

pub fn health_reminder_id(section: HealthSection, source_key: &str) -> String {
    format!(
        "{HEALTH_REMINDER_PREFIX}{}:{}",
        section.settings_section(),
        hash_key(source_key)
    )
}

pub fn health_section_of_reminder(id: &str) -> Option<HealthSection> {
    let rest = id.strip_prefix(HEALTH_REMINDER_PREFIX)?;
    if rest.starts_with("mail:") {
        Some(HealthSection::Mail)
    } else if rest.starts_with("messages:") {
        Some(HealthSection::Messages)
    } else {
        None
    }
}

pub fn opens_on_body_click(id: &str) -> bool {
    id.starts_with(MESSAGE_REMINDER_PREFIX) || id.starts_with(HEALTH_REMINDER_PREFIX)
}

pub fn reminder_action_label(id: &str, locale: Locale) -> Option<&'static str> {
    if id.starts_with(MESSAGE_REMINDER_PREFIX) {
        return Some(match locale {
            Locale::Chinese => "打开",
            Locale::English => "Open",
        });
    }
    if id.starts_with(HEALTH_REMINDER_PREFIX) {
        return Some(match locale {
            Locale::Chinese => "前往设置",
            Locale::English => "Open settings",
        });
    }
    None
}

fn copy_code_label(code: &str, locale: Locale) -> String {
    match locale {
        Locale::Chinese => format!("复制验证码 {code}"),
        Locale::English => format!("Copy code {code}"),
    }
}

fn hidden_detail(source: MessageSourceKind, count: u32, locale: Locale) -> String {
    match (source, locale) {
        (MessageSourceKind::Mail, Locale::Chinese) => format!("收到 {count} 封新邮件"),
        (MessageSourceKind::Mail, Locale::English) => {
            if count == 1 {
                "1 new email".to_owned()
            } else {
                format!("{count} new emails")
            }
        }
        (_, Locale::Chinese) => format!("收到 {count} 条新消息"),
        (_, Locale::English) => {
            if count == 1 {
                "1 new message".to_owned()
            } else {
                format!("{count} new messages")
            }
        }
    }
}

fn format_body_with_more(body: &str, count: u32, source: MessageSourceKind, locale: Locale) -> String {
    let trimmed = body.trim();
    let base = if !trimmed.is_empty() {
        trimmed.to_owned()
    } else {
        match (source, locale) {
            (MessageSourceKind::Mail, Locale::Chinese) => "新邮件".to_owned(),
            (MessageSourceKind::Mail, Locale::English) => "New email".to_owned(),
            (_, Locale::Chinese) => "收到一条新消息".to_owned(),
            (_, Locale::English) => "New message".to_owned(),
        }
    };
    if count <= 1 {
        return base;
    }
    let more = count - 1;
    match locale {
        Locale::Chinese => format!("{base}（另有 {more} 条）"),
        Locale::English => format!("{base} (+{more} more)"),
    }
}

impl MessageEngine {
    pub fn on_message(
        &mut self,
        msg: IncomingMessage,
        policy: &DeliveryPolicy,
    ) -> EngineOutput {
        if !policy.plugin_enabled
            || !policy.source_enabled
            || policy.muted
            || policy.yielding
            || policy.island_open
            || msg.native_alert == NativeAlert::NativeToast
        {
            return EngineOutput::default();
        }
        let prev_timing = self.timings.get(&msg.source).copied();
        let (timing, expires_at) = next_preview_timing(prev_timing, msg.now_ms);
        self.timings.insert(msg.source, timing);

        let id = message_reminder_id(msg.source, &msg.slot_key);
        let hide_content =
            policy.locked && policy.lock_screen_preview == LockScreenPreview::HideContent;
        let visible_otp = if hide_content || !policy.otp_copy_enabled {
            None
        } else {
            msg.otp.filter(|code| !code.trim().is_empty())
        };

        let count = self
            .targets
            .get(&id)
            .map_or(1, |existing| existing.count.saturating_add(1));

        if self.targets.len() >= MAX_TARGETS && !self.targets.contains_key(&id) {
            if let Some(oldest) = self
                .targets
                .iter()
                .min_by_key(|(_, record)| record.last_at_ms)
                .map(|(key, _)| key.clone())
            {
                self.targets.remove(&oldest);
            }
        }

        self.targets.insert(
            id.clone(),
            ActiveRecord {
                source: msg.source,
                slot_key: msg.slot_key,
                open_target: msg.open_target,
                visible_otp,
                count,
                last_at_ms: msg.now_ms,
            },
        );

        if expires_at.is_none() && count > 1 {
            return EngineOutput::default();
        }

        let (title, detail) = if hide_content {
            (
                msg.source_label,
                hidden_detail(msg.source, count, policy.locale),
            )
        } else {
            let title = if msg.title.trim().is_empty() {
                msg.source_label
            } else {
                msg.title.trim().to_owned()
            };
            let detail = format_body_with_more(&msg.body, count, msg.source, policy.locale);
            (title, detail)
        };

        EngineOutput {
            push: vec![Reminder {
                id,
                source: MESSAGE_REMINDER_SOURCE.to_owned(),
                icon: ReminderIcon::Bell,
                title,
                detail: Some(detail),
                snoozable: true,
                completable: true,
                owner_snoozes: false,
            }],
            dismiss: Vec::new(),
        }
    }

    pub fn on_action(&mut self, id: &str, action: ReminderAction) -> ActionEffect {
        if let Some(section) = health_section_of_reminder(id) {
            return if action == ReminderAction::Complete {
                ActionEffect::OpenSettings(section)
            } else {
                ActionEffect::None
            };
        }
        if !id.starts_with(MESSAGE_REMINDER_PREFIX) {
            return ActionEffect::None;
        }
        match action {
            ReminderAction::Complete => self
                .targets
                .remove(id)
                .map_or(ActionEffect::None, |record| ActionEffect::Open(record.open_target)),
            ReminderAction::Snooze => ActionEffect::None,
            ReminderAction::Dismiss => {
                self.targets.remove(id);
                ActionEffect::None
            }
        }
    }

    pub fn on_custom_action(&mut self, id: &str, action: &str) -> ActionEffect {
        if action != COPY_OTP_ACTION || !id.starts_with(MESSAGE_REMINDER_PREFIX) {
            return ActionEffect::None;
        }
        match self.targets.remove(id).and_then(|record| record.visible_otp) {
            Some(code) => ActionEffect::CopyOtp(code),
            None => ActionEffect::None,
        }
    }

    pub fn reminder_buttons(&self, id: &str, locale: Locale) -> Option<Vec<(String, String)>> {
        if !id.starts_with(MESSAGE_REMINDER_PREFIX) {
            return None;
        }
        let otp = self.targets.get(id)?.visible_otp.as_deref()?;
        let open = match locale {
            Locale::Chinese => "打开",
            Locale::English => "Open",
        };
        let snooze = match locale {
            Locale::Chinese => "5 分钟后再提醒",
            Locale::English => "Remind me in 5 minutes",
        };
        Some(vec![
            (COPY_OTP_ACTION.to_owned(), copy_code_label(otp, locale)),
            ("complete".to_owned(), open.to_owned()),
            ("snooze".to_owned(), snooze.to_owned()),
        ])
    }

    pub fn on_source_cleared(
        &mut self,
        source: MessageSourceKind,
        slot_key: Option<&str>,
    ) -> Vec<String> {
        if slot_key.is_none() {
            self.timings.remove(&source);
        }
        let gone: Vec<String> = self
            .targets
            .iter()
            .filter(|(_, record)| {
                record.source == source
                    && slot_key.is_none_or(|wanted| record.slot_key == wanted)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in &gone {
            self.targets.remove(id);
        }
        gone
    }

    pub fn clear_all(&mut self) -> Vec<String> {
        self.timings.clear();
        let gone: Vec<String> = self.targets.keys().cloned().collect();
        self.targets.clear();
        gone
    }

    #[doc(hidden)]
    pub fn has_target(&self, id: &str) -> bool {
        self.targets.contains_key(id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthNoticeInput {
    pub source_key: String,
    pub section: HealthSection,
    pub label: String,
    pub health: IntegrationHealth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthNoticeCandidate {
    pub source_key: String,
    pub section: HealthSection,
    pub label: String,
    pub health: IntegrationHealth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthNoticeEvaluation {
    pub to_notify: Vec<HealthNoticeCandidate>,
    pub recovered_ids: Vec<String>,
    pub next_dismissed: BTreeMap<String, String>,
    pub changed: bool,
}

fn health_status_str(status: IntegrationHealthStatus) -> &'static str {
    match status {
        IntegrationHealthStatus::Ok => "ok",
        IntegrationHealthStatus::AuthFailed => "authFailed",
        IntegrationHealthStatus::NetworkFailed => "networkFailed",
        IntegrationHealthStatus::RateLimited => "rateLimited",
        IntegrationHealthStatus::ConfigError => "configError",
    }
}

fn mail_out_of_reach(entry: &HealthNoticeInput) -> bool {
    entry.section == HealthSection::Mail && entry.health.status == IntegrationHealthStatus::NetworkFailed
}

fn exceeds_failure_threshold(entry: &HealthNoticeInput, now_ms: i64) -> bool {
    let health = &entry.health;
    if health.status == IntegrationHealthStatus::Ok {
        return false;
    }
    let lasted = health
        .first_failure_at
        .is_some_and(|first| now_ms.saturating_sub(first) >= FAILURE_DURATION_MS);
    if mail_out_of_reach(entry) {
        return lasted && health.consecutive_failures >= UNREACHABLE_COUNT_THRESHOLD;
    }
    lasted
        || health.consecutive_failures >= FAILURE_COUNT_THRESHOLD
        || health.error_code.as_deref().is_some_and(|code| MAIL_STOPPED.contains(&code))
}

fn failure_notice_signature(entry: &HealthNoticeInput) -> String {
    let health = &entry.health;
    let code = if mail_out_of_reach(entry) { None } else { health.error_code.as_deref() };
    format!(
        "{}|{}|{}|{}",
        entry.source_key,
        health_status_str(health.status),
        code.unwrap_or(""),
        health.first_failure_at.unwrap_or(0)
    )
}

pub fn forget_health_entry(
    entries: &mut BTreeMap<String, HealthNoticeInput>,
    dismissed: &mut BTreeMap<String, String>,
    source_key: &str,
) -> Option<String> {
    let gone = entries.remove(source_key)?;
    dismissed.remove(source_key)?;
    Some(health_reminder_id(gone.section, source_key))
}

pub fn evaluate_health_notices(
    entries: &[HealthNoticeInput],
    now_ms: i64,
    dismissed: &BTreeMap<String, String>,
) -> HealthNoticeEvaluation {
    let mut next_dismissed = dismissed.clone();
    let mut changed = false;
    let mut to_notify = Vec::new();
    let mut recovered_ids = Vec::new();

    for entry in entries {
        if entry.health.status == IntegrationHealthStatus::Ok {
            if next_dismissed.remove(&entry.source_key).is_some() {
                changed = true;
                recovered_ids.push(health_reminder_id(entry.section, &entry.source_key));
            }
            continue;
        }
        if !exceeds_failure_threshold(entry, now_ms) {
            continue;
        }
        let signature = failure_notice_signature(entry);
        if next_dismissed.get(&entry.source_key) == Some(&signature) {
            continue;
        }
        next_dismissed.insert(entry.source_key.clone(), signature);
        changed = true;
        to_notify.push(HealthNoticeCandidate {
            source_key: entry.source_key.clone(),
            section: entry.section,
            label: entry.label.clone(),
            health: entry.health.clone(),
        });
    }

    HealthNoticeEvaluation {
        to_notify,
        recovered_ids,
        next_dismissed,
        changed,
    }
}

pub fn format_health_reminder(candidate: &HealthNoticeCandidate, locale: Locale) -> Reminder {
    let status_label = match (candidate.health.status, locale) {
        (IntegrationHealthStatus::Ok, Locale::Chinese) => "正常",
        (IntegrationHealthStatus::AuthFailed, Locale::Chinese) => "授权已失效",
        (IntegrationHealthStatus::NetworkFailed, Locale::Chinese) => "网络连接失败",
        (IntegrationHealthStatus::RateLimited, Locale::Chinese) => "请求过于频繁",
        (IntegrationHealthStatus::ConfigError, Locale::Chinese) => "配置有误",
        (IntegrationHealthStatus::Ok, Locale::English) => "OK",
        (IntegrationHealthStatus::AuthFailed, Locale::English) => "Authorization expired",
        (IntegrationHealthStatus::NetworkFailed, Locale::English) => "Network failed",
        (IntegrationHealthStatus::RateLimited, Locale::English) => "Rate limited",
        (IntegrationHealthStatus::ConfigError, Locale::English) => "Config error",
    };
    let failures = candidate.health.consecutive_failures.max(1);
    let title = match locale {
        Locale::Chinese => format!("{} 连接异常", candidate.label),
        Locale::English => format!("{} connection issue", candidate.label),
    };
    let detail = match locale {
        Locale::Chinese => format!("{status_label}（已连续失败 {failures} 次）"),
        Locale::English => format!("{status_label} ({failures} failures in a row)"),
    };
    Reminder {
        id: health_reminder_id(candidate.section, &candidate.source_key),
        source: HEALTH_REMINDER_SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title,
        detail: Some(detail),
        snoozable: false,
        completable: true,
        owner_snoozes: false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedMailAccount {
    pub email: String,
    #[serde(default)]
    pub host: String,
    pub enabled: bool,
}

fn parse_single_mail_account(value: &Value) -> Option<SavedMailAccount> {
    let obj = value.as_object()?;
    let email = obj.get("email")?.as_str()?.trim().to_ascii_lowercase();
    if email.is_empty() {
        return None;
    }
    let enabled = obj.get("enabled")?.as_bool()?;
    let host = obj
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    Some(SavedMailAccount { email, host, enabled })
}

pub fn parse_mail_accounts(raw: &str) -> Vec<SavedMailAccount> {
    let Ok(stored) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(obj) = stored.as_object() else {
        return Vec::new();
    };
    let candidates: Vec<&Value> = match obj.get("accounts").and_then(Value::as_array) {
        Some(list) => list.iter().collect(),
        None => vec![&stored],
    };
    let mut seen = HashSet::new();
    let mut accounts = Vec::new();
    for candidate in candidates {
        let Some(next) = parse_single_mail_account(candidate) else {
            continue;
        };
        if !seen.insert(next.email.clone()) {
            continue;
        }
        accounts.push(next);
        if accounts.len() == MAX_MAIL_ACCOUNTS {
            break;
        }
    }
    accounts
}

fn is_watch_separator(ch: char) -> bool {
    matches!(ch, '\r' | '\n' | ',' | '，' | '、')
}

pub fn parse_wechat_watch_contacts(raw: &str) -> Vec<String> {
    let Ok(parsed) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let push_parts = |text: &str, out: &mut Vec<String>, seen: &mut HashSet<String>| {
        for part in text.split(is_watch_separator) {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            if seen.insert(trimmed.to_lowercase()) {
                out.push(trimmed.to_owned());
            }
        }
    };
    match parsed {
        Value::String(text) => push_parts(&text, &mut out, &mut seen),
        Value::Array(entries) => {
            for entry in entries {
                if let Value::String(text) = entry {
                    push_parts(&text, &mut out, &mut seen);
                }
            }
        }
        _ => {}
    }
    out
}

pub fn merged_auto_clear(
    config: &Map<String, Value>,
    legacy_qq: Option<&str>,
    legacy_wechat: Option<&str>,
) -> bool {
    if let Some(Value::Bool(value)) = config.get("autoClear") {
        return *value;
    }
    let qq = legacy_qq != Some("false");
    let wechat = legacy_wechat != Some("false");
    let im_all = IM_SOURCE_IDS.iter().all(|id| {
        let key = format!("{id}AutoClear");
        !matches!(config.get(&key), Some(Value::Bool(false)))
    });
    qq && wechat && im_all
}

pub fn otp_copy_enabled(config: &Map<String, Value>) -> bool {
    !matches!(config.get("otpCopy"), Some(Value::Bool(false)))
}

pub fn mail_web_url(email: &str) -> String {
    let domain = email
        .trim()
        .to_ascii_lowercase()
        .split_once('@')
        .map(|(_, d)| d.to_owned())
        .filter(|d| {
            d.contains('.')
                && d.split('.').all(|part| {
                    !part.is_empty()
                        && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                })
        });
    match domain.as_deref() {
        None | Some("qq.com" | "foxmail.com" | "vip.qq.com") => "https://mail.qq.com/".to_owned(),
        Some(other) => format!("https://mail.{other}/"),
    }
}

pub fn im_source_label(source: &str, locale: Locale) -> &'static str {
    match (source, locale) {
        ("telegram", _) => "Telegram",
        ("discord", _) => "Discord",
        ("whatsapp", _) => "WhatsApp",
        ("tim", _) => "TIM",
        ("feishu", Locale::Chinese) => "飞书",
        ("feishu", Locale::English) => "Feishu",
        ("dingtalk", Locale::Chinese) => "钉钉",
        ("dingtalk", Locale::English) => "DingTalk",
        ("wecom", Locale::Chinese) => "企业微信",
        ("wecom", Locale::English) => "WeCom",
        ("line", _) => "LINE",
        _ => "IM",
    }
}
