use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::engine::{
    evaluate_health_notices, forget_health_entry, format_health_reminder, health_reminder_id, im_source_label,
    mail_web_url, merged_auto_clear, message_reminder_id, next_preview_timing, opens_on_body_click,
    otp_copy_enabled, parse_mail_accounts, parse_wechat_watch_contacts, reminder_action_label,
    ActionEffect, DeliveryPolicy, HealthNoticeInput, HealthSection, IncomingMessage,
    LockScreenPreview, MessageEngine, MessageOpenTarget, MessageSourceKind, NativeAlert,
    SavedMailAccount, BURST_LIMIT_MS, BURST_WINDOW_MS, COPY_OTP_ACTION, FAILURE_DURATION_MS,
    HEALTH_REMINDER_SOURCE, MESSAGE_REMINDER_SOURCE,
};
use crate::{
    integration_health::{IntegrationHealth, IntegrationHealthStatus},
    locale::Locale,
    reminders::ReminderAction,
};

fn closed_policy() -> DeliveryPolicy {
    DeliveryPolicy {
        plugin_enabled: true,
        source_enabled: true,
        muted: false,
        yielding: false,
        island_open: false,
        otp_copy_enabled: true,
        locked: false,
        lock_screen_preview: LockScreenPreview::ShowContent,
        locale: Locale::Chinese,
    }
}

fn sample_mail(now_ms: i64, otp: Option<&str>) -> IncomingMessage {
    IncomingMessage {
        source: MessageSourceKind::Mail,
        slot_key: "tester@example.invalid".into(),
        native_alert: NativeAlert::FuyuOnly,
        source_label: "邮箱".into(),
        title: "Example Sender".into(),
        body: "Sample subject line".into(),
        otp: otp.map(str::to_owned),
        open_target: MessageOpenTarget::Mail {
            email: "tester@example.invalid".into(),
        },
        now_ms,
    }
}

#[test]
fn closed_island_delivers_fuyu_only_sources_and_skips_native_toasts_and_open_island() {
    let mut engine = MessageEngine::default();
    let policy = closed_policy();

    let mail = engine.on_message(sample_mail(1_000, None), &policy);
    assert_eq!(mail.push.len(), 1);
    assert_eq!(mail.push[0].source, MESSAGE_REMINDER_SOURCE);
    assert!(mail.push[0].completable);
    assert!(mail.push[0].snoozable);
    assert!(opens_on_body_click(&mail.push[0].id));
    assert_eq!(reminder_action_label(&mail.push[0].id, Locale::Chinese), Some("打开"));
    assert_eq!(reminder_action_label(&mail.push[0].id, Locale::English), Some("Open"));

    let mut native_toast = sample_mail(2_000, None);
    native_toast.source = MessageSourceKind::Qq;
    native_toast.native_alert = NativeAlert::NativeToast;
    assert!(engine.on_message(native_toast, &policy).push.is_empty());

    let open_island = DeliveryPolicy { island_open: true, ..policy };
    assert!(engine.on_message(sample_mail(3_000, None), &open_island).push.is_empty());

    let muted = DeliveryPolicy { muted: true, ..policy };
    assert!(engine.on_message(sample_mail(4_000, None), &muted).push.is_empty());

    let yielding = DeliveryPolicy { yielding: true, ..policy };
    assert!(engine.on_message(sample_mail(5_000, None), &yielding).push.is_empty());
}

#[test]
fn burst_timing_coalesces_messages_and_throttles_after_burst_limit() {
    let (t1, e1) = next_preview_timing(None, 1_000);
    assert_eq!(e1, Some(1_000 + BURST_WINDOW_MS));
    let (t2, e2) = next_preview_timing(Some(t1), 5_000);
    assert_eq!(e2, Some(10_000));
    let (t3, e3) = next_preview_timing(Some(t2), 9_000);
    assert_eq!(e3, Some(1_000 + BURST_LIMIT_MS));
    let (_, e4) = next_preview_timing(Some(t3), 1_000 + BURST_LIMIT_MS);
    assert_eq!(e4, None);

    let mut engine = MessageEngine::default();
    let policy = closed_policy();
    let first = engine.on_message(sample_mail(1_000, None), &policy);
    assert_eq!(first.push.len(), 1);
    assert_eq!(first.push[0].detail.as_deref(), Some("Sample subject line"));

    let second = engine.on_message(sample_mail(3_000, None), &policy);
    assert_eq!(second.push.len(), 1);
    assert_eq!(second.push[0].id, first.push[0].id);
    assert_eq!(second.push[0].detail.as_deref(), Some("Sample subject line（另有 1 条）"));

    let _ = engine.on_message(sample_mail(7_000, None), &policy);
    let throttled = engine.on_message(sample_mail(11_000, None), &policy);
    assert!(throttled.push.is_empty());

    let fresh_burst = engine.on_message(sample_mail(17_000, None), &policy);
    assert_eq!(fresh_burst.push.len(), 1);
}

