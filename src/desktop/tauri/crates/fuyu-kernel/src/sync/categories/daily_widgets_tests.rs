use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

use super::{is_expired, KEY};
use crate::profile::rules::clean_settings;
use crate::sync::{
    categories::settings::{self, Local, Part},
    config::SyncCategory,
    layout::Doc,
    round::{Outcome, RoundResult},
    settings_meta::{self, SettingsMeta, Whitelist},
    test_devices::{temp, Device, START},
    Clock, Hlc,
};
use crate::settings_file::{store, SettingChange};

fn daily_json(value: Value) -> Map<String, Value> {
    let mut keys = Map::new();
    keys.insert(KEY.into(), Value::String(value.to_string()));
    keys
}

fn read_daily(device: &Device) -> Value {
    let raw = device.settings.local.keys.get(KEY).and_then(Value::as_str).expect("daily widgets key");
    serde_json::from_str(raw).expect("valid daily json")
}

fn sync_folder(dir: &std::path::Path) -> std::path::PathBuf {
    let folder = dir.join("sync");
    std::fs::create_dir_all(&folder).expect("sync folder");
    folder
}

fn settle(a: &mut Device, b: &mut Device, folder: &std::path::Path) {
    assert!(matches!(a.sync(folder), RoundResult::Done { .. }));
    assert!(matches!(b.sync(folder), RoundResult::Done { .. }));
    assert!(matches!(a.sync(folder), RoundResult::Done { .. }));
}

fn settings_outcome(result: &RoundResult) -> &Outcome {
    let RoundResult::Done { categories, .. } = result else {
        panic!("expected Done, got {result:?}");
    };
    categories
        .iter()
        .find(|(kind, _)| *kind == SyncCategory::Settings)
        .map(|(_, outcome)| outcome)
        .expect("settings outcome")
}

