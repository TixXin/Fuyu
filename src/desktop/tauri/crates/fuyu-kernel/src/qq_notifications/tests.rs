use super::{
    history::{NotificationBuffer, MAX_ITEMS},
    is_diagnostic, notification_diagnostics, MonitorState, NotificationSnapshot, NotificationStatus,
    QQNotification,
};

fn notice(id: u32, body: &str) -> QQNotification {
    QQNotification {
        id: id.to_string(),
        title: "QQ".into(),
        body: body.into(),
        created_at: id as i64,
        unread: None,
    }
}

#[test]
fn diagnostic_reports_never_include_chat_content() {
    let snapshot = NotificationSnapshot {
        items: vec![QQNotification {
            id: "private-id".into(),
            title: "private-sender".into(),
            body: "private-message".into(),
            created_at: 123,
            unread: None,
        }],
        ..Default::default()
    };
    let report = notification_diagnostics(&snapshot);
    assert_eq!(report["itemCount"], 1);
    assert!(!report.to_string().contains("private-"));
    assert!(report.get("items").is_none());
}

#[test]
fn notification_serialization_and_diagnostic_keys_stay_aligned_across_platforms() {
    let toast = notice(1, "hello");
    let toast_json = serde_json::to_value(&toast).unwrap();
    assert!(toast_json.get("unread").is_none());

    let badge = QQNotification {
        id: "qq-badge-5".into(),
        title: "QQ".into(),
        body: String::new(),
        created_at: 5,
        unread: Some(3),
    };
    let badge_json = serde_json::to_value(&badge).unwrap();
    assert_eq!(badge_json["unread"], 3);

    let snapshot = NotificationSnapshot {
        revision: 1,
        enabled: true,
        status: NotificationStatus::Listening,
        items: vec![badge],
        error: None,
    };
    let report = notification_diagnostics(&snapshot);
    let keys = report.as_object().unwrap();
    assert_eq!(keys.len(), 4);
    assert_eq!(report["enabled"], true);
    assert_eq!(report["status"], "listening");
    assert!(report["error"].is_null());
    assert_eq!(report["itemCount"], 1);
    assert!(report.get("items").is_none());
}

#[test]
fn bringing_qq_forward_forgets_only_what_arrived_before_it() {
    let item = |id: &str, created_at| QQNotification {
        id: id.into(),
        title: "QQ".into(),
        body: String::new(),
        created_at,
        unread: None,
    };
    let mut state = MonitorState::default();
    state.snapshot.enabled = true;
    state.buffer.items = vec![item("b", 3000), item("a", 1000)];
    state.snapshot.items = state.buffer.items.clone();
    assert!(!state.forget_seen(2000), "nothing is forgotten while auto clear is off");
    state.auto_clear = true;
    assert!(state.forget_seen(2000));
    let left: Vec<_> = state.snapshot.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(left, ["b"], "a notification that arrived after QQ came forward stays");
    assert_eq!(state.buffer.items.len(), 1);
    assert!(!state.forget_seen(2500));
    state.snapshot.enabled = false;
    assert!(!state.forget_seen(4000));
}

#[test]
fn startup_notifications_do_not_replay_and_new_messages_are_deduplicated() {
    let mut buffer = NotificationBuffer::default();
    assert_eq!(buffer.sync(vec![notice(1, "existing")]), None);
    assert!(buffer.items.is_empty());
    let current = vec![notice(1, "existing"), notice(2, "new")];
    assert_eq!(buffer.sync(current.clone()), Some("2".into()));
    assert_eq!(buffer.sync(current), None);
    assert_eq!(buffer.items, vec![notice(2, "new")]);
}
#[test]
fn updated_notifications_replace_content_without_increasing_count() {
    let mut buffer = NotificationBuffer::default();
    buffer.sync(vec![]);
    buffer.sync(vec![notice(1, "first")]);
    assert_eq!(buffer.sync(vec![notice(1, "updated")]), Some("1".into()));
    assert_eq!(buffer.items, vec![notice(1, "updated")]);
}
#[test]
fn clearing_history_does_not_redisplay_unchanged_system_notifications() {
    let mut buffer = NotificationBuffer::default();
    buffer.sync(vec![]);
    let current = vec![notice(1, "new")];
    buffer.sync(current.clone());
    buffer.items.clear();
    assert_eq!(buffer.sync(current), None);
    assert!(buffer.items.is_empty());
}
#[test]
fn notification_history_is_bounded_and_keeps_latest_first() {
    let mut buffer = NotificationBuffer::default();
    buffer.sync(vec![]);
    buffer.sync((1..=25).map(|id| notice(id, "new")).collect());
    assert_eq!(buffer.items.len(), MAX_ITEMS);
    assert_eq!(buffer.items.first().unwrap().id, "25");
    assert_eq!(buffer.items.last().unwrap().id, "6");
}

#[test]
fn the_repair_test_toast_is_skipped_under_its_new_and_old_titles() {
    let toast = |title: &str, body: &str| vec![title.to_string(), body.to_string()];
    let english = "Local channel test; this is not a chat message.";
    assert!(is_diagnostic(&toast("Fuyu QQ notification diagnostic", english)));
    assert!(is_diagnostic(&toast("FocuSD QQ notification diagnostic", english)));
    assert!(is_diagnostic(&toast("FocuSD QQ 通知诊断", "这是本机通道测试，不是聊天消息。")));
    assert!(!is_diagnostic(&toast("Fuyu QQ notification diagnostic", "hi")));
    assert!(!is_diagnostic(&toast("Alice", english)));
    assert!(!is_diagnostic(&[]));
}