#[test]
fn actions_handle_complete_snooze_dismiss_and_copy_otp() {
    let mut engine = MessageEngine::default();
    let policy = closed_policy();

    let out = engine.on_message(sample_mail(1_000, Some("418209")), &policy);
    let id = out.push[0].id.clone();
    let buttons = engine.reminder_buttons(&id, Locale::Chinese).unwrap();
    assert_eq!(buttons.len(), 3);
    assert_eq!(buttons[0], (COPY_OTP_ACTION.to_owned(), "复制验证码 418209".to_owned()));
    assert_eq!(buttons[1].0, "complete");
    assert_eq!(buttons[2].0, "snooze");

    assert_eq!(engine.on_action(&id, ReminderAction::Snooze), ActionEffect::None);
    assert!(engine.has_target(&id), "snooze must keep open target and OTP for the returning toast");

    assert_eq!(
        engine.on_custom_action(&id, COPY_OTP_ACTION),
        ActionEffect::CopyOtp("418209".into())
    );
    assert!(!engine.has_target(&id));

    let out2 = engine.on_message(sample_mail(20_000, None), &policy);
    let id2 = out2.push[0].id.clone();
    assert!(engine.reminder_buttons(&id2, Locale::Chinese).is_none());
    assert_eq!(
        engine.on_action(&id2, ReminderAction::Complete),
        ActionEffect::Open(MessageOpenTarget::Mail {
            email: "tester@example.invalid".into(),
        })
    );
    assert!(!engine.has_target(&id2));

    let out3 = engine.on_message(sample_mail(40_000, None), &policy);
    let id3 = out3.push[0].id.clone();
    assert_eq!(engine.on_action(&id3, ReminderAction::Dismiss), ActionEffect::None);
    assert!(!engine.has_target(&id3));
}

#[test]
fn lock_screen_hides_sender_body_and_otp_when_os_disallows_content() {
    let mut engine = MessageEngine::default();
    let hidden_policy = DeliveryPolicy {
        locked: true,
        lock_screen_preview: LockScreenPreview::HideContent,
        locale: Locale::Chinese,
        ..closed_policy()
    };

    let out = engine.on_message(sample_mail(1_000, Some("418209")), &hidden_policy);
    let reminder = &out.push[0];
    assert_eq!(reminder.title, "邮箱");
    assert_eq!(reminder.detail.as_deref(), Some("收到 1 封新邮件"));
    assert!(!reminder.title.contains("Example Sender"));
    assert!(!reminder.detail.as_deref().unwrap_or("").contains("Sample subject"));
    assert!(!reminder.id.contains("tester@example.invalid"));
    assert!(engine.reminder_buttons(&reminder.id, Locale::Chinese).is_none());

    let shown_policy = DeliveryPolicy {
        locked: true,
        lock_screen_preview: LockScreenPreview::ShowContent,
        locale: Locale::English,
        ..closed_policy()
    };
    let mut engine2 = MessageEngine::default();
    let shown = engine2.on_message(sample_mail(1_000, Some("418209")), &shown_policy);
    assert_eq!(shown.push[0].title, "Example Sender");
    assert_eq!(shown.push[0].detail.as_deref(), Some("Sample subject line"));
    assert!(engine2.reminder_buttons(&shown.push[0].id, Locale::English).is_some());
}