#[test]
fn two_devices_merge_daily_history_and_keep_pomodoro_local() {
    let dir = temp("daily-merge");
    let folder = sync_folder(&dir);
    let mut a = Device::new("aaaa", &dir);
    let mut b = Device::new("bbbb", &dir);

    let checkins: Vec<String> = (0..100)
        .map(|back| {
            let day_ms = START - back * 24 * 60 * 60 * 1000;
            chrono::DateTime::from_timestamp_millis(day_ms as i64)
                .expect("timestamp")
                .format("%Y-%m-%d")
                .to_string()
        })
        .collect();

    a.set_settings(daily_json(json!({
        "version": 1,
        "water": { "2027-01-13": 6, "2027-01-14": 8 },
        "habits": { "2027-01-14": [0, 2] },
        "checkins": checkins,
        "focus": { "2027-01-14": 50 },
        "note": "paper deadline",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 },
        "habitNames": ["Read", "Run", "Water"],
        "countdowns": [
            { "name": "Defense", "date": "2027-06-01" },
            { "name": "Birthday", "date": "06-15", "calendar": "lunar", "leap": true }
        ],
        "countdownAt": 0,
        "cities": ["tokyo", "london", "newYork"],
        "sunCity": "shanghai",
        "waterGoal": 10
    })));

    b.set_settings(daily_json(json!({
        "version": 1,
        "water": { "2027-01-15": 3 },
        "habits": { "2027-01-15": [1] },
        "checkins": ["2027-01-15"],
        "focus": { "2027-01-15": 25 },
        "note": "",
        "pomodoro": { "endsAt": 1_800_001_000_000_u64, "leftMs": 1_200_000, "minutes": 25 },
        "countdownAt": 1
    })));

    settle(&mut a, &mut b, &folder);

    let da = read_daily(&a);
    let db = read_daily(&b);
    for data in [&da, &db] {
        assert_eq!(data["version"], 1);
        assert_eq!(data["water"]["2027-01-13"], 6);
        assert_eq!(data["water"]["2027-01-14"], 8);
        assert_eq!(data["water"]["2027-01-15"], 3);
        assert_eq!(data["habits"]["2027-01-14"], json!([0, 2]));
        assert_eq!(data["habits"]["2027-01-15"], json!([1]));
        assert_eq!(data["focus"]["2027-01-14"], 50);
        assert_eq!(data["focus"]["2027-01-15"], 25);
        assert_eq!(data["checkins"].as_array().expect("checkins").len(), 100);
        assert_eq!(data["note"], "paper deadline");
        assert_eq!(data["habitNames"], json!(["Read", "Run", "Water"]));
        assert_eq!(
            data["countdowns"],
            json!([
                { "name": "Defense", "date": "2027-06-01" },
                { "name": "Birthday", "date": "06-15", "calendar": "lunar", "leap": true }
            ])
        );
        assert_eq!(data["cities"], json!(["tokyo", "london", "newYork"]));
        assert_eq!(data["sunCity"], "shanghai");
        assert_eq!(data["waterGoal"], 10);
    }
    assert_eq!(da["pomodoro"], json!({ "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }));
    assert_eq!(db["pomodoro"], json!({ "endsAt": 1_800_001_000_000_u64, "leftMs": 1_200_000, "minutes": 25 }));
    assert_eq!(da["countdownAt"], 0);
    assert_eq!(db["countdownAt"], 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fresh_device_defaults_do_not_clobber_populated_device() {
    let dir = temp("daily-defaults");
    let folder = sync_folder(&dir);
    let mut a = Device::new("aaaa", &dir);
    let mut b = Device::new("bbbb", &dir);

    a.set_settings(daily_json(json!({
        "version": 1,
        "water": { "2027-01-14": 4 },
        "habits": {},
        "checkins": ["2027-01-14"],
        "focus": {},
        "note": "keep me",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 },
        "habitNames": ["Stretch"],
        "countdowns": [{ "name": "Launch", "date": "2027-05-01" }],
        "countdownAt": 0,
        "cities": ["paris", "tokyo", "sydney"],
        "sunCity": "tokyo",
        "waterGoal": 12
    })));

    b.clock.wall = a.clock.wall + 60_000;
    b.set_settings(daily_json(json!({
        "version": 1,
        "water": { "2027-01-15": 1 },
        "habits": {},
        "checkins": [],
        "focus": {},
        "note": "",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }
    })));

    settle(&mut a, &mut b, &folder);

    for data in [read_daily(&a), read_daily(&b)] {
        assert_eq!(data["water"]["2027-01-14"], 4);
        assert_eq!(data["water"]["2027-01-15"], 1);
        assert_eq!(data["note"], "keep me");
        assert_eq!(data["habitNames"], json!(["Stretch"]));
        assert_eq!(data["countdowns"], json!([{ "name": "Launch", "date": "2027-05-01" }]));
        assert_eq!(data["cities"], json!(["paris", "tokyo", "sydney"]));
        assert_eq!(data["sunCity"], "tokyo");
        assert_eq!(data["waterGoal"], 12);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clearing_recent_day_and_unchecking_checkin_propagate_via_tombstones() {
    let dir = temp("daily-tombstone");
    let folder = sync_folder(&dir);
    let mut a = Device::new("aaaa", &dir);
    let mut b = Device::new("bbbb", &dir);

    a.set_settings(daily_json(json!({
        "version": 1,
        "water": { "2027-01-14": 5, "2027-01-15": 2 },
        "habits": { "2027-01-15": [0] },
        "checkins": ["2026-08-01", "2027-01-15"],
        "focus": {},
        "note": "",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }
    })));
    settle(&mut a, &mut b, &folder);

    b.clock.wall += 5_000;
    b.set_settings(daily_json(json!({
        "version": 1,
        "water": { "2027-01-14": 5 },
        "habits": {},
        "checkins": ["2027-01-15"],
        "focus": {},
        "note": "",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }
    })));
    settle(&mut b, &mut a, &folder);

    let da = read_daily(&a);
    assert_eq!(da["water"], json!({ "2027-01-14": 5 }));
    assert_eq!(da["habits"], json!({}));
    assert_eq!(da["checkins"], json!(["2027-01-15"]));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn explicit_scalar_resets_propagate_and_do_not_resurrect() {
    let dir = temp("daily-reset");
    let folder = sync_folder(&dir);
    let mut a = Device::new("aaaa", &dir);
    let mut b = Device::new("bbbb", &dir);

    a.set_settings(daily_json(json!({
        "version": 1,
        "water": {},
        "habits": {},
        "checkins": [],
        "focus": {},
        "note": "draft",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 },
        "habitNames": ["Run"],
        "countdowns": [{ "name": "Trip", "date": "2027-04-01" }],
        "countdownAt": 0,
        "cities": ["tokyo", "london", "paris"],
        "sunCity": "tokyo",
        "waterGoal": 10
    })));
    settle(&mut a, &mut b, &folder);

    b.clock.wall += 5_000;
    b.set_settings(daily_json(json!({
        "version": 1,
        "water": {},
        "habits": {},
        "checkins": [],
        "focus": {},
        "note": "",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }
    })));
    settle(&mut b, &mut a, &folder);
    settle(&mut a, &mut b, &folder);

    for data in [read_daily(&a), read_daily(&b)] {
        assert_eq!(data["note"], "");
        assert!(data.get("habitNames").is_none());
        assert!(data.get("countdowns").is_none());
        assert!(data.get("countdownAt").is_none());
        assert!(data.get("cities").is_none());
        assert!(data.get("sunCity").is_none());
        assert!(data.get("waterGoal").is_none());
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn expired_rolling_days_do_not_create_tombstones_or_resurrect_from_retired_device() {
    let dir = temp("daily-expired");
    let folder = sync_folder(&dir);
    let mut a = Device::new("aaaa", &dir);
    let mut retired = Device::new("bbbb", &dir);

    let mut old_water = Map::new();
    for day in 1..=10 {
        old_water.insert(format!("2026-09-{day:02}"), json!(4));
    }
    let initial = json!({
        "version": 1,
        "water": old_water,
        "habits": {},
        "checkins": ["2026-09-01"],
        "focus": {},
        "note": "",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }
    });
    retired.clock.wall = START - 120 * 24 * 60 * 60 * 1000;
    retired.set_settings(daily_json(initial.clone()));
    assert!(matches!(retired.sync(&folder), RoundResult::Done { .. }));

    a.set_settings(daily_json(initial));
    let first = a.sync(&folder);
    assert_eq!(settings_outcome(&first), &Outcome::Synced { changed_local: true, pushed: true });
    let da = read_daily(&a);
    assert_eq!(da["water"], json!({}));
    assert_eq!(da["checkins"], json!(["2026-09-01"]));
    assert!(a
        .settings
        .local
        .meta
        .records
        .get("fuyu-daily-widgets/water")
        .is_none_or(|stamps| stamps.tombstones.is_empty()));

    let second = a.sync(&folder);
    assert_eq!(settings_outcome(&second), &Outcome::Synced { changed_local: false, pushed: false });
    assert!(is_expired("item:fuyu-daily-widgets/water:2026-09-01", START));
    assert!(!is_expired("item:fuyu-daily-widgets/checkins:2026-09-01", START));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn older_whitelist_without_daily_widgets_leaves_settings_uncorrupted() {
    let mut old_keys = BTreeMap::new();
    old_keys.insert("fuyu-locale".to_owned(), settings_meta::Rule::Whole(settings_meta::Mode::Sync));
    let old_whitelist = Whitelist { keys: old_keys, optional_groups: BTreeMap::new() };

    let mut remote = Doc::default();
    remote.put("key:fuyu-locale", Value::String("en".into()), Hlc::from_millis(10, "new1"));
    remote.put("item:fuyu-daily-widgets/water:2027-01-15", json!(4), Hlc::from_millis(10, "new1"));
    remote.put("field:fuyu-daily-widgets/waterGoal", json!(10), Hlc::from_millis(10, "new1"));

    settings::drop_closed(&old_whitelist, &mut remote, &[]);
    assert!(remote.entries.contains_key("key:fuyu-locale"));
    assert!(!remote.entries.contains_key("field:fuyu-daily-widgets/waterGoal"));
    assert!(remote.entries.contains_key("item:fuyu-daily-widgets/water:2027-01-15"));

    let local = Local { keys: Map::new(), meta: SettingsMeta::default() };
    let next = settings::apply(&old_whitelist, &local, &remote, Part::Settings, &[]);
    assert_eq!(next.keys.get("fuyu-locale"), Some(&Value::String("en".into())));
    assert_eq!(next.keys.get(KEY), None);
}

#[test]
fn tombstone_only_doc_does_not_create_empty_daily_widgets_key() {
    let local = Local { keys: Map::new(), meta: SettingsMeta::default() };
    let mut merged = Doc::default();
    merged
        .tombstones
        .insert("item:fuyu-daily-widgets/checkins:2027-01-15".into(), Hlc::from_millis(50, "aaaa"));
    let next = settings::apply(settings_meta::whitelist(), &local, &merged, Part::Settings, &[]);
    assert!(!next.keys.contains_key(KEY));
    let stamps = next.meta.records.get("fuyu-daily-widgets/checkins").expect("checkin tombstones");
    assert_eq!(stamps.tombstones.len(), 1);
    assert_eq!(stamps.tombstones[0].id, "2027-01-15");
}

#[test]
fn profile_export_excludes_daily_widgets() {
    let mut raw = Map::new();
    raw.insert("fuyu-locale".into(), Value::String("zh-CN".into()));
    raw.insert(KEY.into(), json!({ "version": 1, "note": "private" }));
    let mut left_out = Vec::new();
    let cleaned = clean_settings(raw, &mut left_out);
    assert_eq!(cleaned.get("fuyu-locale"), Some(&Value::String("zh-CN".into())));
    assert!(!cleaned.contains_key(KEY));
    assert!(left_out.iter().any(|item| item == KEY));

    let mut clock = Clock::new("dev1");
    let before = daily_json(json!({
        "version": 1,
        "water": { "2027-01-15": 1 },
        "habits": {},
        "checkins": [],
        "focus": {},
        "note": "",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }
    }));
    let after = daily_json(json!({
        "version": 1,
        "water": { "2027-01-15": 1 },
        "habits": {},
        "checkins": [],
        "focus": {},
        "note": "",
        "pomodoro": { "endsAt": 1_800_000_500_000_u64, "leftMs": 1_000_000, "minutes": 25 },
        "countdownAt": 2
    }));
    let base_meta = settings_meta::restamp(settings_meta::whitelist(), Some(&before), &before, &SettingsMeta::default(), &mut clock, START);
    let next_meta = settings_meta::restamp(settings_meta::whitelist(), Some(&before), &after, &base_meta, &mut clock, START + 5_000);
    assert_eq!(next_meta, base_meta);
}

const DAY: u64 = 24 * 60 * 60 * 1000;

fn now_ms() -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis()).expect("clock")
}

