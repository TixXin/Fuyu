use std::{fs, path::PathBuf};

use serde_json::{json, Map, Number};

use super::{
    focus::{self, FocusEvent, FocusStopReason},
    markdown::{self, MarkdownOptions},
    migration::FILE_NAME,
    model::{ScheduledTodo, TodoItem, TodoRecurrence, TodoSubtask, TodosData, TodosFile, FILE_VERSION},
    prefs::{DueReminderScope, ReminderAlertLevel, TodoPrefs},
    recurrence::RecurrenceConfig,
    reminder_state::{FixedOffsetClock, LocalClock, ReminderSeenStore},
    reminders::{
        collect_due_scheduled_reminders, collect_staged_deadline_reminders, collect_staged_timed_reminders,
        collect_wrap_up_reminder, evaluate_cycle, normalize_todo_time, parse_leading_todo_time, todo_id_for_reminder,
    },
    rollover::{self, RolloverTodosRequest},
    service::{self, Loaded, OutsideChanges},
    store,
};
use crate::kernel::{
    reminders::{ReminderAction, ReminderIcon, ReminderQueue, ToastChange, SNOOZE_MS},
    Locale,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-todo-worker-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn todo(id: &str, title: &str) -> TodoItem {
    TodoItem {
        id: id.to_string(),
        title: title.to_string(),
        completed: false,
        created_at: Number::from(100),
        project: None,
        started_at: None,
        priority: None,
        color: None,
        recurrence: None,
        deadline: None,
        carried_from: None,
        subtasks: Vec::new(),
        note: None,
        focus_minutes: None,
        focused_at: None,
        entity_id: None,
        series_id: None,
        time_of_day: None,
        source: None,
        external_id: None,
        updated_at: None,
        device_id: None,
        extra: Map::new(),
    }
}

fn scheduled(id: &str, title: &str, date: &str, priority: Option<&str>) -> ScheduledTodo {
    ScheduledTodo {
        id: id.to_string(),
        title: title.to_string(),
        date: date.to_string(),
        created_at: Number::from(10),
        project: None,
        priority: priority.map(str::to_string),
        color: None,
        recurrence: None,
        deadline: None,
        carried_from: None,
        subtasks: Vec::new(),
        note: None,
        series_id: None,
        time_of_day: None,
        source: None,
        external_id: None,
        updated_at: None,
        device_id: None,
        extra: Map::new(),
    }
}

fn empty_data(date: &str) -> TodosData {
    TodosData {
        date: date.to_string(),
        todos: Vec::new(),
        scheduled: Vec::new(),
        archives: Vec::new(),
        daily_note: String::new(),
        active_todo_id: None,
        notes: Vec::new(),
        daily_note_updated_at: None,
        tombstones: Vec::new(),
        extra: Map::new(),
    }
}

#[test]
fn todo_prefs_normalization_matches_frontend_defaults_bounds_and_legacy_migration() {
    let defaults = TodoPrefs::from_raw(None);
    assert_eq!(defaults.day_start_hour, 0);
    assert_eq!(defaults.timed_approaching_minutes, 15);
    assert_eq!(defaults.timed_overdue_minutes, 15);
    assert_eq!(defaults.due_reminder_scope, DueReminderScope::High);
    assert_eq!(defaults.wrap_up_reminder_time, "18:00");
    assert_eq!(defaults.approaching_alert_level, ReminderAlertLevel::Weak);
    assert_eq!(defaults.due_alert_level, ReminderAlertLevel::Strong);
    assert_eq!(defaults.overdue_alert_level, ReminderAlertLevel::Weak);
    assert!(defaults.deadline_reminder_enabled);

    let legacy_lead = TodoPrefs::from_raw(Some(&json!({ "timedReminderLeadMinutes": 10 }).to_string()));
    assert_eq!(legacy_lead.timed_approaching_minutes, 10);
    assert_eq!(legacy_lead.approaching_alert_level, ReminderAlertLevel::Strong);
    assert_eq!(legacy_lead.due_alert_level, ReminderAlertLevel::Weak);

    let legacy_deadline = TodoPrefs::from_raw(Some(&json!({ "deadlineReminder": "off" }).to_string()));
    assert!(!legacy_deadline.deadline_reminder_enabled);

    let invalid = TodoPrefs::from_raw(Some(
        &json!({
            "dayStartHour": 7,
            "timedApproachingMinutes": 12,
            "timedOverdueMinutes": -5,
            "dueReminderScope": "medium",
            "wrapUpReminderTime": "25:00",
            "focusTimerMinutes": 999,
            "approachingAlertLevel": "loud",
            "noteTemplate": "字".repeat(2050),
        })
        .to_string(),
    ));
    assert_eq!(invalid.day_start_hour, 0);
    assert_eq!(invalid.timed_approaching_minutes, 15);
    assert_eq!(invalid.timed_overdue_minutes, 15);
    assert_eq!(invalid.due_reminder_scope, DueReminderScope::High);
    assert_eq!(invalid.wrap_up_reminder_time, "18:00");
    assert_eq!(invalid.focus_timer_minutes, 120);
    assert_eq!(invalid.approaching_alert_level, ReminderAlertLevel::Weak);
    assert_eq!(invalid.note_template.chars().count(), 2000);
}

#[test]
fn markdown_export_matches_frontend_output_and_resolves_save_directory() {
    let mut item = todo("1", "写引言");
    item.project = Some("论文".into());
    item.priority = Some("high".into());
    item.note = Some("先列提纲".into());
    item.subtasks = vec![TodoSubtask {
        id: "s1".into(),
        title: "查文献".into(),
        completed: true,
    }];

    assert_eq!(
        markdown::format_todos_as_markdown(std::slice::from_ref(&item), &MarkdownOptions::default(), 0),
        "- [ ] [论文] [!高] 写引言\n  > 先列提纲\n  - [x] 查文献"
    );
    assert_eq!(
        markdown::format_todos_as_markdown(
            std::slice::from_ref(&item),
            &MarkdownOptions {
                priority: false,
                elapsed: false,
                project: false,
                subtasks: false,
                note: false,
            },
            0,
        ),
        "- [ ] 写引言"
    );

    let mut timed = item.clone();
    timed.focus_minutes = Some(25);
    timed.started_at = Some(Number::from(1_760_000_000_000u64));
    timed.deadline = Some("2026-12-08".into());
    let now = 1_760_000_000_000i64 + 65 * 60_000;
    assert_eq!(
        markdown::format_todo_document_as_markdown(
            &[timed],
            "今日总结   ",
            &MarkdownOptions { elapsed: true, ..MarkdownOptions::default() },
            now,
        ),
        "- [ ] [论文] [!高] 写引言 (专注 25m · 1h 05m · 截止 12-08)\n  > 先列提纲\n  - [x] 查文献\n\n今日总结"
    );

    assert_eq!(
        markdown::resolve_save_directory(None, Some("/old/FocuSD"), Some("/new/todos")).as_deref(),
        Some("/new/todos")
    );
    assert_eq!(markdown::resolve_save_directory(Some(""), Some("/old/FocuSD"), Some("/new/todos")), None);
    assert_eq!(
        markdown::resolve_save_directory(Some("/old/FocuSD/"), Some("/old/FocuSD"), Some("/new/todos")).as_deref(),
        Some("/new/todos")
    );
    assert_eq!(
        markdown::resolve_save_directory(Some("/custom/dir"), Some("/old/FocuSD"), Some("/new/todos")).as_deref(),
        Some("/custom/dir")
    );
}

#[test]
fn staged_timed_deadline_wrap_up_and_due_reminders_fire_once_and_persist_seen() {
    let clock = FixedOffsetClock(8 * 3600);
    let date = "2026-12-06";
    let at = |h: u8, m: u8| clock.local_time_ms(date, h, m).unwrap();

    assert_eq!(normalize_todo_time("9：05").as_deref(), Some("09:05"));
    assert_eq!(parse_leading_todo_time("9：30-10：00 晨会").unwrap().time_key, "09:30");

    let all_strong = TodoPrefs {
        timed_approaching_minutes: 15,
        timed_overdue_minutes: 10,
        deadline_approaching_days: 2,
        deadline_overdue_days: 1,
        approaching_alert_level: ReminderAlertLevel::Strong,
        due_alert_level: ReminderAlertLevel::Strong,
        overdue_alert_level: ReminderAlertLevel::Strong,
        wrap_up_reminder_enabled: true,
        wrap_up_reminder_time: "18:00".into(),
        ..TodoPrefs::default()
    };

    let call = todo("call", "15:00 回电话");
    let mut seen = ReminderSeenStore::default();

    assert!(collect_staged_timed_reminders(&clock, date, std::slice::from_ref(&call), at(14, 44), at(9, 0), &all_strong, &mut seen, Locale::Chinese).is_empty());
    let step1 = collect_staged_timed_reminders(&clock, date, std::slice::from_ref(&call), at(14, 45), at(9, 0), &all_strong, &mut seen, Locale::Chinese);
    assert_eq!(step1.len(), 1);
    assert_eq!(step1[0].detail.as_deref(), Some("15 分钟后"));
    assert!(step1[0].completable);
    assert_eq!(todo_id_for_reminder(&step1[0].id), Some("call"));
    assert!(collect_staged_timed_reminders(&clock, date, std::slice::from_ref(&call), at(14, 50), at(9, 0), &all_strong, &mut seen, Locale::Chinese).is_empty());

    let step2 = collect_staged_timed_reminders(&clock, date, std::slice::from_ref(&call), at(15, 0), at(9, 0), &all_strong, &mut seen, Locale::Chinese);
    assert_eq!(step2.len(), 1);
    assert_eq!(step2[0].detail.as_deref(), Some("时间到了"));

    let step3 = collect_staged_timed_reminders(&clock, date, std::slice::from_ref(&call), at(15, 10), at(9, 0), &all_strong, &mut seen, Locale::Chinese);
    assert_eq!(step3.len(), 1);
    assert_eq!(step3[0].detail.as_deref(), Some("已超时 10 分钟"));

    let mut late_seen = ReminderSeenStore::default();
    assert!(collect_staged_timed_reminders(&clock, date, std::slice::from_ref(&call), at(16, 0), at(16, 0), &all_strong, &mut late_seen, Locale::Chinese).is_empty());

    let mut soon = todo("d-soon", "订车票");
    soon.deadline = Some("2026-12-08".into());
    let mut due_d = todo("d-due", "交周报");
    due_d.deadline = Some("2026-12-06".into());
    let mut over = todo("d-over", "补发票");
    over.deadline = Some("2026-12-04".into());
    let deadlines = [soon, due_d, over];
    let picked = collect_staged_deadline_reminders(date, &deadlines, &all_strong, &mut seen, Locale::Chinese);
    assert_eq!(
        picked.iter().map(|r| (r.title.as_str(), r.detail.as_deref(), r.completable)).collect::<Vec<_>>(),
        vec![
            ("待办还有 2 天截止", Some("订车票"), true),
            ("待办今天截止", Some("交周报"), true),
            ("待办已逾期 2 天", Some("补发票"), true),
        ]
    );
    assert_eq!(todo_id_for_reminder(&picked[0].id), Some("d-soon"));
    assert!(collect_staged_deadline_reminders(date, &deadlines, &all_strong, &mut seen, Locale::Chinese).is_empty());

    assert!(collect_wrap_up_reminder(&clock, date, std::slice::from_ref(&call), at(17, 59), at(9, 0), &all_strong, &mut seen, Locale::English).is_none());
    let wrap = collect_wrap_up_reminder(&clock, date, std::slice::from_ref(&call), at(18, 0), at(9, 0), &all_strong, &mut seen, Locale::English).unwrap();
    assert_eq!(wrap.title, "1 task still open today");
    assert!(!wrap.completable);
    assert!(collect_wrap_up_reminder(&clock, date, std::slice::from_ref(&call), at(18, 5), at(9, 0), &all_strong, &mut seen, Locale::English).is_none());

    let due_list = vec![
        scheduled("h", "交报告", date, Some("high")),
        scheduled("m", "订机票", date, Some("medium")),
    ];
    let due_high = collect_due_scheduled_reminders(date, &due_list, &all_strong, &mut seen, Locale::Chinese);
    assert_eq!(due_high.len(), 1);
    assert_eq!(due_high[0].icon, ReminderIcon::Flag);
    assert_eq!(due_high[0].title, "高优先级待办今天到期");
    assert!(!due_high[0].completable);

    let dir = temp_dir("seen-store");
    let seen_path = dir.join("todo-reminder-seen.json");
    seen.save_if_dirty(&seen_path).unwrap();
    let mut reloaded = ReminderSeenStore::load(&seen_path);
    assert!(collect_staged_deadline_reminders(date, &deadlines, &all_strong, &mut reloaded, Locale::Chinese).is_empty());
    assert!(reloaded.prune("2026-12-10"));
    assert!(!reloaded.has(date, &picked[0].id));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn day_start_hour_routes_after_midnight_timed_and_wrap_up_reminders_to_the_coming_night() {
    let clock = FixedOffsetClock(8 * 3600);
    let date = "2026-12-06";
    let next_date = "2026-12-07";
    let prefs = TodoPrefs {
        day_start_hour: 4,
        approaching_alert_level: ReminderAlertLevel::Weak,
        due_alert_level: ReminderAlertLevel::Strong,
        overdue_alert_level: ReminderAlertLevel::Weak,
        wrap_up_reminder_enabled: true,
        wrap_up_reminder_time: "01:30".into(),
        ..TodoPrefs::default()
    };
    let release = todo("rel", "01:30 发版");
    let evening = clock.local_time_ms(date, 23, 0).unwrap();
    let night_due = clock.local_time_ms(next_date, 1, 30).unwrap();
    let mut seen = ReminderSeenStore::default();

    let before = evaluate_cycle(&clock, date, std::slice::from_ref(&release), evening, evening, evening, &prefs, &mut seen, Locale::Chinese);
    assert!(before.reminders.is_empty());

    let at_due = evaluate_cycle(&clock, date, &[release], night_due, evening, evening, &prefs, &mut seen, Locale::Chinese);
    assert_eq!(at_due.reminders.len(), 2);
    assert!(at_due.reminders.iter().any(|r| r.source == "todos" && r.completable));
    assert!(at_due.reminders.iter().any(|r| r.source == "todo-wrap-up" && !r.completable));
}

#[test]
fn headless_rollover_archives_exports_markdown_carries_over_and_is_idempotent() {
    let dir = temp_dir("rollover-export");
    let export_dir = dir.join("md");
    let mut data = empty_data("2026-12-06");
    let mut done = todo("done-1", "写文档");
    done.completed = true;
    let mut open = todo("open-1", "发版本");
    open.priority = Some("high".into());
    open.started_at = Some(Number::from(1_760_000_000_000u64));
    data.todos = vec![done, open];
    data.daily_note = "今天顺利".into();
    data.active_todo_id = Some("open-1".into());
    data.scheduled = vec![scheduled("sched-1", "晨会", "2026-12-07", Some("high"))];

    let file = TodosFile {
        version: FILE_VERSION,
        revision: 1,
        migration: None,
        data,
    };
    store::save(&dir.join(FILE_NAME), &file).unwrap();

    let mut loaded = service::load_existing_file(&dir).expect("existing todos.json loads without migrate_todos");
    let req = RolloverTodosRequest {
        expected_date: "2026-12-06".into(),
        target_date: "2026-12-07".into(),
        carry_over_incomplete: true,
        note_template: "模板".into(),
        archive_retention_days: 0,
        holiday_aware: Some(true),
        left_behind_scheduled: Vec::new(),
    };
    let first = service::rollover_with_export_loaded(
        &mut loaded,
        &dir,
        &req,
        &RecurrenceConfig::default(),
        &MarkdownOptions::default(),
        Some(export_dir.to_str().unwrap()),
        1_760_000_100_000,
        false,
        None,
    )
    .unwrap();
    assert!(first.rolled_over);
    assert_eq!(first.data.date, "2026-12-07");
    assert_eq!(first.data.todos.len(), 2);
    assert_eq!(first.promoted_due.len(), 1);
    assert_eq!(first.data.archives.len(), 1);
    assert!(first.data.archives[0].saved_to_disk);
    let md_path = export_dir.join("2026-12-06.md");
    assert_eq!(
        fs::read_to_string(&md_path).unwrap(),
        "- [x] 写文档\n- [ ] [!高] 发版本\n\n今天顺利"
    );

    let second = service::rollover_with_export_loaded(
        &mut loaded,
        &dir,
        &req,
        &RecurrenceConfig::default(),
        &MarkdownOptions::default(),
        Some(export_dir.to_str().unwrap()),
        1_760_000_200_000,
        false,
        None,
    )
    .unwrap();
    assert!(!second.rolled_over);
    assert_eq!(loaded.file.revision, 2);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn completing_a_todo_from_reminder_marks_done_spawns_recurrence_and_emits_focus_stop() {
    let dir = temp_dir("complete-reminder");
    let mut data = empty_data("2026-12-06");
    let mut recurring = todo("rec-1", "09:00 晨会");
    recurring.started_at = Some(Number::from(1_760_000_000_000u64));
    recurring.recurrence = Some(TodoRecurrence {
        kind: "daily".into(),
        interval: None,
        remaining: None,
        weekdays: Vec::new(),
        month: None,
        month_day: None,
    });
    data.todos = vec![recurring];
    data.active_todo_id = Some("rec-1".into());
    let mut loaded = Loaded {
        file: TodosFile {
            version: FILE_VERSION,
            revision: 1,
            migration: None,
            data,
        },
        outside: OutsideChanges::default(),
    };

    let (old_data, new_data) = service::complete_todo_loaded(
        &mut loaded,
        &dir,
        "rec-1",
        &RecurrenceConfig::default(),
        1_760_000_050_000,
        false,
    )
    .unwrap()
    .unwrap();
    assert!(new_data.todos[0].completed);
    assert!(new_data.todos[0].started_at.is_none());
    assert!(new_data.active_todo_id.is_none());
    assert_eq!(new_data.scheduled.len(), 1);
    assert_eq!(new_data.scheduled[0].date, "2026-12-07");
    assert_eq!(
        focus::detect_focus_events(&old_data, &new_data),
        vec![FocusEvent::Stop {
            todo_id: "rec-1".into(),
            reason: FocusStopReason::Completed,
        }]
    );

    assert!(service::complete_todo_loaded(
        &mut loaded,
        &dir,
        "rec-1",
        &RecurrenceConfig::default(),
        1_760_000_060_000,
        false,
    )
    .unwrap()
    .is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn due_promotion_and_focus_credit_follow_same_rules_as_page() {
    let mut data = empty_data("2026-12-07");
    data.todos = vec![todo("existing", "已有")];
    data.scheduled = vec![
        scheduled("existing", "已有", "2026-12-07", None),
        scheduled("due-1", "今日到期", "2026-12-07", Some("high")),
        scheduled("later-1", "明天", "2026-12-08", None),
    ];
    let (promoted, due) = rollover::plan_due_promotion(&data, "2026-12-07").unwrap();
    assert_eq!(due.len(), 2);
    assert_eq!(promoted.todos.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["due-1", "existing"]);
    assert_eq!(promoted.scheduled.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["later-1"]);
    assert!(rollover::plan_due_promotion(&data, "2026-12-08").is_none());

    let mut doing = todo("doing", "写代码");
    doing.started_at = Some(Number::from(1_000u64));
    let idle = todo("idle", "未开始");
    let mut focus_data = empty_data("2026-12-07");
    focus_data.todos = vec![doing, idle];

    let after_due = focus::credit_focus(&focus_data, "doing", 25, true, 1_760_000_000_000).unwrap();
    assert_eq!(after_due.todos[0].focus_minutes, Some(25));
    assert!(focus::credit_focus(&focus_data, "idle", 25, true, 1_760_000_000_000).is_none());
    let after_stop = focus::credit_focus(&focus_data, "idle", 12, false, 1_760_000_000_000).unwrap();
    assert_eq!(after_stop.todos[1].focus_minutes, Some(12));
}

#[test]
fn todo_reminder_actions_cover_complete_snooze_dismiss_and_single_delivery() {
    let dir = temp_dir("reminder-actions");
    let clock = FixedOffsetClock(8 * 3600);
    let date = "2026-12-06";
    let at = |h: u8, m: u8| clock.local_time_ms(date, h, m).unwrap();
    let prefs = TodoPrefs {
        due_alert_level: ReminderAlertLevel::Strong,
        ..TodoPrefs::default()
    };

    let first = todo("t-complete", "15:00 交周报");
    let second = todo("t-dismiss", "15:00 订车票");
    let mut data = empty_data(date);
    data.todos = vec![first.clone(), second.clone()];
    let mut loaded = Loaded {
        file: TodosFile {
            version: FILE_VERSION,
            revision: 1,
            migration: None,
            data,
        },
        outside: OutsideChanges::default(),
    };

    let mut seen = ReminderSeenStore::default();
    let reminders = collect_staged_timed_reminders(&clock, date, &loaded.file.data.todos, at(15, 0), at(9, 0), &prefs, &mut seen, Locale::Chinese);
    assert_eq!(reminders.len(), 2);

    let mut queue = ReminderQueue::new();
    for reminder in reminders.clone() {
        queue.push(reminder);
    }

    assert_eq!(queue.toasts(false), vec![ToastChange::Show(reminders[0].clone()), ToastChange::Show(reminders[1].clone())]);
    assert_eq!(queue.toasts(false), Vec::new());
    assert_eq!(
        queue.take_back_toasts(),
        vec![ToastChange::Close(reminders[0].id.clone()), ToastChange::Close(reminders[1].id.clone())]
    );
    assert_eq!(queue.take_back_toasts(), Vec::new());
    assert_eq!(queue.shown().len(), 2);

    let first_id = &reminders[0].id;
    let second_id = &reminders[1].id;
    assert!(queue.act(first_id, ReminderAction::Snooze, at(15, 0)));
    assert_eq!(queue.shown().len(), 1);
    assert!(!loaded.file.data.todos[0].completed);

    queue.bring_back(at(15, 0) + SNOOZE_MS - 1);
    assert_eq!(queue.shown().len(), 1);
    queue.bring_back(at(15, 0) + SNOOZE_MS);
    assert_eq!(queue.shown().len(), 2);

    assert!(queue.act(first_id, ReminderAction::Complete, at(15, 5)));
    let target_id = todo_id_for_reminder(first_id).unwrap();
    let (_, after_complete) = service::complete_todo_loaded(&mut loaded, &dir, target_id, &RecurrenceConfig::default(), at(15, 5).unsigned_abs(), false)
        .unwrap()
        .unwrap();
    assert!(after_complete.todos[0].completed);
    assert!(!after_complete.todos[1].completed);

    assert!(queue.act(second_id, ReminderAction::Dismiss, at(15, 5)));
    queue.bring_back(at(15, 5) + SNOOZE_MS * 2);
    assert!(queue.shown().is_empty());
    assert!(!loaded.file.data.todos[1].completed);

    let _ = fs::remove_dir_all(&dir);
}