#[test]
fn clearing_a_source_dismisses_only_its_active_reminders() {
    let mut engine = MessageEngine::default();
    let policy = closed_policy();
    let mail = engine.on_message(sample_mail(1_000, None), &policy);
    let wechat = engine.on_message(
        IncomingMessage {
            source: MessageSourceKind::WeChat,
            slot_key: "room-a".into(),
            native_alert: NativeAlert::FuyuOnly,
            source_label: "微信".into(),
            title: "Contact A".into(),
            body: "Ping".into(),
            otp: None,
            open_target: MessageOpenTarget::WeChat {
                chat: Some("room-a".into()),
                account: None,
            },
            now_ms: 2_000,
        },
        &policy,
    );
    let dismissed = engine.on_source_cleared(MessageSourceKind::WeChat, None);
    assert_eq!(dismissed, vec![wechat.push[0].id.clone()]);
    assert!(engine.has_target(&mail.push[0].id));
    assert!(!engine.has_target(&wechat.push[0].id));
    assert_eq!(
        message_reminder_id(MessageSourceKind::Im("tim"), "tim"),
        "msg:im:tim"
    );
}

#[test]
fn health_notices_trigger_after_threshold_dedupe_and_recover() {
    let mut dismissed = BTreeMap::new();
    let entry = HealthNoticeInput {
        source_key: "mail:tester@example.invalid".into(),
        section: HealthSection::Mail,
        label: "tester@example.invalid".into(),
        health: IntegrationHealth {
            status: IntegrationHealthStatus::NetworkFailed,
            last_success_at: None,
            first_failure_at: Some(1_000),
            consecutive_failures: 11,
            error_code: Some("mail.connect".into()),
        },
    };
    let below = evaluate_health_notices(std::slice::from_ref(&entry), 2_000, &dismissed);
    assert!(below.to_notify.is_empty());

    let by_duration = evaluate_health_notices(
        std::slice::from_ref(&entry),
        1_000 + FAILURE_DURATION_MS,
        &dismissed,
    );
    assert_eq!(by_duration.to_notify.len(), 1);
    let reminder = format_health_reminder(&by_duration.to_notify[0], Locale::Chinese);
    assert_eq!(reminder.source, HEALTH_REMINDER_SOURCE);
    assert!(reminder.completable && !reminder.snoozable);
    assert!(opens_on_body_click(&reminder.id));
    assert_eq!(reminder_action_label(&reminder.id, Locale::Chinese), Some("前往设置"));
    assert_eq!(reminder_action_label(&reminder.id, Locale::English), Some("Open settings"));
    assert_eq!(
        MessageEngine::default().on_action(&reminder.id, ReminderAction::Complete),
        ActionEffect::OpenSettings(HealthSection::Mail)
    );
    dismissed = by_duration.next_dismissed;

    let key = entry.source_key.clone();
    let mut shown = BTreeMap::from([(key.clone(), entry.clone())]);
    let mut after_removal = dismissed.clone();
    assert_eq!(forget_health_entry(&mut shown, &mut after_removal, &key), Some(reminder.id.clone()));
    assert!(shown.is_empty() && after_removal.is_empty());
    let mut kept = dismissed.clone();
    assert_eq!(forget_health_entry(&mut shown, &mut kept, &key), None);
    assert_eq!(kept, dismissed, "a source not seen since the start keeps what was dismissed");

    let repeat = evaluate_health_notices(
        std::slice::from_ref(&entry),
        1_000 + FAILURE_DURATION_MS + 5_000,
        &dismissed,
    );
    assert!(repeat.to_notify.is_empty());

    let recovered_entry = HealthNoticeInput {
        health: IntegrationHealth::default(),
        ..entry
    };
    let recovered = evaluate_health_notices(&[recovered_entry], 9_999_999, &dismissed);
    assert!(recovered.changed);
    assert_eq!(
        recovered.recovered_ids,
        vec![health_reminder_id(HealthSection::Mail, "mail:tester@example.invalid")]
    );
}

fn mail_failing(status: IntegrationHealthStatus, code: &str, failures: u32) -> HealthNoticeInput {
    HealthNoticeInput {
        source_key: "mail:tester@example.invalid".into(),
        section: HealthSection::Mail,
        label: "tester@example.invalid".into(),
        health: IntegrationHealth {
            status,
            last_success_at: Some(0),
            first_failure_at: Some(1_000),
            consecutive_failures: failures,
            error_code: Some(code.into()),
        },
    }
}