fn day_back(days: u64) -> String {
    chrono::DateTime::from_timestamp_millis((now_ms() - days * DAY) as i64).expect("timestamp").format("%Y-%m-%d").to_string()
}

fn page(value: Value) -> Value {
    let mut full = json!({
        "version": 1, "water": {}, "habits": {}, "checkins": [], "focus": {}, "note": "",
        "pomodoro": { "endsAt": null, "leftMs": 1_500_000, "minutes": 25 }
    });
    for (field, given) in value.as_object().expect("page object") {
        full[field] = given.clone();
    }
    full
}

fn write_from_page(device: &mut Device, dir: &std::path::Path, before: Option<&Value>, after: &Value, found: bool) {
    let home = dir.join(format!("home-{}", device.id));
    if !home.exists() {
        let locale = SettingChange { key: "fuyu-locale".into(), after: Some("en".into()), ..SettingChange::default() };
        store::commit(&home, &[locale], true, None).expect("settings file from the old version");
    }
    let change: SettingChange = serde_json::from_value(json!({
        "key": KEY, "before": before.map(Value::to_string), "after": after.to_string(), "found": found
    }))
    .expect("change");
    store::commit(&home, &[change], false, None).expect("write from the page");
    let keys = store::current_keys(&home).expect("settings").expect("settings file");
    let mut meta = settings_meta::load(&home.join(settings_meta::FILE_NAME)).expect("times");
    let records = meta.records.values_mut().flat_map(|record| record.items.values_mut());
    for stamp in records.chain(meta.fields.values_mut().flat_map(|fields| fields.values_mut())) {
        stamp.device = device.id.clone();
    }
    device.settings.local = Local { keys, meta };
}

