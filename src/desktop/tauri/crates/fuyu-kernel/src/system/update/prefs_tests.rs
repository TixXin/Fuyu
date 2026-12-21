use std::collections::HashSet;

use super::*;

const HOUR_MS: i64 = 3_600_000;

fn sample_snapshot() -> UpdateSnapshot {
    UpdateSnapshot {
        revision: 1,
        stage: Stage::Latest,
        operation: OperationKind::Upgrade,
        next_version: String::new(),
        notes: String::new(),
        downloaded: 0,
        total: 0,
        detail: String::new(),
        last_checked_at: Some(HOUR_MS),
        last_attempt_at: Some(HOUR_MS),
        channel: Some("stable".into()),
        started_at: 1_000,
        launched_at_startup: false,
        check_failures: 0,
        download_source: None,
        error_kind: None,
    }
}

#[test]
fn prefs_parsing_matches_legacy_defaults_and_clamps_bad_fields() {
    let now = HOUR_MS * 10;
    assert_eq!(parse_update_prefs(None, now), UpdatePrefs::default());
    let parsed = parse_update_prefs(Some(r#"{"autoCheck":false,"skippedVersion":"0.3.1","lastCheckedAt":5}"#), now);
    assert_eq!(parsed, UpdatePrefs { auto_check: false, skipped_version: Some("0.3.1".into()), last_checked_at: Some(5), ..UpdatePrefs::default() });
    for bad in ["0", "-1", "2", r#""6""#] {
        let json = format!(r#"{{"checkIntervalHours":{bad}}}"#);
        assert_eq!(parse_update_prefs(Some(&json), now).check_interval_hours, 1);
    }
    for good in [1u32, 6, 12, 24] {
        let json = format!(r#"{{"checkIntervalHours":{good}}}"#);
        assert_eq!(parse_update_prefs(Some(&json), now).check_interval_hours, good);
    }
    assert_eq!(parse_update_prefs(Some(r#"{"lastCheckedAt":-1}"#), now).last_checked_at, None);
    let future = format!(r#"{{"lastCheckedAt":{}}}"#, now + HOUR_MS);
    assert_eq!(parse_update_prefs(Some(&future), now).last_checked_at, None);
    assert_eq!(parse_update_prefs(Some(r#"{"autoUpdate":"always"}"#), now).auto_update, AutoUpdateMode::Download);
    assert_eq!(parse_update_prefs(Some(r#"{"autoUpdate":"install"}"#), now).auto_update, AutoUpdateMode::Install);
    assert_eq!(normalize_update_channel(None, "0.3.5"), UpdateChannel::Stable);
    assert_eq!(normalize_update_channel(None, "0.3.5-beta.1"), UpdateChannel::Beta);
    assert_eq!(normalize_update_channel(Some("stable"), "0.3.5-beta.1"), UpdateChannel::Stable);
}

#[test]
fn schedule_deadlines_match_typescript_for_startup_intervals_and_backoff() {
    let mut prefs = UpdatePrefs { check_interval_hours: 6, ..UpdatePrefs::default() };
    let mut snapshot = sample_snapshot();
    for hours in [1u32, 6, 12, 24] {
        prefs.check_interval_hours = hours;
        assert_eq!(next_update_check_at(&prefs, &snapshot, HOUR_MS), Some(HOUR_MS + i64::from(hours) * HOUR_MS));
    }
    prefs.check_interval_hours = 6;
    snapshot.last_checked_at = None;
    assert_eq!(next_update_check_at(&prefs, &snapshot, HOUR_MS), Some(21_000));
    snapshot.launched_at_startup = true;
    assert_eq!(next_update_check_at(&prefs, &snapshot, HOUR_MS), Some(1_000 + AUTOSTART_DELAY_MS));

    snapshot.launched_at_startup = false;
    snapshot.last_checked_at = Some(HOUR_MS * 2);
    snapshot.started_at = HOUR_MS;
    assert_eq!(next_update_check_at(&prefs, &snapshot, 500), Some(500));

    snapshot = sample_snapshot();
    snapshot.stage = Stage::Error;
    for (failures, delay) in [(1, 60_000), (2, 300_000), (3, 900_000), (4, 6 * HOUR_MS)] {
        snapshot.check_failures = failures;
        assert_eq!(next_update_check_at(&prefs, &snapshot, HOUR_MS), Some(HOUR_MS + delay));
    }
    for busy in [Stage::Checking, Stage::Downloading, Stage::Installing, Stage::Done] {
        snapshot.stage = busy;
        assert_eq!(next_update_check_at(&prefs, &snapshot, HOUR_MS), None);
    }
    snapshot.stage = Stage::Available;
    prefs.auto_check = false;
    assert_eq!(next_update_check_at(&prefs, &snapshot, HOUR_MS), None);
}

#[test]
fn auto_download_respects_portable_metered_skipped_off_and_once_per_version() {
    let mut prefs = UpdatePrefs::default();
    let mut snapshot = sample_snapshot();
    snapshot.stage = Stage::Available;
    snapshot.next_version = "0.3.20".into();
    let mut tried = HashSet::new();

    assert_eq!(
        should_auto_download(&prefs, &snapshot, UpdateChannel::Stable, false, false, &tried),
        Some(("0.3.20".into(), "stable".into()))
    );
    assert_eq!(should_auto_download(&prefs, &snapshot, UpdateChannel::Stable, true, false, &tried), None);
    assert_eq!(should_auto_download(&prefs, &snapshot, UpdateChannel::Stable, false, true, &tried), None);

    tried.insert("stable:0.3.20".into());
    assert_eq!(should_auto_download(&prefs, &snapshot, UpdateChannel::Stable, false, false, &tried), None);
    tried.clear();

    prefs.auto_update = AutoUpdateMode::Off;
    assert_eq!(should_auto_download(&prefs, &snapshot, UpdateChannel::Stable, false, false, &tried), None);
    prefs.auto_update = AutoUpdateMode::Download;
    prefs.skipped_version = Some("0.3.20".into());
    assert_eq!(should_auto_download(&prefs, &snapshot, UpdateChannel::Stable, false, false, &tried), None);
}

#[test]
fn auto_install_works_without_island_and_blocks_while_agents_are_busy() {
    let prefs = UpdatePrefs { auto_update: AutoUpdateMode::Install, ..UpdatePrefs::default() };
    let mut snapshot = sample_snapshot();
    snapshot.stage = Stage::Ready;
    snapshot.next_version = "0.3.20".into();

    let idle_headless = IdleInstallCheck {
        portable: false,
        backup_failed: None,
        island_open: false,
        island_expanded: true,
        agents_busy: false,
        session_locked: false,
        idle_seconds: Some(IDLE_INSTALL_SECONDS),
        fullscreen_active: false,
    };
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, idle_headless),
        Some(("0.3.20".into(), "stable".into()))
    );
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, IdleInstallCheck { agents_busy: true, ..idle_headless }),
        None
    );
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, IdleInstallCheck { island_open: true, island_expanded: true, ..idle_headless }),
        None
    );
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, IdleInstallCheck { idle_seconds: Some(IDLE_INSTALL_SECONDS - 1), ..idle_headless }),
        None
    );
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, IdleInstallCheck { session_locked: true, idle_seconds: Some(0), ..idle_headless }),
        Some(("0.3.20".into(), "stable".into()))
    );
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, IdleInstallCheck { fullscreen_active: true, ..idle_headless }),
        None
    );
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, IdleInstallCheck { backup_failed: Some("0.3.20"), ..idle_headless }),
        None
    );
    assert_eq!(
        should_auto_install(&prefs, &snapshot, UpdateChannel::Stable, IdleInstallCheck { portable: true, ..idle_headless }),
        None
    );
}

