use std::{fs, path::PathBuf};

use super::clock::{Clock, Hlc, MAX_FORWARD_DRIFT_MS};
use super::device::{is_valid_id, load_or_create, FILE_NAME};
use super::record::{bury, is_expired, prune, unbury, Tombstone, TOMBSTONE_KEEP_MS};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-sync-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn stamp(ms: u64, counter: u32, device: &str) -> Hlc {
    Hlc { ms, counter, device: device.into() }
}

#[test]
fn timestamps_order_by_time_then_counter_then_device_and_so_do_their_strings() {
    let ordered = [
        stamp(5, 0, "b"),
        stamp(5, 1, "a"),
        stamp(5, 1, "b"),
        stamp(40, 0, "a"),
        stamp(1_762_300_000_000, 0, "a"),
        stamp(1_762_300_000_000, 999_999, "a"),
    ];
    for pair in ordered.windows(2) {
        assert!(pair[0] < pair[1], "{:?} < {:?}", pair[0], pair[1]);
        assert!(pair[0].to_string() < pair[1].to_string(), "{} < {}", pair[0], pair[1]);
    }
}

#[test]
fn timestamps_read_back_as_written_and_refuse_anything_else() {
    let original = stamp(1_762_300_000_000, 7, "0a1b2c3d4e5f6789");
    let text = original.to_string();
    assert_eq!(text, "001762300000000-000007-0a1b2c3d4e5f6789");
    assert_eq!(text.parse::<Hlc>(), Ok(original.clone()));
    let json = serde_json::to_string(&original).expect("encode");
    assert_eq!(json, format!("\"{text}\""));
    assert_eq!(serde_json::from_str::<Hlc>(&json).expect("decode"), original);
    for bad in ["", "1-2-a", "001762300000000-000007-", "001762300000000-00000x-a", "001762300000000-000007-UPPER", "x01762300000000-000007-a"] {
        assert!(bad.parse::<Hlc>().is_err(), "{bad}");
    }
}

#[test]
fn the_clock_moves_forward_even_when_the_wall_clock_goes_back() {
    let mut clock = Clock::new("a");
    let first = clock.tick(1_000);
    let second = clock.tick(1_000);
    let after_rollback = clock.tick(400);
    let later = clock.tick(2_000);
    assert_eq!(first, stamp(1_000, 0, "a"));
    assert_eq!(second, stamp(1_000, 1, "a"));
    assert_eq!(after_rollback, stamp(1_000, 2, "a"));
    assert_eq!(later, stamp(2_000, 0, "a"));
}

#[test]
fn a_full_counter_borrows_the_next_millisecond() {
    let mut clock = Clock::new("a");
    clock.observe(&stamp(1_000, 999_999, "b"), 1_000);
    assert_eq!(clock.tick(1_000), stamp(1_001, 0, "a"));
}

#[test]
fn seeing_a_newer_stamp_makes_the_next_local_stamp_newer_still() {
    let mut clock = Clock::new("a");
    clock.tick(1_000);
    let remote = stamp(5_000, 3, "b");
    clock.observe(&remote, 1_000);
    let next = clock.tick(1_000);
    assert!(next > remote);
    assert_eq!(next, stamp(5_000, 4, "a"));
    clock.observe(&stamp(10, 0, "b"), 1_000);
    assert!(clock.tick(1_000) > next);
}

#[test]
fn a_stamp_far_in_the_future_does_not_drag_the_clock_along() {
    let mut clock = Clock::new("a");
    clock.observe(&stamp(1_000 + MAX_FORWARD_DRIFT_MS + 1, 0, "b"), 1_000);
    assert_eq!(clock.tick(1_000), stamp(1_000, 0, "a"));
}