#[test]
fn a_mail_server_out_of_reach_is_reported_once_and_only_after_a_while() {
    use IntegrationHealthStatus::NetworkFailed;

    let none = BTreeMap::new();
    let notify = |entry: HealthNoticeInput, now: i64, seen: &BTreeMap<String, String>| evaluate_health_notices(&[entry], now, seen);
    assert!(notify(mail_failing(NetworkFailed, "mail.dns", 3), 21_000, &none).to_notify.is_empty());
    assert!(notify(mail_failing(NetworkFailed, "mail.dns", 9), 20 * 60_000, &none).to_notify.is_empty());
    let after_sleep = notify(mail_failing(NetworkFailed, "mail.dns", 3), 8 * 60 * 60_000, &none);
    assert!(after_sleep.to_notify.is_empty());

    let long = notify(mail_failing(NetworkFailed, "mail.dns", 11), 1_000 + FAILURE_DURATION_MS, &none);
    assert_eq!(long.to_notify.len(), 1);
    let reworded = notify(mail_failing(NetworkFailed, "mail.portBlocked", 12), 2_000 + FAILURE_DURATION_MS, &long.next_dismissed);
    assert!(reworded.to_notify.is_empty());
}

#[test]
fn a_refused_mail_login_is_reported_at_once_because_it_is_not_tried_again() {
    let refused = mail_failing(IntegrationHealthStatus::AuthFailed, "mail.imapRefused", 1);
    let first = evaluate_health_notices(std::slice::from_ref(&refused), 1_000, &BTreeMap::new());
    assert_eq!(first.to_notify.len(), 1);
    assert!(evaluate_health_notices(&[refused], 60_000, &first.next_dismissed).to_notify.is_empty());
}

#[test]
fn a_proxy_that_wants_a_login_is_reported_after_three_tries() {
    let entry = |failures| mail_failing(IntegrationHealthStatus::AuthFailed, "mail.proxyAuth", failures);
    assert!(evaluate_health_notices(&[entry(2)], 6_000, &BTreeMap::new()).to_notify.is_empty());
    assert_eq!(evaluate_health_notices(&[entry(3)], 21_000, &BTreeMap::new()).to_notify.len(), 1);
}

#[test]
fn chat_sources_that_cannot_be_read_keep_the_short_threshold() {
    let chat = HealthNoticeInput {
        source_key: "im:feishu".into(),
        section: HealthSection::Messages,
        ..mail_failing(IntegrationHealthStatus::NetworkFailed, "im.pollFailed", 3)
    };
    assert_eq!(evaluate_health_notices(&[chat], 121_000, &BTreeMap::new()).to_notify.len(), 1);
}

#[test]
fn settings_parsers_and_helpers_match_frontend_rules() {
    let accounts = parse_mail_accounts(
        r#"{"accounts":[{"email":" User@Example.Invalid ","host":"imap.example.invalid","enabled":true},{"email":"user@example.invalid","host":"dup","enabled":false}]}"#,
    );
    assert_eq!(
        accounts,
        vec![SavedMailAccount {
            email: "user@example.invalid".into(),
            host: "imap.example.invalid".into(),
            enabled: true,
        }]
    );
    assert_eq!(
        parse_wechat_watch_contacts(r#"["Alice, Bob","alice、Carol"]"#),
        vec!["Alice", "Bob", "Carol"]
    );

    let mut cfg = Map::new();
    assert!(merged_auto_clear(&cfg, None, None));
    assert!(!merged_auto_clear(&cfg, Some("false"), None));
    cfg.insert("autoClear".into(), Value::Bool(true));
    assert!(merged_auto_clear(&cfg, Some("false"), Some("false")));
    assert!(otp_copy_enabled(&cfg));
    cfg.insert("otpCopy".into(), json!(false));
    assert!(!otp_copy_enabled(&cfg));

    assert_eq!(mail_web_url("u@qq.com"), "https://mail.qq.com/");
    assert_eq!(mail_web_url("u@example.invalid"), "https://mail.example.invalid/");
    assert_eq!(im_source_label("feishu", Locale::Chinese), "飞书");
    assert_eq!(im_source_label("feishu", Locale::English), "Feishu");
}