#[test]
fn update_reminder_actions_open_updates_only_on_complete_and_deduplicate_by_key() {
    let mut prefs = UpdatePrefs { reminder_mode: UpdateReminderMode::Notification, ..UpdatePrefs::default() };
    let mut snapshot = sample_snapshot();
    snapshot.stage = Stage::Available;
    snapshot.next_version = "0.3.20".into();

    let (version, key) = should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, true).unwrap();
    assert_eq!((version.as_str(), key.as_str()), ("0.3.20", "stable:0.3.20"));
    prefs.last_notified_key = Some(key.clone());
    assert_eq!(should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, true), None);

    let reminder = update_reminder(&key, &version, false, Locale::Chinese);
    assert!(is_update_reminder(&reminder.id));
    assert!(reminder.completable && reminder.snoozable);
    assert_eq!(reminder.title, "发现新版本");
    assert_eq!(reminder_action_label(&reminder.id, Locale::Chinese), Some("查看更新"));
    assert_eq!(reminder_action_label(&reminder.id, Locale::English), Some("Open Updates"));
    assert!(opens_on_body_click(&reminder.id));
    assert_eq!(decide_reminder_action(&reminder.id, ReminderAction::Complete), ReminderEffect::OpenUpdates);
    assert_eq!(decide_reminder_action(&reminder.id, ReminderAction::Snooze), ReminderEffect::None);
    assert_eq!(decide_reminder_action(&reminder.id, ReminderAction::Dismiss), ReminderEffect::None);
    assert_eq!(decide_reminder_action("todo:1", ReminderAction::Complete), ReminderEffect::None);

    let ready_zh = update_reminder(&key, &version, true, Locale::Chinese);
    assert_eq!(ready_zh.title, "新版本已就绪");
    assert!(ready_zh.detail.as_deref().unwrap().contains("0.3.20"));
    let ready_en = update_reminder(&key, &version, true, Locale::English);
    assert_eq!(ready_en.title, "Update ready to install");
    assert!(ready_en.detail.as_deref().unwrap().contains("0.3.20"));
}

#[test]
fn headless_mode_notifies_even_under_default_badge_mode_and_deduplicates() {
    let mut prefs = UpdatePrefs::default();
    let mut snapshot = sample_snapshot();
    snapshot.stage = Stage::Ready;
    snapshot.next_version = "0.3.20".into();

    assert_eq!(should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, true), None);
    assert_eq!(
        should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, false),
        Some(("0.3.20".into(), "stable:0.3.20".into()))
    );

    prefs.last_notified_key = Some("stable:0.3.20".into());
    assert_eq!(should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, false), None);

    prefs.last_notified_key = None;
    snapshot.stage = Stage::Error;
    assert_eq!(should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, false), None);

    snapshot.stage = Stage::Available;
    prefs.skipped_version = Some("0.3.20".into());
    assert_eq!(should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, false), None);

    prefs.skipped_version = None;
    prefs.auto_check = false;
    assert_eq!(should_notify_update(&prefs, &snapshot, UpdateChannel::Stable, false), None);
}