#[test]
fn tombstones_replace_older_ones_for_the_same_id_and_can_be_lifted() {
    let mut tombstones = Vec::new();
    bury(&mut tombstones, "x", stamp(1, 0, "a"));
    bury(&mut tombstones, "x", stamp(2, 0, "b"));
    assert_eq!(tombstones, vec![Tombstone::new("x", stamp(2, 0, "b"))]);
    assert_eq!(tombstones[0].device_id, "b");
    assert!(unbury(&mut tombstones, "x"));
    assert!(!unbury(&mut tombstones, "x"));
    assert!(tombstones.is_empty());
}

#[test]
fn tombstones_expire_after_ninety_days() {
    let now = 200 * 24 * 60 * 60 * 1000;
    let fresh = Tombstone::new("fresh", stamp(now - TOMBSTONE_KEEP_MS, 0, "a"));
    let old = Tombstone::new("old", stamp(now - TOMBSTONE_KEEP_MS - 1, 0, "a"));
    assert!(!is_expired(&fresh, now));
    assert!(is_expired(&old, now));
    let mut tombstones = vec![fresh.clone(), old];
    assert!(prune(&mut tombstones, now));
    assert_eq!(tombstones, vec![fresh]);
    assert!(!prune(&mut tombstones, now));
}

#[test]
fn tombstones_use_camel_case_keys() {
    let text = serde_json::to_string(&Tombstone::new("x", stamp(1, 0, "a"))).expect("encode");
    assert_eq!(text, r#"{"id":"x","deletedAt":"000000000000001-000000-a","deviceId":"a"}"#);
}

#[test]
fn the_device_id_is_made_once_and_kept() {
    let dir = temp_dir("device");
    let first = load_or_create(&dir).expect("create");
    assert!(is_valid_id(&first));
    assert_eq!(first.len(), 16);
    assert_eq!(load_or_create(&dir).expect("read"), first);
    let other = temp_dir("device-other");
    assert_ne!(load_or_create(&other).expect("create"), first);
}

#[test]
fn a_damaged_device_file_is_set_aside_and_replaced() {
    let dir = temp_dir("device-damaged");
    fs::write(dir.join(FILE_NAME), "{\"deviceId\":\"NOT VALID\"}").expect("write");
    let id = load_or_create(&dir).expect("create");
    assert!(is_valid_id(&id));
    let names: Vec<String> = fs::read_dir(&dir).expect("list").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    assert!(names.iter().any(|name| name.contains("damaged")), "{names:?}");
}

#[test]
fn an_old_config_with_the_removed_plugin_pages_group_still_loads() {
    let dir = temp_dir("removed-group");
    let old = r#"{"version":1,"folder":"/Users/demo/Sync","categories":["settings","todos"],"optionalGroups":["pluginPages","qqMail"]}"#;
    fs::write(dir.join(super::config::FILE_NAME), old).expect("old config");
    let loaded = super::config::load(&dir).expect("config");
    assert_eq!(loaded.folder.as_deref(), Some("/Users/demo/Sync"));
    assert_eq!(loaded.categories.len(), 2);
    assert_eq!(loaded.optional_groups, vec!["qqMail".to_string()]);
}

mod scheme_a_sync_tests {
    use serde_json::{json, Map, Value};
    use std::fs;

    use super::super::{
        round::RoundResult,
        test_devices::{temp, todo, Device},
    };

    fn pair(name: &str) -> (std::path::PathBuf, Device, Device) {
        let root = temp(name);
        let folder = root.join("cloud");
        fs::create_dir_all(&folder).expect("cloud folder");
        (folder, Device::new("deva", &root), Device::new("devb", &root))
    }

    fn settle(folder: &std::path::Path, a: &mut Device, b: &mut Device) {
        for device in [a as &mut Device, b] {
            assert!(matches!(device.sync(folder), RoundResult::Done { .. }));
        }
        assert!(matches!(a.sync(folder), RoundResult::Done { .. }));
    }

    #[test]
    fn two_devices_rolling_over_with_scheme_a_converge_without_duplicate_todos_or_archive_collisions() {
        let (folder, mut a, mut b) = pair("scheme-a-dual-rollover");
        let created = a.stamp();
        a.todos.data["date"] = json!("2026-12-06");
        a.todos.data["todos"] = json!([todo("t1", "写方案", &created)]);
        settle(&folder, &mut a, &mut b);

        let a_carry = a.stamp();
        let a_arch = a.stamp();
        a.todos.data["date"] = json!("2026-12-07");
        a.todos.data["todos"] = json!([{
            "id": "t1", "title": "写方案", "completed": false, "createdAt": 1,
            "carriedFrom": "2026-12-06", "updatedAt": a_carry.to_string(), "deviceId": "deva"
        }]);
        a.todos.data["archives"] = json!([{
            "date": "2026-12-06",
            "todos": [{
                "id": "t1@2026-12-06", "entityId": "t1", "title": "写方案", "completed": false, "createdAt": 1,
                "updatedAt": a_arch.to_string(), "deviceId": "deva"
            }],
            "dailyNote": "昨日笔记",
            "savedAt": 100,
            "savedToDisk": false,
            "updatedAt": a_arch.to_string()
        }]);

        b.clock.wall = a.clock.wall + 2_000;
        let b_carry = b.stamp();
        let b_arch = b.stamp();
        b.todos.data["date"] = json!("2026-12-07");
        b.todos.data["todos"] = json!([{
            "id": "t1", "title": "写方案", "completed": false, "createdAt": 1,
            "carriedFrom": "2026-12-06", "updatedAt": b_carry.to_string(), "deviceId": "devb"
        }]);
        b.todos.data["archives"] = json!([{
            "date": "2026-12-06",
            "todos": [{
                "id": "t1@2026-12-06", "entityId": "t1", "title": "写方案", "completed": false, "createdAt": 1,
                "updatedAt": b_arch.to_string(), "deviceId": "devb"
            }],
            "dailyNote": "昨日笔记",
            "savedAt": 100,
            "savedToDisk": false,
            "updatedAt": b_arch.to_string()
        }]);

        settle(&folder, &mut a, &mut b);
        assert_eq!(a.todo_ids(), vec!["t1"]);
        assert_eq!(b.todo_ids(), vec!["t1"]);
        let a_arch_todos = a.todos.data["archives"][0]["todos"].as_array().expect("a archive todos");
        let b_arch_todos = b.todos.data["archives"][0]["todos"].as_array().expect("b archive todos");
        assert_eq!(a_arch_todos.len(), 1);
        assert_eq!(b_arch_todos.len(), 1);
        assert_eq!(a_arch_todos[0]["id"], "t1@2026-12-06");
        assert_eq!(a_arch_todos[0]["entityId"], "t1");
    }

    #[test]
    fn old_sync_peer_reads_scheme_a_rollover_and_aligned_scheduled_todos_without_conflict() {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct LegacyTodoItem {
            id: String,
            title: String,
            completed: bool,
            #[serde(flatten)]
            extra: Map<String, Value>,
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct LegacyScheduledTodo {
            id: String,
            title: String,
            date: String,
            #[serde(flatten)]
            extra: Map<String, Value>,
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct LegacyArchive {
            date: String,
            todos: Vec<LegacyTodoItem>,
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct LegacyTodosData {
            todos: Vec<LegacyTodoItem>,
            scheduled: Vec<LegacyScheduledTodo>,
            archives: Vec<LegacyArchive>,
        }

        let (folder, mut newer, mut legacy_peer) = pair("scheme-a-old-peer");
        let s1 = newer.stamp();
        let s2 = newer.stamp();
        let s3 = newer.stamp();
        newer.todos.data["date"] = json!("2026-12-07");
        newer.todos.data["todos"] = json!([{
            "id": "t1", "title": "10:00 顺延待办", "completed": false, "createdAt": 1,
            "carriedFrom": "2026-12-06", "seriesId": "ser-1", "timeOfDay": "10:00",
            "updatedAt": s1.to_string(), "deviceId": "deva"
        }]);
        newer.todos.data["scheduled"] = json!([{
            "id": "sched-1", "title": "带子任务计划", "date": "2026-12-10", "createdAt": 2,
            "subtasks": [{ "id": "st1", "title": "准备材料", "completed": false }],
            "carriedFrom": "2026-12-06", "seriesId": "ser-2", "timeOfDay": "15:00",
            "updatedAt": s2.to_string(), "deviceId": "deva"
        }]);
        newer.todos.data["archives"] = json!([{
            "date": "2026-12-06",
            "todos": [{
                "id": "t1@2026-12-06", "entityId": "t1", "title": "10:00 顺延待办", "completed": false, "createdAt": 1,
                "updatedAt": s3.to_string(), "deviceId": "deva"
            }],
            "dailyNote": "昨日",
            "savedAt": 100,
            "savedToDisk": false,
            "updatedAt": s3.to_string()
        }]);

        settle(&folder, &mut newer, &mut legacy_peer);
        let parsed: LegacyTodosData = serde_json::from_value(legacy_peer.todos.data.clone()).expect("legacy decode");
        assert_eq!(parsed.todos.len(), 1);
        assert_eq!(parsed.todos[0].id, "t1");
        assert!(!parsed.todos[0].completed);
        assert_eq!(parsed.todos[0].title, "10:00 顺延待办");
        assert_eq!(parsed.todos[0].extra.get("seriesId"), Some(&json!("ser-1")));
        assert_eq!(parsed.todos[0].extra.get("timeOfDay"), Some(&json!("10:00")));

        assert_eq!(parsed.scheduled.len(), 1);
        assert_eq!(parsed.scheduled[0].id, "sched-1");
        assert_eq!(parsed.scheduled[0].date, "2026-12-10");
        assert_eq!(parsed.scheduled[0].title, "带子任务计划");
        assert!(parsed.scheduled[0].extra.get("subtasks").is_some());

        assert_eq!(parsed.archives.len(), 1);
        assert_eq!(parsed.archives[0].date, "2026-12-06");
        assert_eq!(parsed.archives[0].todos.len(), 1);
        assert_eq!(parsed.archives[0].todos[0].id, "t1@2026-12-06");
        assert_eq!(parsed.archives[0].todos[0].extra.get("entityId"), Some(&json!("t1")));
    }

    #[test]
    fn mixed_legacy_raw_archive_id_and_scheme_a_snapshot_dedupe_in_synced_archive() {
        let (folder, mut old_peer, mut new_peer) = pair("scheme-a-mixed-archive-dedupe");
        let old_stamp = old_peer.stamp();
        old_peer.todos.data["date"] = json!("2026-12-07");
        old_peer.todos.data["archives"] = json!([{
            "date": "2026-12-06",
            "todos": [{
                "id": "t1", "title": "旧版归档", "completed": false, "createdAt": 1,
                "updatedAt": old_stamp.to_string(), "deviceId": "deva"
            }],
            "dailyNote": "",
            "savedAt": 100,
            "savedToDisk": false,
            "updatedAt": old_stamp.to_string()
        }]);

        new_peer.clock.wall = old_peer.clock.wall + 2_000;
        let new_stamp = new_peer.stamp();
        new_peer.todos.data["date"] = json!("2026-12-07");
        new_peer.todos.data["archives"] = json!([{
            "date": "2026-12-06",
            "todos": [{
                "id": "t1@2026-12-06", "entityId": "t1", "title": "新版快照", "completed": true, "createdAt": 1,
                "updatedAt": new_stamp.to_string(), "deviceId": "devb"
            }],
            "dailyNote": "",
            "savedAt": 200,
            "savedToDisk": false,
            "updatedAt": new_stamp.to_string()
        }]);

        settle(&folder, &mut old_peer, &mut new_peer);
        let arch_todos = new_peer.todos.data["archives"][0]["todos"].as_array().expect("archive todos");
        assert_eq!(arch_todos.len(), 1);
        assert_eq!(arch_todos[0]["id"], "t1@2026-12-06");
        assert_eq!(arch_todos[0]["title"], "新版快照");
    }

    #[test]
    fn old_sync_peer_reads_rust_spawned_series_id_scheduled_occurrence_without_conflict() {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct LegacyScheduled {
            id: String,
            title: String,
            date: String,
            #[serde(flatten)]
            extra: Map<String, Value>,
        }

        let (folder, mut newer, mut older) = pair("phase2-series-id-old-peer");
        let s1 = newer.stamp();
        let s2 = newer.stamp();
        newer.todos.data["date"] = json!("2026-12-06");
        newer.todos.data["todos"] = json!([{
            "id": "rec-1",
            "title": "09:00 晨会",
            "completed": true,
            "createdAt": 100,
            "seriesId": "rec-1",
            "timeOfDay": "09:00",
            "recurrence": { "kind": "lunarYearly", "month": 8, "monthDay": 15, "remaining": 3 },
            "updatedAt": s1.to_string(),
            "deviceId": "deva"
        }]);
        newer.todos.data["scheduled"] = json!([{
            "id": "rec-1-next",
            "title": "09:00 晨会",
            "date": "2027-09-15",
            "createdAt": 200,
            "seriesId": "rec-1",
            "timeOfDay": "09:00",
            "recurrence": { "kind": "lunarYearly", "month": 8, "monthDay": 15, "remaining": 2 },
            "updatedAt": s2.to_string(),
            "deviceId": "deva"
        }]);

        settle(&folder, &mut newer, &mut older);
        let legacy_sched: Vec<LegacyScheduled> =
            serde_json::from_value(older.todos.data["scheduled"].clone()).expect("legacy scheduled decode");
        assert_eq!(legacy_sched.len(), 1);
        assert_eq!(legacy_sched[0].id, "rec-1-next");
        assert_eq!(legacy_sched[0].date, "2027-09-15");
        assert_eq!(legacy_sched[0].title, "09:00 晨会");
        assert_eq!(legacy_sched[0].extra.get("seriesId"), Some(&json!("rec-1")));
        assert_eq!(legacy_sched[0].extra.get("timeOfDay"), Some(&json!("09:00")));
    }

    #[test]
    fn old_sync_peer_reads_daily_date_notes_and_daily_note_projection_without_loss() {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct LegacyNote {
            id: String,
            content: String,
            #[serde(flatten)]
            extra: Map<String, Value>,
        }

        let (folder, mut newer, mut older) = pair("phase4-daily-date-note-old-peer");
        let s1 = newer.stamp();
        let s2 = newer.stamp();
        newer.todos.data["date"] = json!("2026-12-07");
        older.todos.data["date"] = json!("2026-12-07");
        newer.todos.data["dailyNote"] = json!("今日总结");
        newer.todos.data["dailyNoteUpdatedAt"] = json!(s1.to_string());
        newer.todos.data["notes"] = json!([{
            "id": "daily-2026-12-07",
            "content": "今日总结",
            "dailyDate": "2026-12-07",
            "createdAt": 100,
            "modifiedAt": 200,
            "updatedAt": s2.to_string(),
            "deviceId": "deva"
        }]);

        settle(&folder, &mut newer, &mut older);
        assert_eq!(older.todos.data["dailyNote"], json!("今日总结"));
        let notes: Vec<LegacyNote> = serde_json::from_value(older.todos.data["notes"].clone()).expect("legacy notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].id, "daily-2026-12-07");
        assert_eq!(notes[0].content, "今日总结");
        assert_eq!(notes[0].extra.get("dailyDate"), Some(&json!("2026-12-07")));
    }
}