fn upgrade(device: &mut Device, dir: &std::path::Path, data: &Value) {
    write_from_page(device, dir, None, data, true);
}

fn set_at(device: &mut Device, wall: u64, data: Value) {
    device.clock.wall = wall;
    device.set_settings(daily_json(data));
}

#[test]
fn data_found_at_upgrade_does_not_override_what_another_device_changed() {
    let dir = temp("daily-upgrade");
    let folder = sync_folder(&dir);
    let (mut a, mut b) = (Device::new("aaaa", &dir), Device::new("bbbb", &dir));
    let day = day_back(3);

    set_at(&mut a, now_ms() - DAY, page(json!({ "water": { day.as_str(): 8 }, "note": "new note" })));
    upgrade(&mut b, &dir, &page(json!({ "water": { day.as_str(): 2 }, "note": "stale note" })));
    settle(&mut a, &mut b, &folder);

    for data in [read_daily(&a), read_daily(&b)] {
        assert_eq!(data["note"], "new note");
        assert_eq!(data["water"][&day], 8);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn data_found_at_upgrade_stays_older_when_the_old_version_already_carried_the_others() {
    let dir = temp("daily-upgrade-base");
    let folder = sync_folder(&dir);
    let (mut a, mut b) = (Device::new("aaaa", &dir), Device::new("bbbb", &dir));
    let day = day_back(3);

    set_at(&mut a, now_ms() - DAY, page(json!({ "water": { day.as_str(): 8 }, "note": "new note" })));
    settle(&mut a, &mut b, &folder);
    upgrade(&mut b, &dir, &page(json!({ "water": { day.as_str(): 2 }, "note": "stale note" })));
    b.clock.wall = now_ms() + 60_000;
    settle(&mut b, &mut a, &folder);

    for data in [read_daily(&a), read_daily(&b)] {
        assert_eq!(data["note"], "new note");
        assert_eq!(data["water"][&day], 8);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn days_found_at_upgrade_on_two_devices_that_already_sync_end_up_the_same_and_lose_nothing() {
    let dir = temp("daily-upgrade-both");
    let folder = sync_folder(&dir);
    let (mut a, mut b) = (Device::new("aaaa", &dir), Device::new("bbbb", &dir));
    let day = day_back(3);
    settle(&mut a, &mut b, &folder);

    upgrade(&mut a, &dir, &page(json!({ "water": { day.as_str(): 5 }, "focus": { day.as_str(): 25 }, "habits": { day.as_str(): [0] }, "note": "one" })));
    upgrade(&mut b, &dir, &page(json!({ "water": { day.as_str(): 3 }, "focus": { day.as_str(): 50 }, "habits": { day.as_str(): [1] }, "note": "two" })));
    settle(&mut a, &mut b, &folder);
    settle(&mut b, &mut a, &folder);

    let (da, db) = (read_daily(&a), read_daily(&b));
    for data in [&da, &db] {
        assert_eq!(data["water"][&day], 5);
        assert_eq!(data["focus"][&day], 50);
        assert_eq!(data["habits"][&day], json!([0, 1]));
    }
    assert_eq!(da["note"], db["note"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_edit_that_arrives_with_the_upgrade_only_counts_what_it_changed() {
    let dir = temp("daily-upgrade-edit");
    let folder = sync_folder(&dir);
    let (mut a, mut b) = (Device::new("aaaa", &dir), Device::new("bbbb", &dir));
    let (old_day, today) = (day_back(3), day_back(0));

    set_at(&mut a, now_ms() - DAY, page(json!({ "water": { old_day.as_str(): 8 }, "note": "new note" })));
    let stale = page(json!({ "water": { old_day.as_str(): 2 }, "note": "stale note" }));
    let clicked = page(json!({ "water": { old_day.as_str(): 2, today.as_str(): 1 }, "note": "stale note" }));
    write_from_page(&mut b, &dir, Some(&stale), &clicked, false);
    settle(&mut a, &mut b, &folder);

    for data in [read_daily(&a), read_daily(&b)] {
        assert_eq!(data["note"], "new note");
        assert_eq!(data["water"][&old_day], 8);
        assert_eq!(data["water"][&today], 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_first_thing_ever_written_is_an_edit() {
    let dir = temp("daily-first-write");
    let folder = sync_folder(&dir);
    let (mut a, mut b) = (Device::new("aaaa", &dir), Device::new("bbbb", &dir));

    set_at(&mut a, now_ms() - DAY, page(json!({ "note": "yesterday" })));
    settle(&mut a, &mut b, &folder);
    write_from_page(&mut b, &dir, None, &page(json!({ "note": "typed just now" })), false);
    b.clock.wall = now_ms() + 60_000;
    settle(&mut b, &mut a, &folder);

    for data in [read_daily(&a), read_daily(&b)] {
        assert_eq!(data["note"], "typed just now");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
