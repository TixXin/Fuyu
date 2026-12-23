use serde_json::json;
use std::{fs, path::PathBuf};

use super::model::{is_date, validate, TodosData, TodosFile, FILE_VERSION};
use super::store::{load, save, write_new, LoadError};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("focusd-todos-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn sample() -> TodosFile {
    serde_json::from_value(json!({
        "version": FILE_VERSION,
        "revision": 3,
        "date": "2026-11-05",
        "todos": [{ "id": "a", "title": "写报告", "completed": false, "createdAt": 1762300000000u64 }],
        "scheduled": [{ "id": "s", "title": "later", "date": "2026-11-09", "createdAt": 0 }],
        "archives": [
            { "date": "2026-11-04", "todos": [], "dailyNote": "note", "savedAt": 0, "savedToDisk": false },
            { "date": "2026-11-03", "todos": [], "dailyNote": "", "savedAt": 1.5, "savedToDisk": true, "filePath": "D:\\x.md" }
        ],
        "dailyNote": "今天",
        "activeTodoId": "a"
    }))
    .expect("sample")
}

#[test]
fn todos_json_keeps_the_javascript_shape_and_numbers() {
    let file = sample();
    let text = serde_json::to_string(&file).expect("encode");
    assert!(text.contains("\"createdAt\":1762300000000"), "{text}");
    assert!(text.contains("\"savedAt\":1.5"));
    assert!(text.contains("\"activeTodoId\":\"a\""));
    assert_eq!(text.matches("filePath").count(), 1);
    let back: TodosFile = serde_json::from_str(&text).expect("decode");
    assert_eq!(back, file);
}

#[test]
fn validation_refuses_what_normalize_never_produces() {
    let base = sample().data;
    let broken = |change: fn(&mut TodosData)| {
        let mut data = base.clone();
        change(&mut data);
        validate(&data)
    };
    assert!(validate(&base).is_ok());
    assert!(broken(|data| data.todos[0].title = "  ".into()).is_err());
    assert!(broken(|data| data.todos[0].title = " padded".into()).is_err());
    assert!(broken(|data| data.todos[0].id.clear()).is_err());
    assert!(broken(|data| data.scheduled[0].date = "2026-02-30".into()).is_err());
    assert!(broken(|data| data.archives[0].date.clear()).is_err());
    assert!(broken(|data| data.active_todo_id = Some(String::new())).is_err());
    assert!(broken(|data| data.date = "not a date".into()).is_ok());
}

#[test]
fn dates_are_real_calendar_days() {
    assert!(is_date("2024-02-29"));
    assert!(!is_date("2025-02-29"));
    assert!(is_date("2000-02-29"));
    assert!(!is_date("1900-02-29"));
    assert!(!is_date("2026-13-01"));
    assert!(!is_date("2026-1-01"));
    assert!(!is_date("2026-01-0a"));
}

#[test]
fn save_replaces_the_file_atomically_and_reads_it_back() {
    let dir = temp_dir("save");
    let path = dir.join("todos.json");
    assert_eq!(load(&path).expect("missing is fine"), None);
    let mut file = sample();
    save(&path, &file).expect("first save");
    file.revision += 1;
    file.data.daily_note = "changed".into();
    save(&path, &file).expect("second save");
    assert_eq!(load(&path).expect("load"), Some(file));
    assert!(!dir.join("todos.json.tmp").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn damaged_newer_or_invalid_files_are_errors_not_empty_data() {
    let dir = temp_dir("damaged");
    let path = dir.join("todos.json");
    fs::write(&path, "{ not json").expect("write");
    assert!(matches!(load(&path), Err(LoadError::Damaged(_))));
    let mut newer = serde_json::to_value(sample()).expect("value");
    newer["version"] = json!(FILE_VERSION + 1);
    newer["todos"] = json!({ "byId": {} });
    fs::write(&path, newer.to_string()).expect("write");
    assert!(matches!(load(&path), Err(LoadError::Newer(_))));
    let mut empty_title = serde_json::to_value(sample()).expect("value");
    empty_title["todos"][0]["title"] = json!("");
    fs::write(&path, empty_title.to_string()).expect("write");
    assert!(matches!(load(&path), Err(LoadError::Damaged(_))));
    let mut bad = sample();
    bad.data.todos[0].title = String::new();
    assert!(save(&path, &bad).is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn large_archives_round_trip() {
    let dir = temp_dir("large");
    let path = dir.join("todos.json");
    let mut file = sample();
    file.data.archives = (0..3000)
        .map(|day| {
            serde_json::from_value(json!({
                "date": format!("day-{day}"),
                "todos": (0..10).map(|n| json!({ "id": format!("{day}-{n}"), "title": format!("todo {n}"), "completed": n % 2 == 0, "createdAt": day * 10 + n })).collect::<Vec<_>>(),
                "dailyNote": "x".repeat(200),
                "savedAt": day,
                "savedToDisk": false
            }))
            .expect("archive")
        })
        .collect();
    save(&path, &file).expect("save");
    assert_eq!(load(&path).expect("load"), Some(file));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn backups_never_overwrite() {
    let dir = temp_dir("backup");
    let path = dir.join("todos-migration-backup.json");
    write_new(&path, b"first").expect("first");
    assert!(write_new(&path, b"second").is_err());
    assert_eq!(fs::read_to_string(&path).expect("read"), "first");
    let _ = fs::remove_dir_all(dir);
}

mod migration_tests {
    use serde_json::json;
    use std::fs;

    use super::super::migration::{migrate, plan, prune_reimport_copies, source_hash, LocalTodoKeys, Plan};
    use super::super::model::TodosData;
    use super::super::recovery::{restore, Notice, REIMPORTED, RESTORED_BACKUP, RESTORED_OLD, STARTED_EMPTY};
    use super::super::service::{patched, TodosChange};
    use super::super::store::{load, save, LoadError};
    use super::{sample, temp_dir};

    fn keys(todos: &str) -> LocalTodoKeys {
        LocalTodoKeys { todos: Some(todos.into()), current_date: Some("2026-11-05".into()), ..Default::default() }
    }

    fn data(title: &str) -> TodosData {
        serde_json::from_value(json!({
            "date": "2026-11-05",
            "todos": [{ "id": "a", "title": title, "completed": false, "createdAt": 1 }],
            "scheduled": [], "archives": [], "dailyNote": "", "activeTodoId": null
        }))
        .expect("data")
    }

    fn backups(dir: &std::path::Path, prefix: &str) -> usize {
        fs::read_dir(dir).expect("list").filter(|entry| entry.as_ref().expect("entry").file_name().to_string_lossy().starts_with(prefix)).count()
    }

    #[test]
    fn the_plan_never_replaces_a_file_it_cannot_read_or_with_empty_storage() {
        let mut file = sample();
        file.migration = Some(serde_json::from_value(json!({ "version": 1, "fromAppVersion": "x", "at": 0, "sourceHash": "h" })).expect("migration"));
        let some = Ok(Some(file));
        assert_eq!(plan(&some, "h", false, false), Ok(Plan::UseFile));
        assert_eq!(plan(&some, "other", true, false), Ok(Plan::UseFile));
        assert_eq!(plan(&some, "other", false, false), Ok(Plan::Import { keep_old: true, reimport: true }));
        assert_eq!(plan(&some, "other", false, true), Ok(Plan::UseFile));
        assert_eq!(plan(&Ok(None), "h", true, false), Ok(Plan::Import { keep_old: false, reimport: false }));
        assert_eq!(plan(&Err(LoadError::Damaged("x".into())), "h", false, false), Ok(Plan::Import { keep_old: true, reimport: false }));
        assert!(plan(&Err(LoadError::Newer("x".into())), "h", false, false).is_err());
        assert!(plan(&Err(LoadError::Unreadable("x".into())), "h", false, false).is_err());
    }

    #[test]
    fn the_source_hash_changes_with_any_key_and_tells_missing_from_empty() {
        let base = keys("[]");
        assert_eq!(source_hash(&base), source_hash(&keys("[]")));
        assert_ne!(source_hash(&base), source_hash(&keys("[ ]")));
        let mut note = base.clone();
        note.daily_note = Some(String::new());
        assert_ne!(source_hash(&base), source_hash(&note));
    }

    #[test]
    fn first_run_imports_and_backs_up_then_later_runs_keep_the_file() {
        let dir = temp_dir("migrate-first");
        let (file, notice) = migrate(&dir, &keys("[raw]"), data("one"), "0.3.0").expect("migrate");
        assert_eq!(notice, None);
        assert_eq!(file.revision, 0);
        assert_eq!(file.migration.as_ref().map(|m| m.from_app_version.as_str()), Some("0.3.0"));
        let backup: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("todos-migration-backup.json")).expect("backup")).expect("json");
        assert_eq!(backup["keys"]["focusd-island-todos"], "[raw]");
        assert_eq!(backup["keys"]["focusd-island-daily-note"], serde_json::Value::Null);

        let (again, notice) = migrate(&dir, &keys("[raw]"), data("ignored"), "0.3.0").expect("again");
        assert_eq!((again.data.todos[0].title.as_str(), notice), ("one", None));
        let (cleared, _) = migrate(&dir, &LocalTodoKeys::default(), data("ignored"), "0.3.0").expect("cleared");
        assert_eq!(cleared.data.todos[0].title, "one");
        assert_eq!(backups(&dir, "todos.before-reimport-"), 0);
        assert_eq!(backups(&dir, "todos-migration-backup"), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn storage_left_behind_by_a_failed_start_never_replaces_the_file() {
        let dir = temp_dir("migrate-stale-fallback");
        migrate(&dir, &keys("[v1]"), data("one"), "0.3.0").expect("migrate");
        let mut stale = keys("[stale]");
        stale.migrated = Some("{\"at\":1}".into());
        for _ in 0..2 {
            let (file, notice) = migrate(&dir, &stale, data("stale"), "0.3.0").expect("keep");
            assert_eq!((file.data.todos[0].title.as_str(), file.revision, notice), ("one", 0, None));
        }
        assert_eq!(backups(&dir, "todos.before-reimport-"), 0);
        assert_eq!(backups(&dir, "todos-migration-backup"), 2);
        let marker_only = LocalTodoKeys { migrated: Some("{}".into()), ..Default::default() };
        assert_eq!(migrate(&dir, &marker_only, data("x"), "0.3.0").expect("empty").0.data.todos[0].title, "one");
        assert_eq!(backups(&dir, "todos-migration-backup"), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn changes_from_an_older_version_are_reimported_after_a_backup() {
        let dir = temp_dir("migrate-reimport");
        migrate(&dir, &keys("[v1]"), data("one"), "0.3.0").expect("migrate");
        let before = fs::read_to_string(dir.join("todos.json")).expect("file");
        let (file, notice) = migrate(&dir, &keys("[changed in 0.2.14]"), data("two"), "0.3.0").expect("reimport");
        assert_eq!((file.data.todos[0].title.as_str(), file.revision, notice), ("two", 1, Some(Notice::new(REIMPORTED))));
        let copies: Vec<_> = fs::read_dir(&dir).expect("list").map(|e| e.expect("entry").path()).filter(|p| p.to_string_lossy().contains("before-reimport")).collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(fs::read_to_string(&copies[0]).expect("copy"), before);
        assert_eq!(backups(&dir, "todos-migration-backup"), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_the_newest_reimport_copies_are_kept() {
        let dir = temp_dir("migrate-prune");
        fs::create_dir_all(&dir).expect("dir");
        for stamp in [5, 40, 100, 7, 300] {
            fs::write(dir.join(format!("todos.before-reimport-{stamp}.json")), "{}").expect("copy");
        }
        for other in ["todos.before-reimport-x.json", "todos-migration-backup-1.json", "todos.json"] {
            fs::write(dir.join(other), "{}").expect("other");
        }
        prune_reimport_copies(&dir);
        let mut left: Vec<String> = fs::read_dir(&dir).expect("list").map(|e| e.expect("entry").file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(
            left,
            [
                "todos-migration-backup-1.json",
                "todos.before-reimport-100.json",
                "todos.before-reimport-300.json",
                "todos.before-reimport-40.json",
                "todos.before-reimport-x.json",
                "todos.json"
            ]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn switching_between_two_builds_does_not_reimport_their_old_copies() {
        let dir = temp_dir("migrate-two-builds");
        migrate(&dir, &keys("[release]"), data("one"), "0.3.0").expect("release");
        migrate(&dir, &keys("[dev]"), data("two"), "0.3.0").expect("dev");
        let path = dir.join("todos.json");
        let mut file: crate::todos::model::TodosFile = serde_json::from_str(&fs::read_to_string(&path).expect("file")).expect("json");
        file.data.todos[0].title = "made in dev".into();
        fs::write(&path, serde_json::to_string(&file).expect("encode")).expect("write");
        for build in ["[release]", "[dev]", "[release]"] {
            let (now, notice) = migrate(&dir, &keys(build), data("stale"), "0.3.0").expect("switch");
            assert_eq!((now.data.todos[0].title.as_str(), notice), ("made in dev", None));
        }
        assert_eq!(backups(&dir, "todos.before-reimport-"), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_file_comes_back_from_the_last_save_instead_of_the_old_storage() {
        let dir = temp_dir("restore-backup");
        let path = dir.join("todos.json");
        let (mut file, _) = migrate(&dir, &keys("[old]"), data("old"), "0.3.0").expect("first start");
        file.data = sample().data;
        file.revision = 3;
        save(&path, &file).expect("save");
        fs::write(&path, "{ half").expect("damage");
        let (file, notice) = migrate(&dir, &keys("[old]"), data("old"), "0.3.0").expect("migrate");
        let notice = notice.expect("the user is told");
        assert_eq!((file.data.todos[0].title.as_str(), file.revision, notice.kind), ("写报告", 3, RESTORED_BACKUP));
        assert!(notice.backup_at.is_some());
        assert_eq!(fs::read_to_string(notice.kept_file.expect("kept")).expect("read"), "{ half");
        assert_eq!(load(&path).expect("load").expect("present").data, sample().data);
        assert_eq!(restore(&dir), Ok(None));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_file_comes_back_but_an_unreadable_one_is_left_alone() {
        let dir = temp_dir("restore-missing");
        let path = dir.join("todos.json");
        assert_eq!(restore(&dir), Ok(None));
        save(&path, &sample()).expect("save");
        fs::remove_file(&path).expect("remove");
        let notice = restore(&dir).expect("restore").expect("the user is told");
        assert_eq!((notice.kind, notice.kept_file), (RESTORED_BACKUP, None));
        assert_eq!(load(&path).expect("load"), Some(sample()));

        fs::remove_file(&path).expect("remove");
        fs::create_dir(&path).expect("a folder cannot be read as a file");
        assert_eq!(restore(&dir), Ok(None));
        assert!(migrate(&dir, &keys("[old]"), data("old"), "0.3.0").is_err());
        assert!(path.is_dir());
        assert_eq!(backups(&dir, "todos.json.bad-"), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_file_without_a_copy_or_old_data_starts_empty_and_says_so() {
        let dir = temp_dir("restore-empty");
        for damaged_copy in [false, true] {
            fs::write(dir.join("todos.json"), "{}").expect("write");
            let _ = fs::remove_file(dir.join("todos.json.bak"));
            if damaged_copy {
                fs::write(dir.join("todos.json.bak"), "{ half").expect("write");
            }
            let empty = TodosData { date: "2026-11-05".into(), ..TodosData::default() };
            let (_, notice) = migrate(&dir, &LocalTodoKeys::default(), empty, "0.3.0").expect("migrate");
            assert_eq!(notice.expect("the user is told").kind, STARTED_EMPTY);
        }
        assert_eq!(backups(&dir, "todos.json.bad-"), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_file_stays_until_what_replaces_it_is_saved() {
        let dir = temp_dir("restore-unsaved");
        let path = dir.join("todos.json");
        let blocked = dir.join("todos.json.tmp");
        let untouched = || {
            assert_eq!(fs::read_to_string(&path).expect("read"), "{ half");
            assert_eq!(backups(&dir, "todos.json.bad-"), 0);
        };
        fs::write(&path, "{ half").expect("write");
        assert!(migrate(&dir, &keys("[old]"), data(""), "0.3.0").is_err());
        untouched();
        fs::create_dir(&blocked).expect("a folder in the way of the new file");
        assert!(migrate(&dir, &keys("[old]"), data("one"), "0.3.0").is_err());
        untouched();
        fs::remove_dir(&blocked).expect("clear");
        let (file, notice) = migrate(&dir, &keys("[old]"), data("one"), "0.3.0").expect("migrate");
        let notice = notice.expect("the user is told");
        assert_eq!((file.data.todos[0].title.as_str(), notice.kind), ("one", RESTORED_OLD));
        let kept = notice.kept_file.expect("kept");
        assert_eq!(fs::read_to_string(&kept).expect("read"), "{ half");
        fs::remove_file(kept).expect("clear");

        fs::write(&path, "{ half").expect("damage");
        fs::create_dir(&blocked).expect("a folder in the way of the new file");
        assert!(restore(&dir).is_err());
        untouched();
        fs::remove_dir(&blocked).expect("clear");
        let notice = restore(&dir).expect("restore").expect("the user is told");
        assert!(notice.kind == RESTORED_BACKUP && notice.kept_file.is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_from_before_backups_gets_one_at_the_next_start() {
        let dir = temp_dir("restore-first-backup");
        let path = dir.join("todos.json");
        fs::write(&path, serde_json::to_string(&sample()).expect("encode")).expect("write");
        for stale in [None, Some("{ older")] {
            if let Some(text) = stale {
                fs::write(dir.join("todos.json.bak"), text).expect("write");
            }
            assert_eq!(restore(&dir), Ok(None));
            assert_eq!(load(&dir.join("todos.json.bak")).expect("load"), Some(sample()));
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn damaged_files_are_kept_and_newer_or_bad_data_change_nothing() {
        let dir = temp_dir("migrate-damaged");
        fs::write(dir.join("todos.json"), "{ half").expect("write");
        let (file, notice) = migrate(&dir, &keys("[]"), data("one"), "0.3.0").expect("migrate");
        let notice = notice.expect("the user is told");
        assert_eq!((file.data.todos.len(), notice.kind, notice.backup_at), (1, RESTORED_OLD, None));
        assert_eq!(fs::read_to_string(notice.kept_file.expect("kept")).expect("read"), "{ half");
        assert_eq!(backups(&dir, "todos.json.bad-"), 1);

        let newer = json!({ "version": 99, "anything": true }).to_string();
        fs::write(dir.join("todos.json"), &newer).expect("write");
        assert!(migrate(&dir, &keys("[x]"), data("two"), "0.3.0").is_err());
        assert_eq!(fs::read_to_string(dir.join("todos.json")).expect("file"), newer);

        let other = temp_dir("migrate-invalid");
        assert!(migrate(&other, &keys("[x]"), data(""), "0.3.0").is_err());
        assert!(matches!(load(&other.join("todos.json")), Ok(None)));
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(other);
    }

    #[test]
    fn changes_replace_only_the_fields_they_carry() {
        let base = data("one");
        let change: TodosChange = serde_json::from_value(json!({ "dailyNote": "n" })).expect("change");
        let next = patched(&base, &change);
        assert_eq!((next.daily_note.as_str(), next.todos.len()), ("n", 1));
        let mut active = base.clone();
        active.active_todo_id = Some("a".into());
        let cleared: TodosChange = serde_json::from_value(json!({ "activeTodoId": null })).expect("change");
        assert_eq!(patched(&active, &cleared).active_todo_id, None);
        let untouched: TodosChange = serde_json::from_value(json!({})).expect("change");
        assert_eq!(patched(&active, &untouched).active_todo_id.as_deref(), Some("a"));
    }
}

mod call_tests {
    use serde_json::{json, Value};

    use super::super::calls::{new_todo_id, newly_completed, run, todos_reason};
    use super::super::model::{TodosData, TodosFile, FILE_VERSION};
    use super::super::service::{changed_fields, patched, without_conflicts, OutsideChanges, TodosChange};
    use super::super::stamps::{fill_missing, restamp};
    use super::super::store::{load, save};
    use super::temp_dir;
    use crate::sync::{Clock, Hlc};

    fn data() -> TodosData {
        serde_json::from_value(json!({
            "date": "2026-11-05",
            "todos": [
                { "id": "a", "title": "first", "completed": false, "createdAt": 1 },
                { "id": "b", "title": "second", "completed": false, "createdAt": 2 }
            ],
            "scheduled": [{ "id": "s", "title": "later", "date": "2026-11-20", "createdAt": 5 }],
            "archives": [], "dailyNote": "", "activeTodoId": "a"
        }))
        .expect("data")
    }

    fn call(method: &str, params: Value) -> Result<(Value, Option<TodosData>), (u16, String)> {
        run(method, &params, &data(), "new-id", 99).map(|outcome| (outcome.result, outcome.next))
    }

    #[test]
    fn list_and_get_change_nothing() {
        let (list, next) = call("todos.list", Value::Null).expect("list");
        assert_eq!(next, None);
        assert_eq!(list["activeTodoId"], "a");
        assert_eq!(list["scheduled"][0]["id"], "s");
        assert_eq!(call("note.get", json!({})).expect("note").0, json!({ "date": "2026-11-05", "note": "" }));
    }

    #[test]
    fn add_puts_todos_on_top_or_on_a_later_day() {
        let (todo, next) = call("todos.add", json!({ "title": "  new  " })).expect("add");
        assert_eq!(todo, json!({ "id": "new-id", "title": "new", "completed": false, "createdAt": 99 }));
        assert_eq!(next.expect("next").todos[0].id, "new-id");
        let (later, next) = call("todos.add", json!({ "title": "x", "date": "2026-11-10" })).expect("later");
        assert_eq!(later["date"], "2026-11-10");
        let next = next.expect("next");
        assert_eq!(next.scheduled.iter().map(|todo| todo.id.as_str()).collect::<Vec<_>>(), vec!["new-id", "s"]);
        assert_eq!(next.todos.len(), 2);
        let today = call("todos.add", json!({ "title": "x", "date": "2026-11-05" })).expect("today").1.expect("next");
        assert_eq!(today.todos.len(), 3);
    }

    #[test]
    fn add_takes_an_optional_project() {
        let (todo, _) = call("todos.add", json!({ "title": "x", "project": "  工作  " })).expect("project");
        assert_eq!(todo["project"], "工作");
        let (later, _) = call("todos.add", json!({ "title": "x", "date": "2026-11-10", "project": "a".repeat(30) })).expect("later");
        assert_eq!(later["project"], "a".repeat(20));
        let (blank, _) = call("todos.add", json!({ "title": "x", "project": "  " })).expect("blank");
        assert!(blank.get("project").is_none());
        assert_eq!(call("todos.add", json!({ "title": "x", "project": 3 })).expect_err("number").0, 400);
    }

    #[test]
    fn add_takes_an_optional_note_for_todos_on_the_list() {
        let (todo, _) = call("todos.add", json!({ "title": "x", "note": "![截图](</a b.png>)" })).expect("note");
        assert_eq!(todo["note"], "![截图](</a b.png>)");
        let (scheduled, next) = call("todos.add", json!({ "title": "x", "date": "2026-11-20", "note": "未来待办备注 ![截图](</kept/later.png>)" })).expect("scheduled note");
        assert_eq!(scheduled["note"], "未来待办备注 ![截图](</kept/later.png>)");
        let saved = next.expect("next").scheduled.into_iter().find(|todo| todo.id == "new-id").expect("scheduled entry");
        assert_eq!(saved.note.as_deref(), Some("未来待办备注 ![截图](</kept/later.png>)"));
        let (plain, _) = call("todos.add", json!({ "title": "x", "note": "  " })).expect("blank note");
        assert!(plain.get("note").is_none());
        assert!(call("todos.add", json!({ "title": "x", "note": 3 })).is_err());
        assert!(call("todos.add", json!({ "title": "x", "note": "a".repeat(1001) })).is_err());
    }

    #[test]
    fn add_refuses_bad_titles_and_dates() {
        for params in [json!({}), json!({ "title": "   " }), json!({ "title": 5 }), json!({ "title": "x".repeat(501) })] {
            assert!(call("todos.add", params).expect_err("title").1.contains("title"));
        }
        assert!(call("todos.add", json!({ "title": "x".repeat(500) })).is_ok());
        assert!(call("todos.add", json!({ "title": "😀".repeat(251) })).is_err());
        assert_eq!(call("todos.add", json!({ "title": "x", "date": "2026-1-5" })).expect_err("date").0, 400);
        assert_eq!(call("todos.add", json!({ "title": "x", "date": "2026-02-30" })).expect_err("date").0, 400);
        assert!(call("todos.add", json!({ "title": "x", "date": "2026-11-01" })).expect_err("past").1.contains("2026-11-05"));
    }

    #[test]
    fn update_and_remove_find_the_todo_and_clear_the_active_one() {
        assert_eq!(call("todos.update", json!({ "id": "zzz" })).expect_err("missing").0, 404);
        assert_eq!(call("todos.update", json!({ "id": 1 })).expect_err("number id").0, 404);
        assert_eq!(call("todos.update", json!({ "id": "a", "title": "" })).expect_err("title").0, 400);
        assert_eq!(call("todos.update", json!({ "id": "a", "completed": "yes" })).expect_err("bool").0, 400);
        let (todo, next) = call("todos.update", json!({ "id": "a", "title": " renamed ", "completed": true })).expect("update");
        assert_eq!((todo["title"].clone(), todo["completed"].clone()), (json!("renamed"), json!(true)));
        assert_eq!(next.expect("next").active_todo_id, None);
        let (_, next) = call("todos.update", json!({ "id": "b", "completed": true })).expect("other");
        assert_eq!(next.expect("next").active_todo_id.as_deref(), Some("a"));

        assert_eq!(call("todos.remove", json!({ "id": "zzz" })).expect_err("missing").0, 404);
        let (removed, next) = call("todos.remove", json!({ "id": "a" })).expect("remove");
        assert_eq!(removed, json!({ "id": "a" }));
        let next = next.expect("next");
        assert_eq!((next.todos.len(), next.active_todo_id), (1, None));
    }

    #[test]
    fn get_update_and_remove_work_on_scheduled_todos_and_move_across_lists() {
        let (got_today, next) = call("todos.get", json!({ "id": "a" })).expect("get today");
        assert_eq!((got_today["title"].clone(), next), (json!("first"), None));
        let (got_sched, _) = call("todos.get", json!({ "id": "s" })).expect("get scheduled");
        assert_eq!(got_sched["date"], "2026-11-20");
        assert_eq!(call("todos.get", json!({ "id": "zzz" })).expect_err("missing").0, 404);

        let (renamed, next) = call(
            "todos.update",
            json!({ "id": "s", "title": "  later updated  ", "project": "工作", "note": "备注", "deadline": "2026-11-25", "date": "2026-11-18" }),
        )
        .expect("update scheduled");
        assert_eq!(renamed["title"], "later updated");
        assert_eq!(renamed["date"], "2026-11-18");
        assert_eq!(renamed["project"], "工作");
        assert_eq!(renamed["note"], "备注");
        assert_eq!(renamed["deadline"], "2026-11-25");
        let after_sched = next.expect("next");
        assert_eq!(after_sched.scheduled[0].date, "2026-11-18");

        let (cleared, _) = run("todos.update", &json!({ "id": "s", "project": null, "note": "", "deadline": null }), &after_sched, "", 99).map(|o| (o.result, o.next)).expect("clear");
        assert!(cleared.get("project").is_none() && cleared.get("note").is_none() && cleared.get("deadline").is_none());

        assert_eq!(call("todos.update", json!({ "id": "s", "completed": true })).expect_err("scheduled complete").0, 400);
        assert_eq!(call("todos.update", json!({ "id": "s", "addFocusMinutes": 10 })).expect_err("scheduled focus").0, 400);
        assert_eq!(call("todos.update", json!({ "id": "s", "date": "2026-11-01" })).expect_err("past date").0, 400);

        let (moved_today, next) = call("todos.update", json!({ "id": "s", "date": "2026-11-05", "completed": true })).expect("move to today and complete");
        assert_eq!((moved_today["id"].clone(), moved_today["completed"].clone()), (json!("s"), json!(true)));
        let next = next.expect("next");
        assert!(next.scheduled.is_empty());
        assert_eq!(next.todos[0].id, "s");
        assert_eq!(super::super::calls::newly_completed(&data(), &next), vec!["s".to_string()]);

        let (postponed, next) = call("todos.update", json!({ "id": "a", "date": "2026-11-12", "project": "延期" })).expect("move today to scheduled");
        assert_eq!((postponed["id"].clone(), postponed["date"].clone(), postponed["project"].clone()), (json!("a"), json!("2026-11-12"), json!("延期")));
        let next = next.expect("next");
        assert_eq!(next.todos.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["b"]);
        assert_eq!(next.active_todo_id, None);
        assert_eq!(next.scheduled.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["a", "s"]);

        let mut completed_today = data();
        completed_today.todos[0].completed = true;
        assert_eq!(run("todos.update", &json!({ "id": "a", "date": "2026-11-12" }), &completed_today, "", 99).expect_err("completed cannot postpone").0, 400);

        let (removed, next) = call("todos.remove", json!({ "id": "s" })).expect("remove scheduled");
        assert_eq!(removed, json!({ "id": "s" }));
        let next = next.expect("next");
        assert!(next.scheduled.is_empty());
        let mut clock = crate::sync::Clock::new("dev-1");
        let stamped = super::super::stamps::restamp(&data(), next, &mut clock, 5000);
        assert!(stamped.tombstones.iter().any(|tomb| tomb.id == "s"));
    }

    #[test]
    fn external_ref_supports_idempotent_upsert_filtering_and_rollover_preservation() {
        assert_eq!(call("todos.add", json!({ "title": "x", "source": "ticktick" })).expect_err("missing externalId").0, 400);
        assert_eq!(call("todos.add", json!({ "title": "x", "externalId": "t-1" })).expect_err("missing source").0, 400);
        assert_eq!(call("todos.add", json!({ "title": "x", "source": "Bad Source", "externalId": "t-1" })).expect_err("bad source").0, 400);
        assert_eq!(call("todos.add", json!({ "title": "x", "source": "ticktick", "externalId": "has space" })).expect_err("bad externalId").0, 400);
        assert_eq!(call("todos.list", json!({ "externalId": "t-1" })).expect_err("externalId needs source").0, 400);

        let (created, next) = call(
            "todos.add",
            json!({ "title": "sync task", "date": "2026-11-12", "project": "inbox", "source": "ticktick", "externalId": "tt:123" }),
        )
        .expect("create synced scheduled");
        assert_eq!((created["id"].clone(), created["source"].clone(), created["externalId"].clone()), (json!("new-id"), json!("ticktick"), json!("tt:123")));
        let state_after_create = next.expect("next");

        let (upserted, next) = run(
            "todos.add",
            &json!({ "title": "sync task renamed", "date": "2026-11-05", "source": "ticktick", "externalId": "tt:123" }),
            &state_after_create,
            "unused-id",
            120,
        )
        .map(|o| (o.result, o.next))
        .expect("upsert moves scheduled to today");
        assert_eq!(upserted["id"], "new-id");
        assert_eq!(upserted["title"], "sync task renamed");
        assert_eq!(upserted["source"], "ticktick");
        assert_eq!(upserted["externalId"], "tt:123");
        let state_after_upsert = next.expect("next");
        assert!(state_after_upsert.todos.iter().any(|t| t.id == "new-id"));
        assert!(!state_after_upsert.scheduled.iter().any(|t| t.id == "new-id"));

        let (filtered, _) = run("todos.list", &json!({ "source": "ticktick", "externalId": "tt:123" }), &state_after_upsert, "", 0)
            .map(|o| (o.result, o.next))
            .expect("filter");
        assert_eq!(filtered["todos"].as_array().map(Vec::len), Some(1));
        assert_eq!(filtered["scheduled"].as_array().map(Vec::len), Some(0));

        let carried = super::super::rollover::carry_over_todo(&state_after_upsert.todos[0], "2026-11-05");
        assert_eq!((carried.source.as_deref(), carried.external_id.as_deref()), (Some("ticktick"), Some("tt:123")));

        let mut recurring = state_after_upsert.clone();
        recurring.todos[0].recurrence = Some(super::super::model::TodoRecurrence {
            kind: "daily".into(),
            interval: Some(1),
            remaining: None,
            weekdays: Vec::new(),
            month: None,
            month_day: None,
        });
        recurring.todos[0].completed = true;
        super::super::recurrence::spawn_next_for_completed(&mut recurring, &["new-id".to_string()], &super::super::recurrence::RecurrenceConfig::default(), 200);
        let spawned = recurring.scheduled.iter().find(|item| item.title == "sync task renamed").expect("spawned");
        assert_eq!((spawned.source.as_deref(), spawned.external_id.as_deref()), (None, None));
    }

    #[test]
    fn update_adds_focus_minutes_but_never_more_than_the_time_since_the_last_ones() {
        const MINUTE: u64 = 60_000;
        let start = 1_760_000_000_000u64;
        let add = |from: &TodosData, minutes: Value, now: u64| run("todos.update", &json!({ "id": "a", "addFocusMinutes": minutes }), from, "", now).map(|outcome| (outcome.result, outcome.next));

        let (todo, next) = add(&data(), json!(25), start).expect("first");
        assert_eq!((todo["focusMinutes"].clone(), todo["focusedAt"].clone()), (json!(25), json!(start)));
        let first = next.expect("next");
        assert_eq!((first.todos[0].focus_minutes, first.todos[1].focus_minutes), (Some(25), None));

        let (overlapping, _) = add(&first, json!(25), start + MINUTE).expect("overlapping");
        assert_eq!((overlapping["focusMinutes"].clone(), overlapping["focusedAt"].clone()), (json!(26), json!(start + MINUTE)));
        let (same_moment, _) = add(&first, json!(25), start).expect("same moment");
        assert_eq!((same_moment["focusMinutes"].clone(), same_moment["focusedAt"].clone()), (json!(25), json!(start)));
        let (back_to_back, _) = add(&first, json!(25), start + 25 * MINUTE - 2000).expect("back to back");
        assert_eq!(back_to_back["focusMinutes"], 50);
        let (much_later, _) = add(&first, json!(25), start + 90 * MINUTE).expect("later");
        assert_eq!(much_later["focusMinutes"], 50);
        let (clock_moved_back, _) = add(&first, json!(25), start - 60 * MINUTE).expect("clock");
        assert_eq!(clock_moved_back["focusMinutes"], 50);

        for bad in [json!(0), json!(-5), json!(1.5), json!(601), json!("25"), Value::Null] {
            assert_eq!(add(&data(), bad.clone(), start).expect_err("bad minutes").0, 400, "{bad}");
        }
        let plain = serde_json::to_string(&data()).expect("json");
        assert!(!plain.contains("focusedAt"));
    }

    #[test]
    fn several_todos_can_be_in_progress_and_the_newest_left_becomes_active() {
        let mut started = data();
        started.todos.push(serde_json::from_value(json!({ "id": "c", "title": "third", "completed": false, "createdAt": 3, "startedAt": 20 })).expect("c"));
        started.todos[0].started_at = Some(30.into());
        started.todos[1].started_at = Some(10.into());
        let text = serde_json::to_string(&started).expect("json");
        assert!(text.contains("\"startedAt\":30") && !text.contains("\"startedAt\":null"));
        let run_on = |method: &str, params: Value| run(method, &params, &started, "new-id", 99).expect("call").next.expect("next");

        let done = run_on("todos.update", json!({ "id": "a", "completed": true }));
        assert_eq!((done.todos[0].started_at.clone(), done.active_todo_id.as_deref()), (None, Some("c")));
        let removed = run_on("todos.remove", json!({ "id": "a" }));
        assert_eq!(removed.active_todo_id.as_deref(), Some("c"));
        let other = run_on("todos.update", json!({ "id": "b", "completed": true }));
        assert_eq!((other.todos[1].started_at.clone(), other.active_todo_id.as_deref()), (None, Some("a")));
    }

    #[test]
    fn other_days_come_from_the_archives_and_the_scheduled_list() {
        let mut history = data();
        history.archives = serde_json::from_value(json!([
            { "date": "2026-11-03", "todos": [{ "id": "x", "title": "old", "completed": true, "createdAt": 0 }], "dailyNote": "那天", "savedAt": 0, "savedToDisk": false },
            { "date": "2026-11-01", "todos": [], "dailyNote": " ", "savedAt": 0, "savedToDisk": false }
        ]))
        .expect("archives");
        let ask = |method: &str, params: Value| run(method, &params, &history, "", 0).map(|outcome| (outcome.result, outcome.next));

        let (today, next) = ask("todos.list", json!({ "date": "2026-11-05" })).expect("today");
        assert_eq!((today["todos"].as_array().map(Vec::len), next), (Some(2), None));
        let (past, _) = ask("todos.list", json!({ "date": "2026-11-03" })).expect("past");
        assert_eq!((past["todos"][0]["id"].clone(), past["archived"].clone()), (json!("x"), json!(true)));
        let (later, _) = ask("todos.list", json!({ "date": "2026-11-20" })).expect("later");
        assert_eq!((later["todos"].clone(), later["scheduled"][0]["id"].clone()), (json!([]), json!("s")));
        assert_eq!(ask("todos.list", json!({ "date": "2026-11-02" })).expect_err("none").0, 404);
        assert_eq!(ask("todos.list", json!({ "date": "11/03" })).expect_err("bad").0, 400);

        assert_eq!(ask("note.get", json!({ "date": "2026-11-03" })).expect("note").0["note"], json!("那天"));
        assert_eq!(ask("note.get", json!({})).expect("today").0, json!({ "date": "2026-11-05", "note": "" }));
        assert_eq!(ask("note.get", json!({ "date": "2026-11-20" })).expect_err("later").0, 400);

        let (days, _) = ask("todos.days", json!({ "from": "2026-11-01", "to": "2026-11-30" })).expect("days");
        assert_eq!(
            days["days"],
            json!([
                { "date": "2026-11-01", "total": 0, "completed": 0, "hasNote": false, "archived": true },
                { "date": "2026-11-03", "total": 1, "completed": 1, "hasNote": true, "archived": true },
                { "date": "2026-11-05", "total": 2, "completed": 0, "hasNote": false, "archived": false }
            ])
        );
        let (narrow, _) = ask("todos.days", json!({ "from": "2026-11-02", "to": "2026-11-04" })).expect("narrow");
        assert_eq!(narrow["days"].as_array().map(Vec::len), Some(1));
        assert_eq!(ask("todos.days", json!({ "from": "2026-11-09", "to": "2026-11-01" })).expect_err("order").0, 400);
        assert_eq!(ask("todos.days", json!({ "from": "2026-11-01" })).expect_err("missing").0, 400);
    }

    #[test]
    fn notes_are_replaced_or_appended_line_by_line() {
        let note = |params: Value| call("note.set", params).map(|(result, next)| (result["note"].clone(), next.expect("next").daily_note));
        assert_eq!(note(json!({ "note": "a\nb" })).expect("set").1, "a\nb");
        assert_eq!(note(json!({ "append": "line" })).expect("append").1, "line");
        for bad in [json!({}), json!({ "note": "a", "append": "b" }), json!({ "note": 1 })] {
            assert_eq!(call("note.set", bad).expect_err("bad").0, 400);
        }
        let mut with_note = data();
        with_note.daily_note = "first".into();
        let next = run("note.set", &json!({ "append": "second" }), &with_note, "", 0).expect("append").next.expect("next");
        assert_eq!(next.daily_note, "first\nsecond");
        let next = run("note.set", &json!({ "append": "" }), &with_note, "", 0).expect("empty").next.expect("next");
        assert_eq!(next.daily_note, "first");
    }

    #[test]
    fn only_todos_a_call_checks_off_are_reported_as_completed() {
        let old = data();
        let checked = call("todos.update", json!({ "id": "b", "completed": true })).expect("check").1.expect("next");
        assert_eq!(newly_completed(&old, &checked), vec!["b".to_string()]);
        let unchecked = run("todos.update", &json!({ "id": "b", "completed": false }), &checked, "", 0).expect("uncheck").next;
        assert_eq!(newly_completed(&checked, &unchecked.expect("next")), Vec::<String>::new());
        let renamed = run("todos.update", &json!({ "id": "b", "title": "renamed" }), &checked, "", 0).expect("rename").next.expect("next");
        assert_eq!(newly_completed(&checked, &renamed), Vec::<String>::new());
        let added = call("todos.add", json!({ "title": "new" })).expect("add").1.expect("next");
        assert_eq!(newly_completed(&old, &added), Vec::<String>::new());
    }

    #[test]
    fn the_reason_says_what_happened_to_the_todos() {
        let old = data();
        let changed = |change: fn(&mut TodosData)| {
            let mut new = data();
            change(&mut new);
            todos_reason(&old, &new)
        };
        assert_eq!(changed(|_| {}), None);
        assert_eq!(changed(|d| d.daily_note = "x".into()), None);
        assert_eq!(changed(|d| d.date = "2026-11-06".into()), Some("dayChanged"));
        assert_eq!(
            changed(|d| {
                let mut todo = d.todos[0].clone();
                todo.id = "c".into();
                d.todos.push(todo);
            }),
            Some("add")
        );
        assert_eq!(changed(|d| { d.todos.remove(0); }), Some("remove"));
        assert_eq!(changed(|d| d.todos.swap(0, 1)), Some("reorder"));
        assert_eq!(changed(|d| d.todos[0].completed = true), Some("update"));
        assert_eq!(changed(|d| d.active_todo_id = None), Some("update"));
        assert_eq!(changed(|d| d.scheduled.clear()), Some("remove"));
    }

    #[test]
    fn island_saves_keep_fields_a_plugin_changed_after_the_window_saw_them() {
        let outside = OutsideChanges { date: 0, todos: 7, scheduled: 0, archives: 0, daily_note: 3, notes: 4, active_todo_id: 0 };
        let change = |base: Option<u64>| TodosChange {
            base_revision: base,
            todos: Some(vec![]),
            daily_note: Some("n".into()),
            date: Some("2026-11-06".into()),
            ..Default::default()
        };
        let (kept, conflicts) = without_conflicts(&change(Some(5)), &outside, &[]);
        assert_eq!(conflicts, vec!["todos"]);
        assert!(kept.todos.is_none() && kept.daily_note.is_some() && kept.date.is_some());
        let (kept, conflicts) = without_conflicts(&change(Some(2)), &outside, &[]);
        assert_eq!(conflicts, vec!["todos", "dailyNote"]);
        assert!(kept.daily_note.is_none());
        let (kept, conflicts) = without_conflicts(&change(Some(7)), &outside, &[]);
        assert!(conflicts.is_empty() && kept.todos.is_some());
        assert!(without_conflicts(&change(None), &outside, &[]).1.is_empty());
        let mut later = super::super::model::TodosData { daily_note: "x".into(), ..data() };
        later.todos.clear();
        assert_eq!(changed_fields(&data(), &later), vec!["todos", "dailyNote"]);
    }

    #[test]
    fn stale_archive_saves_merge_by_date_instead_of_wiping_synced_archives() {
        const WALL: u64 = 1_800_000_000_000;
        let dir = temp_dir("stale-archive-merge");
        let path = dir.join("todos.json");
        let mut initial = data();
        initial.archives = serde_json::from_value(json!([
            { "date": "2026-11-02", "todos": [{ "id": "old", "title": "earlier", "completed": true, "createdAt": 1 }], "dailyNote": "", "savedAt": 10, "savedToDisk": false }
        ]))
        .expect("initial archives");
        fill_missing(&mut initial, "deva");

        let b_stamp = Hlc::from_millis(WALL - 5_000, "devb");
        let mut synced = initial.clone();
        synced.archives = serde_json::from_value(json!([
            {
                "date": "2026-11-04",
                "todos": [
                    { "id": "b_only", "title": "from B", "completed": true, "createdAt": 20, "updatedAt": b_stamp.to_string(), "deviceId": "devb" },
                    { "id": "dup", "title": "B version", "completed": true, "createdAt": 21, "updatedAt": b_stamp.to_string(), "deviceId": "devb" }
                ],
                "dailyNote": "B note",
                "savedAt": 200,
                "savedToDisk": false,
                "updatedAt": b_stamp.to_string()
            },
            {
                "date": "2026-11-03",
                "todos": [
                    { "id": "b_day3", "title": "synced day 3", "completed": true, "createdAt": 15, "updatedAt": b_stamp.to_string(), "deviceId": "devb" }
                ],
                "dailyNote": "",
                "savedAt": 150,
                "savedToDisk": false,
                "updatedAt": b_stamp.to_string()
            },
            serde_json::to_value(&initial.archives[0]).expect("old archive")
        ]))
        .expect("synced archives");

        let mut outside = OutsideChanges::default();
        let fields = changed_fields(&initial, &synced);
        assert_eq!(fields, vec!["archives"]);
        outside.record(&fields, 4);
        assert_eq!(outside.archives, 4);

        let stale_window_write: TodosChange = serde_json::from_value(json!({
            "baseRevision": 3,
            "date": "2026-11-06",
            "archives": [
                {
                    "date": "2026-11-05",
                    "todos": [{ "id": "a_new", "title": "today on A", "completed": true, "createdAt": 30 }],
                    "dailyNote": "A today",
                    "savedAt": 300,
                    "savedToDisk": true,
                    "filePath": "D:\\notes\\2026-11-05.md"
                },
                {
                    "date": "2026-11-04",
                    "todos": [
                        { "id": "dup", "title": "stale A version", "completed": false, "createdAt": 21 },
                        { "id": "a_only", "title": "also on A", "completed": true, "createdAt": 22 }
                    ],
                    "dailyNote": "",
                    "savedAt": 250,
                    "savedToDisk": true,
                    "filePath": "D:\\notes\\2026-11-04.md"
                },
                {
                    "date": "2026-11-02",
                    "todos": [{ "id": "old", "title": "earlier", "completed": true, "createdAt": 1 }],
                    "dailyNote": "",
                    "savedAt": 10,
                    "savedToDisk": false
                }
            ]
        }))
        .expect("stale change");

        let (kept, conflicts) = without_conflicts(&stale_window_write, &outside, &synced.archives);
        assert_eq!(conflicts, vec!["archives"]);
        let mut clock = Clock::new("deva");
        let merged_data = restamp(&synced, patched(&synced, &kept), &mut clock, WALL);
        assert!(merged_data.tombstones.is_empty());

        let saved_file = TodosFile { version: FILE_VERSION, revision: 5, migration: None, data: merged_data };
        save(&path, &saved_file).expect("save merged");
        let loaded = load(&path).expect("load merged").expect("file").data;

        let dates: Vec<&str> = loaded.archives.iter().map(|archive| archive.date.as_str()).collect();
        assert_eq!(dates, vec!["2026-11-05", "2026-11-04", "2026-11-03", "2026-11-02"]);
        assert_eq!(loaded.archives[0].todos[0].id, "a_new");
        assert_eq!(loaded.archives[2].todos[0].id, "b_day3");
        assert_eq!(loaded.archives[2].updated_at, Some(b_stamp.clone()));
        assert_eq!(loaded.archives[3], initial.archives[0]);

        let day4 = &loaded.archives[1];
        let day4_ids: Vec<&str> = day4.todos.iter().map(|todo| todo.id.as_str()).collect();
        assert_eq!(day4_ids, vec!["b_only", "dup", "a_only"]);
        assert_eq!(day4.todos[1].title, "B version");
        assert!(day4.todos[1].completed);
        assert_eq!(day4.todos[1].updated_at, Some(b_stamp));
        assert_eq!(day4.todos[2].device_id.as_deref(), Some("deva"));
        assert_eq!(day4.daily_note, "B note");
        assert!(day4.saved_to_disk);
        assert_eq!(day4.file_path.as_deref(), Some("D:\\notes\\2026-11-04.md"));

        let fresh_prune: TodosChange = serde_json::from_value(json!({
            "baseRevision": 4,
            "archives": [serde_json::to_value(&loaded.archives[0]).expect("keep newest")]
        }))
        .expect("fresh change");
        let (pruned, prune_conflicts) = without_conflicts(&fresh_prune, &outside, &loaded.archives);
        assert!(prune_conflicts.is_empty());
        assert_eq!(patched(&loaded, &pruned).archives.len(), 1);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn new_ids_look_like_crypto_random_uuid() {
        let id = new_todo_id().expect("id");
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!("89ab".contains(&id[19..20]));
        assert_ne!(id, new_todo_id().expect("id"));
    }
}

#[test]
fn a_todos_project_survives_a_save_and_none_adds_no_key() {
    let mut value = serde_json::to_value(sample()).expect("encode");
    value["todos"][0]["project"] = json!("论文");
    value["scheduled"][0]["project"] = json!("组会");
    let file: TodosFile = serde_json::from_value(value).expect("decode");
    assert_eq!(file.data.todos[0].project.as_deref(), Some("论文"));
    assert_eq!(file.data.scheduled[0].project.as_deref(), Some("组会"));
    let text = serde_json::to_string(&file).expect("encode");
    assert_eq!(text.matches("\"project\"").count(), 2, "{text}");
    assert!(!serde_json::to_string(&sample()).expect("encode").contains("project"));
}

#[test]
fn a_todos_priority_and_color_survive_a_save() {
    let mut value = serde_json::to_value(sample()).expect("encode");
    value["todos"][0]["priority"] = json!("high");
    value["todos"][0]["color"] = json!("blue");
    value["scheduled"][0]["priority"] = json!("low");
    let file: TodosFile = serde_json::from_value(value).expect("decode");
    assert_eq!(file.data.todos[0].priority.as_deref(), Some("high"));
    assert_eq!(file.data.todos[0].color.as_deref(), Some("blue"));
    assert_eq!(file.data.scheduled[0].priority.as_deref(), Some("low"));
    let text = serde_json::to_string(&file).expect("encode");
    assert_eq!(text.matches("\"priority\"").count(), 2, "{text}");
    assert_eq!(text.matches("\"color\"").count(), 1, "{text}");
    let plain = serde_json::to_string(&sample()).expect("encode");
    assert!(!plain.contains("priority") && !plain.contains("color"));
}

#[test]
fn legacy_todos_json_without_subtasks_note_or_focus_loads_and_omits_empty_fields() {
    let legacy = sample();
    assert!(legacy.data.todos[0].subtasks.is_empty());
    assert_eq!(legacy.data.todos[0].note, None);
    assert_eq!(legacy.data.todos[0].focus_minutes, None);
    let plain = serde_json::to_string(&legacy).expect("encode");
    assert!(!plain.contains("\"subtasks\":") && !plain.contains("\"note\":") && !plain.contains("\"focusMinutes\":"));
}

#[test]
fn subtasks_notes_and_focus_minutes_round_trip_and_validate_bounds() {
    let dir = temp_dir("subtasks");
    let path = dir.join("todos.json");
    let mut value = serde_json::to_value(sample()).expect("encode");
    value["todos"][0]["subtasks"] = json!([
        { "id": "s1", "title": "查资料", "completed": true },
        { "id": "s2", "title": "写初稿", "completed": false }
    ]);
    value["todos"][0]["note"] = json!("周五下班前发审阅");
    value["todos"][0]["focusMinutes"] = json!(50);
    let file: TodosFile = serde_json::from_value(value).expect("decode");
    save(&path, &file).expect("save");
    let loaded = load(&path).expect("load").expect("present");
    assert_eq!(loaded.data.todos[0].subtasks.len(), 2);
    assert!(loaded.data.todos[0].subtasks[0].completed);
    assert_eq!(loaded.data.todos[0].subtasks[1].title, "写初稿");
    assert_eq!(loaded.data.todos[0].note.as_deref(), Some("周五下班前发审阅"));
    assert_eq!(loaded.data.todos[0].focus_minutes, Some(50));

    let mut empty_sub_id = loaded.data.clone();
    empty_sub_id.todos[0].subtasks[0].id.clear();
    assert!(validate(&empty_sub_id).is_err());

    let mut blank_sub_title = loaded.data.clone();
    blank_sub_title.todos[0].subtasks[0].title = "   ".into();
    assert!(validate(&blank_sub_title).is_err());

    let mut too_many = loaded.data.clone();
    too_many.todos[0].subtasks = (0..51)
        .map(|index| super::model::TodoSubtask {
            id: format!("s-{index}"),
            title: format!("step {index}"),
            completed: false,
        })
        .collect();
    assert!(validate(&too_many).is_err());

    let mut long_note = loaded.data.clone();
    long_note.todos[0].note = Some("备".repeat(1001));
    assert!(validate(&long_note).is_err());

    let mut max_note = loaded.data.clone();
    max_note.todos[0].note = Some("备".repeat(1000));
    assert!(validate(&max_note).is_ok());
    max_note.scheduled[0].note = Some("明日截图 ![截图](</kept/s.png>)".into());
    assert!(validate(&max_note).is_ok());
    max_note.scheduled[0].note = Some("备".repeat(1001));
    assert!(validate(&max_note).is_err());

    let _ = fs::remove_dir_all(dir);
}

mod stamp_tests {
    use serde_json::json;
    use std::fs;

    use super::super::model::{TodosData, TodosFile, FILE_VERSION};
    use super::super::stamps::{fill_missing, restamp, upgrade};
    use super::super::store::{load, save};
    use super::temp_dir;
    use crate::sync::{Clock, Hlc};

    const WALL: u64 = 1_800_000_000_000;

    fn v1_text() -> String {
        json!({
            "version": 1, "revision": 4, "date": "2026-11-05",
            "todos": [
                { "id": "a", "title": "first", "completed": false, "createdAt": 1_762_300_000_000u64 },
                { "id": "b", "title": "second", "completed": false, "createdAt": 1_762_300_000_500u64 }
            ],
            "scheduled": [{ "id": "s", "title": "later", "date": "2026-11-20", "createdAt": 5 }],
            "archives": [{ "date": "2026-11-04", "todos": [{ "id": "old", "title": "done", "completed": true, "createdAt": 3 }], "dailyNote": "n", "savedAt": 1.5, "savedToDisk": false }],
            "dailyNote": "today", "activeTodoId": "a"
        })
        .to_string()
    }

    fn stamp(ms: u64, device: &str) -> Hlc {
        Hlc::from_millis(ms, device)
    }

    fn upgraded() -> TodosData {
        let mut file: TodosFile = serde_json::from_str(&v1_text()).expect("v1");
        upgrade(&mut file, "dev1");
        assert_eq!(file.version, FILE_VERSION);
        file.data
    }

    fn bare(mut data: TodosData) -> TodosData {
        for todo in &mut data.todos {
            todo.updated_at = None;
            todo.device_id = None;
        }
        for todo in &mut data.scheduled {
            todo.updated_at = None;
            todo.device_id = None;
        }
        for archive in &mut data.archives {
            archive.updated_at = None;
            archive.todos.iter_mut().for_each(|todo| (todo.updated_at, todo.device_id) = (None, None));
        }
        data.tombstones.clear();
        data
    }

    #[test]
    fn version_one_files_get_stamps_from_when_each_entry_was_made() {
        let data = upgraded();
        assert_eq!(data.todos[0].updated_at, Some(stamp(1_762_300_000_000, "dev1")));
        assert_eq!(data.todos[0].device_id.as_deref(), Some("dev1"));
        assert_eq!(data.scheduled[0].updated_at, Some(stamp(5, "dev1")));
        assert_eq!(data.archives[0].updated_at, Some(stamp(1, "dev1")));
        assert_eq!(data.archives[0].todos[0].updated_at, Some(stamp(3, "dev1")));
        assert_eq!(data.daily_note_updated_at, None);
        let text = serde_json::to_string(&data).expect("encode");
        assert!(text.contains("\"updatedAt\":\"001762300000000-000000-dev1\""), "{text}");
        assert!(!text.contains("tombstones"));
    }

    #[test]
    fn a_version_one_file_changed_once_keeps_every_other_stamp() {
        let dir = temp_dir("stamps-v1");
        let path = dir.join("todos.json");
        fs::write(&path, v1_text()).expect("write v1");
        let mut file = load(&path).expect("load").expect("present");
        upgrade(&mut file, "dev1");
        let before = file.data.clone();
        let mut clock = Clock::new("dev1");
        let mut change = bare(before.clone());
        change.todos[1].title = "second, edited".into();
        let after = restamp(&before, change, &mut clock, WALL);
        assert_eq!(after.todos[0], before.todos[0]);
        assert_eq!(after.scheduled, before.scheduled);
        assert_eq!(after.archives, before.archives);
        assert_eq!(after.daily_note_updated_at, None);
        assert_eq!(after.todos[1].updated_at, Some(stamp(WALL, "dev1")));
        file.data = after.clone();
        save(&path, &file).expect("save");
        let read_back = load(&path).expect("load").expect("present");
        assert_eq!(read_back.version, 2);
        assert_eq!(read_back.data, after);
    }

    #[test]
    fn nothing_changes_when_only_the_window_state_moves_or_the_same_data_comes_back() {
        let before = upgraded();
        let mut clock = Clock::new("dev1");
        assert_eq!(restamp(&before, bare(before.clone()), &mut clock, WALL), before);
        assert_eq!(restamp(&before, before.clone(), &mut clock, WALL), before);
        let mut moved = bare(before.clone());
        moved.active_todo_id = Some("b".into());
        let after = restamp(&before, moved, &mut clock, WALL);
        assert_eq!(after.todos, before.todos);
        assert_eq!(after.active_todo_id.as_deref(), Some("b"));
        assert_eq!(clock.tick(WALL), stamp(WALL, "dev1"));
    }

    #[test]
    fn stamps_sent_back_by_the_window_are_not_trusted() {
        let before = upgraded();
        let mut clock = Clock::new("dev1");
        let mut forged = before.clone();
        forged.todos[0].updated_at = Some(stamp(1, "other"));
        assert_eq!(restamp(&before, forged, &mut clock, WALL), before);
        let mut edited = before.clone();
        edited.todos[0].completed = true;
        edited.todos[0].updated_at = Some(stamp(9_999_999_999_999, "other"));
        assert_eq!(restamp(&before, edited, &mut clock, WALL).todos[0].updated_at, Some(stamp(WALL, "dev1")));
    }

    #[test]
    fn deleted_todos_leave_tombstones_that_lift_if_they_come_back() {
        let before = upgraded();
        let mut clock = Clock::new("dev1");
        let mut change = bare(before.clone());
        change.todos.remove(0);
        let after = restamp(&before, change, &mut clock, WALL);
        assert_eq!(after.tombstones.len(), 1);
        assert_eq!(after.tombstones[0].id, "a");
        assert_eq!(after.tombstones[0].device_id, "dev1");
        let back = restamp(&after, bare(before.clone()), &mut clock, WALL);
        assert!(back.tombstones.is_empty());
        assert!(back.todos[0].updated_at > before.todos[0].updated_at);
    }

    #[test]
    fn moving_a_todo_between_lists_or_into_an_archive_is_not_a_deletion() {
        let before = upgraded();
        let mut clock = Clock::new("dev1");
        let mut change = bare(before.clone());
        let todo = change.todos.remove(0);
        change.archives[0].todos.push(todo);
        let after = restamp(&before, change, &mut clock, WALL);
        assert!(after.tombstones.is_empty());
        assert_eq!(after.archives[0].todos[1].updated_at, Some(stamp(WALL, "dev1")));
        assert!(after.archives[0].updated_at > before.archives[0].updated_at);
        assert_eq!(after.archives[0].todos[0], before.archives[0].todos[0]);
    }

    #[test]
    fn the_daily_note_gets_a_stamp_only_when_its_text_changes() {
        let before = upgraded();
        let mut clock = Clock::new("dev1");
        let mut change = bare(before.clone());
        change.daily_note = "today, more".into();
        let after = restamp(&before, change, &mut clock, WALL);
        assert_eq!(after.daily_note_updated_at, Some(stamp(WALL, "dev1")));
        assert_eq!(after.todos, before.todos);
        let same = restamp(&after, bare(after.clone()), &mut clock, WALL + 5);
        assert_eq!(same.daily_note_updated_at, after.daily_note_updated_at);
    }

    #[test]
    fn old_tombstones_are_dropped_on_the_next_real_change() {
        let mut before = upgraded();
        crate::sync::record::bury(&mut before.tombstones, "gone", stamp(WALL - crate::sync::record::TOMBSTONE_KEEP_MS - 1, "dev1"));
        let mut clock = Clock::new("dev1");
        assert_eq!(restamp(&before, bare(before.clone()), &mut clock, WALL).tombstones.len(), 1);
        let mut change = bare(before.clone());
        change.daily_note = "edit".into();
        assert!(restamp(&before, change, &mut clock, WALL).tombstones.is_empty());
    }

    #[test]
    fn bad_stamps_from_the_window_are_ignored_instead_of_refusing_the_save() {
        let text = json!({ "id": "a", "title": "t", "completed": false, "createdAt": 1, "updatedAt": "nonsense", "deviceId": "x" });
        let todo: super::super::model::TodoItem = serde_json::from_value(text).expect("decode");
        assert_eq!(todo.updated_at, None);
        let mut data = upgraded();
        data.todos[0].updated_at = None;
        fill_missing(&mut data, "dev2");
        assert_eq!(data.todos[0].updated_at, Some(stamp(1_762_300_000_000, "dev2")));
    }
}

mod host_tests {
    use super::super::host::error_code;

    #[test]
    fn host_errors_use_the_service_codes() {
        assert_eq!(error_code(400), "bad-params");
        assert_eq!(error_code(404), "not-found");
        assert_eq!(error_code(503), "inactive");
        assert_eq!(error_code(500), "failed");
    }

    #[test]
    fn deadline_and_carried_from_validate_and_round_trip_through_calls() {
        let mut data: super::super::model::TodosData = serde_json::from_value(serde_json::json!({
            "date": "2026-11-25",
            "todos": [{
                "id": "t1",
                "title": "Finish report",
                "completed": false,
                "createdAt": 1000,
                "deadline": "2026-11-27",
                "carriedFrom": "2026-11-22"
            }],
            "scheduled": [{
                "id": "s1",
                "title": "Submit form",
                "date": "2026-11-26",
                "createdAt": 1000,
                "deadline": "2026-11-28"
            }],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null
        }))
        .expect("decode");
        assert!(super::super::model::validate(&data).is_ok());

        let added = super::super::calls::run(
            "todos.add",
            &serde_json::json!({ "title": "Ship release", "deadline": "2026-11-30" }),
            &data,
            "t2",
            2000,
        )
        .expect("add with deadline");
        assert_eq!(added.result["deadline"], "2026-11-30");
        let after_add = added.next.expect("next");
        assert_eq!(after_add.todos[0].deadline.as_deref(), Some("2026-11-30"));

        let cleared = super::super::calls::run(
            "todos.update",
            &serde_json::json!({ "id": "t2", "deadline": null }),
            &after_add,
            "",
            3000,
        )
        .expect("clear deadline");
        assert!(cleared.result.get("deadline").is_none());
        assert_eq!(cleared.next.expect("next").todos[0].deadline, None);

        let bad_add = super::super::calls::run(
            "todos.add",
            &serde_json::json!({ "title": "Oops", "deadline": "2026-13-40" }),
            &data,
            "t3",
            4000,
        );
        assert!(bad_add.is_err());

        data.todos[0].carried_from = Some("not-a-date".into());
        assert!(super::super::model::validate(&data).is_err());
    }
}

mod unknown_field_tests {
    use serde_json::{json, Value};
    use std::fs;

    use super::super::model::{TodosData, TodosFile, FILE_VERSION};
    use super::super::service::{patched, TodosChange};
    use super::super::stamps::{fill_missing, restamp};
    use super::super::store::{load, save};
    use super::temp_dir;
    use crate::sync::Clock;

    const NOTE: &str = "发票 ![截图](</kept/s.png>)";

    fn written_by_a_newer_build() -> Value {
        json!({
            "date": "2026-11-09",
            "todos": [{ "id": "t1", "title": "写周报", "completed": false, "createdAt": 1, "later": { "kind": "x" } }],
            "scheduled": [{ "id": "s1", "title": "交报销", "date": "2026-11-12", "createdAt": 2, "note": NOTE, "later": 1 }],
            "archives": [{
                "date": "2026-11-08",
                "todos": [{ "id": "a1", "title": "旧", "completed": true, "createdAt": 0, "later": true }],
                "dailyNote": "", "savedAt": 0, "savedToDisk": false, "later": "a"
            }],
            "dailyNote": "", "activeTodoId": null, "later": [1]
        })
    }

    fn assert_kept(value: &Value) {
        assert_eq!(value["todos"][0]["later"], json!({ "kind": "x" }), "{value}");
        assert_eq!(value["scheduled"][0]["note"], NOTE, "{value}");
        assert_eq!(value["scheduled"][0]["later"], 1, "{value}");
        assert_eq!(value["archives"][0]["later"], "a", "{value}");
        assert_eq!(value["archives"][0]["todos"][0]["later"], true, "{value}");
    }

    #[test]
    fn fields_this_build_does_not_know_survive_loading_and_saving_todos_json() {
        let dir = temp_dir("unknown-fields");
        let path = dir.join("todos.json");
        let mut file = written_by_a_newer_build();
        file["version"] = json!(FILE_VERSION);
        file["revision"] = json!(3);
        fs::write(&path, file.to_string()).expect("write");
        let loaded = load(&path).expect("load").expect("present");
        save(&path, &loaded).expect("save");
        let written: Value = serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        assert_kept(&written);
        assert_eq!(written["later"], json!([1]));
    }

    #[test]
    fn island_saves_that_leave_out_unknown_fields_keep_them_and_their_stamps() {
        let mut before: TodosData = serde_json::from_value(written_by_a_newer_build()).expect("data");
        fill_missing(&mut before, "dev1");
        let change: TodosChange = serde_json::from_value(json!({
            "todos": [{ "id": "t1", "title": "写周报", "completed": false, "createdAt": 1 }],
            "scheduled": [{ "id": "s1", "title": "交报销", "date": "2026-11-12", "createdAt": 2, "note": NOTE }],
            "archives": [{ "date": "2026-11-08", "todos": [{ "id": "a1", "title": "旧", "completed": true, "createdAt": 0 }], "dailyNote": "", "savedAt": 0, "savedToDisk": false }]
        }))
        .expect("change");
        let mut clock = Clock::new("dev1");
        let after = restamp(&before, patched(&before, &change), &mut clock, 1_800_000_000_000);
        assert_eq!(after, before);
        assert_kept(&serde_json::to_value(&after).expect("encode"));
    }

    #[test]
    fn old_files_without_scheduled_notes_or_unknown_fields_load_and_write_nothing_extra() {
        let data: TodosData = serde_json::from_value(json!({
            "date": "2026-11-09", "todos": [], "archives": [], "dailyNote": "", "activeTodoId": null,
            "scheduled": [{ "id": "s1", "title": "交报销", "date": "2026-11-12", "createdAt": 2 }]
        }))
        .expect("old data");
        assert_eq!(data.scheduled[0].note, None);
        let text = serde_json::to_string(&data).expect("encode");
        assert_eq!(text, r#"{"date":"2026-11-09","todos":[],"scheduled":[{"id":"s1","title":"交报销","date":"2026-11-12","createdAt":2}],"archives":[],"dailyNote":"","activeTodoId":null}"#);
    }

    #[test]
    fn recurrence_remaining_round_trips_and_omits_when_unset() {
        let dir = temp_dir("recurrence-remaining");
        let path = dir.join("todos.json");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 1,
            "date": "2026-12-06",
            "todos": [
                { "id": "t1", "title": "背单词", "completed": false, "createdAt": 1, "recurrence": { "kind": "daily", "remaining": 3 } },
                { "id": "t2", "title": "周报", "completed": false, "createdAt": 2, "recurrence": { "kind": "weekly" } }
            ],
            "scheduled": [{ "id": "s1", "title": "背单词", "date": "2026-12-07", "createdAt": 3, "recurrence": { "kind": "daily", "remaining": 2 } }],
            "archives": [], "dailyNote": "", "activeTodoId": null
        })).expect("decode");
        save(&path, &file).expect("save");
        let loaded = load(&path).expect("load").expect("present");
        let encoded = serde_json::to_value(&loaded).expect("encode");
        assert_eq!(encoded["todos"][0]["recurrence"], json!({ "kind": "daily", "remaining": 3 }));
        assert_eq!(encoded["todos"][1]["recurrence"], json!({ "kind": "weekly" }));
        assert_eq!(encoded["scheduled"][0]["recurrence"], json!({ "kind": "daily", "remaining": 2 }));

        let mut before = loaded.data;
        fill_missing(&mut before, "dev1");
        let original_stamp = before.todos[0].updated_at.clone();
        let change: TodosChange = serde_json::from_value(json!({
            "todos": [
                { "id": "t1", "title": "背单词", "completed": false, "createdAt": 1, "recurrence": { "kind": "daily", "remaining": 5 } },
                { "id": "t2", "title": "周报", "completed": false, "createdAt": 2, "recurrence": { "kind": "weekly" } }
            ]
        })).expect("change");
        let mut clock = Clock::new("dev1");
        let after = restamp(&before, patched(&before, &change), &mut clock, 1_800_000_000_000);
        assert_ne!(after.todos[0].updated_at, original_stamp);
        assert_eq!(after.todos[1].updated_at, before.todos[1].updated_at);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn recurrence_schedule_anchors_round_trip_restamp_and_omit_when_unset() {
        let dir = temp_dir("recurrence-anchors");
        let path = dir.join("todos.json");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 1,
            "date": "2026-12-06",
            "todos": [
                { "id": "w1", "title": "16:00 周报", "completed": false, "createdAt": 1, "recurrence": { "kind": "weekly", "weekdays": [1, 5] } },
                { "id": "m1", "title": "交房租", "completed": false, "createdAt": 2, "recurrence": { "kind": "monthly", "monthDay": 15 } },
                { "id": "y1", "title": "09:00 续费域名", "completed": false, "createdAt": 3, "recurrence": { "kind": "yearly", "month": 11, "monthDay": 19, "remaining": 5 } },
                { "id": "d1", "title": "晨读", "completed": false, "createdAt": 4, "recurrence": { "kind": "daily", "weekdays": [] } }
            ],
            "scheduled": [
                { "id": "s1", "title": "中秋团聚", "date": "2027-09-15", "createdAt": 5, "recurrence": { "kind": "lunarYearly", "month": 8, "monthDay": 15 } }
            ],
            "archives": [], "dailyNote": "", "activeTodoId": null
        })).expect("decode");
        save(&path, &file).expect("save");
        let loaded = load(&path).expect("load").expect("present");
        let encoded = serde_json::to_value(&loaded).expect("encode");
        assert_eq!(encoded["todos"][0]["recurrence"], json!({ "kind": "weekly", "weekdays": [1, 5] }));
        assert_eq!(encoded["todos"][1]["recurrence"], json!({ "kind": "monthly", "monthDay": 15 }));
        assert_eq!(encoded["todos"][2]["recurrence"], json!({ "kind": "yearly", "month": 11, "monthDay": 19, "remaining": 5 }));
        assert_eq!(encoded["todos"][3]["recurrence"], json!({ "kind": "daily" }));
        assert_eq!(encoded["scheduled"][0]["recurrence"], json!({ "kind": "lunarYearly", "month": 8, "monthDay": 15 }));

        let mut before = loaded.data;
        fill_missing(&mut before, "dev1");
        let w1_stamp = before.todos[0].updated_at.clone();
        let m1_stamp = before.todos[1].updated_at.clone();
        let change: TodosChange = serde_json::from_value(json!({
            "todos": [
                { "id": "w1", "title": "16:00 周报", "completed": false, "createdAt": 1, "recurrence": { "kind": "weekly", "weekdays": [3, 5] } },
                { "id": "m1", "title": "交房租", "completed": false, "createdAt": 2, "recurrence": { "kind": "monthly", "monthDay": 15 } },
                { "id": "y1", "title": "09:00 续费域名", "completed": false, "createdAt": 3, "recurrence": { "kind": "yearly", "month": 11, "monthDay": 19, "remaining": 5 } },
                { "id": "d1", "title": "晨读", "completed": false, "createdAt": 4, "recurrence": { "kind": "daily" } }
            ]
        })).expect("change");
        let mut clock = Clock::new("dev1");
        let after = restamp(&before, patched(&before, &change), &mut clock, 1_800_000_000_000);
        assert_ne!(after.todos[0].updated_at, w1_stamp);
        assert_eq!(after.todos[1].updated_at, m1_stamp);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn notes_round_trip_stamp_and_bury_on_delete() {
        let dir = temp_dir("notes-round-trip");
        let path = dir.join("todos.json");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 1,
            "date": "2026-12-07",
            "todos": [],
            "scheduled": [],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null,
            "notes": [
                { "id": "n1", "content": "置顶备忘", "pinned": true, "createdAt": 100, "modifiedAt": 200 },
                { "id": "n2", "content": "普通笔记", "createdAt": 150, "modifiedAt": 150 }
            ]
        })).expect("decode");
        save(&path, &file).expect("save");
        let loaded = load(&path).expect("load").expect("present");
        let encoded = serde_json::to_value(&loaded).expect("encode");
        assert_eq!(encoded["notes"][0]["pinned"], json!(true));
        assert!(encoded["notes"][1].get("pinned").is_none());

        let mut before = loaded.data;
        fill_missing(&mut before, "dev1");
        let n1_stamp = before.notes[0].updated_at.clone();
        let change: TodosChange = serde_json::from_value(json!({
            "notes": [
                { "id": "n1", "content": "置顶备忘（更新）", "pinned": true, "createdAt": 100, "modifiedAt": 300 }
            ]
        })).expect("change");
        let mut clock = Clock::new("dev1");
        let after = restamp(&before, patched(&before, &change), &mut clock, 1_800_000_000_000);
        assert_ne!(after.notes[0].updated_at, n1_stamp);
        assert!(after.tombstones.iter().any(|tombstone| tombstone.id == "n2"));
        let _ = fs::remove_dir_all(dir);
    }
}

mod phase1_rollover_tests {
    use serde_json::json;
    use std::{
        fs,
        sync::{Arc, Barrier, Mutex},
        thread,
    };

    use super::super::{
        migration::{migrate, LocalTodoKeys, FILE_NAME},
        model::{validate, ScheduledTodo, TodosData, TodosFile, FILE_VERSION},
        recurrence::RecurrenceConfig,
        rollover::RolloverTodosRequest,
        service::{rollover_loaded, without_conflicts, Loaded, OutsideChanges, TodosChange},
        store::{load, save},
    };
    use super::temp_dir;

    fn sample_v2_file() -> TodosFile {
        serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 4,
            "date": "2026-12-06",
            "todos": [
                {
                    "id": "t-carry",
                    "title": "09:30 完成架构方案",
                    "completed": false,
                    "createdAt": 1765000000000u64,
                    "project": "核心",
                    "startedAt": 1765003600000u64,
                    "priority": "high",
                    "deadline": "2026-12-08",
                    "subtasks": [{ "id": "st1", "title": "补单测", "completed": false }],
                    "note": "含并发验证",
                    "focusMinutes": 35,
                    "focusedAt": 1765005700000u64,
                    "seriesId": "ser-arch",
                    "timeOfDay": "09:30"
                },
                {
                    "id": "t-done",
                    "title": "回复用户群",
                    "completed": true,
                    "createdAt": 1765000000100u64,
                    "focusMinutes": 10,
                    "focusedAt": 1765000600000u64
                }
            ],
            "scheduled": [
                {
                    "id": "s-due",
                    "title": "14:00 版本评审",
                    "date": "2026-12-07",
                    "createdAt": 1765000000200u64,
                    "project": "核心",
                    "priority": "high",
                    "carriedFrom": "2026-12-05",
                    "subtasks": [{ "id": "st-due", "title": "检查回归", "completed": false }],
                    "note": "重点看同步",
                    "seriesId": "ser-review",
                    "timeOfDay": "14:00"
                },
                {
                    "id": "s-later",
                    "title": "下周复盘",
                    "date": "2026-12-14",
                    "createdAt": 1765000000300u64
                }
            ],
            "archives": [
                {
                    "date": "2026-12-06",
                    "todos": [
                        { "id": "t-carry", "title": "09:30 完成架构方案（旧快照）", "completed": false, "createdAt": 1765000000000u64 },
                        { "id": "sync-only", "title": "另一台设备归档", "completed": true, "createdAt": 1765000000400u64 }
                    ],
                    "dailyNote": "远端补充笔记",
                    "savedAt": 1765001000000u64,
                    "savedToDisk": false
                },
                {
                    "date": "2026-11-20",
                    "todos": [{ "id": "old-1", "title": "历史项", "completed": true, "createdAt": 1763600000000u64 }],
                    "dailyNote": "",
                    "savedAt": 1763600000000u64,
                    "savedToDisk": false
                }
            ],
            "dailyNote": "今日完整笔记",
            "activeTodoId": "t-carry",
            "notes": [
                { "id": "n-keep", "content": "长期备忘", "pinned": true, "createdAt": 100, "modifiedAt": 200 }
            ]
        }))
        .expect("v2 sample")
    }

    #[test]
    fn legacy_v2_file_and_local_storage_samples_load_and_migrate_without_loss() {
        let dir = temp_dir("phase1-legacy-compat");
        let legacy_v2_json = json!({
            "version": FILE_VERSION,
            "revision": 7,
            "migration": null,
            "date": "2026-12-06",
            "todos": [
                {
                    "id": "legacy-t1",
                    "title": "旧版待办",
                    "completed": false,
                    "createdAt": 1765000000000u64,
                    "project": "工作",
                    "priority": "medium",
                    "recurrence": { "kind": "weekly", "weekdays": [1, 5], "remaining": 3 },
                    "deadline": "2026-12-10",
                    "carriedFrom": "2026-12-05",
                    "subtasks": [{ "id": "s1", "title": "步骤一", "completed": true }],
                    "note": "备注",
                    "focusMinutes": 20,
                    "focusedAt": 1765001200000u64,
                    "updatedAt": "001765001200000-000001-legacydev",
                    "deviceId": "legacydev"
                }
            ],
            "scheduled": [
                {
                    "id": "legacy-s1",
                    "title": "旧版已安排",
                    "date": "2026-12-09",
                    "createdAt": 1765000000010u64,
                    "project": "工作",
                    "deadline": "2026-12-11",
                    "updatedAt": "001765000000010-000001-legacydev",
                    "deviceId": "legacydev"
                }
            ],
            "archives": [
                {
                    "date": "2026-12-05",
                    "todos": [
                        {
                            "id": "legacy-a1",
                            "title": "旧版归档项",
                            "completed": true,
                            "createdAt": 1764900000000u64,
                            "updatedAt": "001764900000000-000001-legacydev",
                            "deviceId": "legacydev"
                        }
                    ],
                    "dailyNote": "旧版笔记",
                    "savedAt": 1764950000000u64,
                    "savedToDisk": true,
                    "filePath": "D:\\notes\\2026-12-05.md",
                    "updatedAt": "001764950000000-000001-legacydev"
                }
            ],
            "dailyNote": "今日旧笔记",
            "activeTodoId": null,
            "notes": [
                {
                    "id": "legacy-n1",
                    "content": "永久笔记",
                    "createdAt": 1764900000000u64,
                    "modifiedAt": 1765000000000u64,
                    "updatedAt": "001765000000000-000001-legacydev",
                    "deviceId": "legacydev"
                }
            ],
            "dailyNoteUpdatedAt": "001765000000000-000002-legacydev",
            "tombstones": [{ "id": "gone-1", "deletedAt": "001764999999999-000001-legacydev", "deviceId": "legacydev" }]
        });
        let path = dir.join(FILE_NAME);
        fs::write(&path, serde_json::to_string(&legacy_v2_json).expect("encode")).expect("write");

        let loaded = load(&path).expect("load").expect("present");
        assert!(validate(&loaded.data).is_ok());
        assert_eq!(loaded.data.todos[0].entity_id, None);
        assert_eq!(loaded.data.todos[0].series_id, None);
        assert_eq!(loaded.data.todos[0].time_of_day, None);
        assert!(loaded.data.scheduled[0].subtasks.is_empty());
        let round_tripped = serde_json::to_value(&loaded).expect("re-encode");
        assert_eq!(round_tripped, legacy_v2_json);

        let mig_dir = temp_dir("phase1-localstorage-mig");
        let keys = LocalTodoKeys {
            todos: Some(r#"[{"id":"ls-1","title":"本地迁移","completed":false,"createdAt":100}]"#.into()),
            scheduled_todos: Some(r#"[{"id":"ls-s1","title":"明天做","date":"2026-12-07","createdAt":101}]"#.into()),
            archives: Some(r#"[{"date":"2026-12-05","todos":[{"id":"ls-a1","title":"完成","completed":true,"createdAt":90}],"dailyNote":"昨日","savedAt":95,"savedToDisk":false}]"#.into()),
            daily_note: Some("今天".into()),
            active_todo: Some("ls-1".into()),
            current_date: Some("2026-12-06".into()),
            migrated: None,
        };
        let normalized: TodosData = serde_json::from_value(json!({
            "date": "2026-12-06",
            "todos": [{ "id": "ls-1", "title": "本地迁移", "completed": false, "createdAt": 100 }],
            "scheduled": [{ "id": "ls-s1", "title": "明天做", "date": "2026-12-07", "createdAt": 101 }],
            "archives": [{ "date": "2026-12-05", "todos": [{ "id": "ls-a1", "title": "完成", "completed": true, "createdAt": 90 }], "dailyNote": "昨日", "savedAt": 95, "savedToDisk": false }],
            "dailyNote": "今天",
            "activeTodoId": "ls-1"
        })).expect("normalized");
        let (migrated, notice) = migrate(&mig_dir, &keys, normalized.clone(), "0.3.16").expect("migrate");
        assert_eq!(notice, None);
        assert_eq!(migrated.data.todos, normalized.todos);
        assert_eq!(migrated.data.scheduled, normalized.scheduled);
        assert_eq!(migrated.data.archives, normalized.archives);
        assert_eq!(migrated.data.daily_note, "今天");
        assert_eq!(migrated.data.active_todo_id.as_deref(), Some("ls-1"));

        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(mig_dir);
    }

    #[test]
    fn atomic_rollover_keeps_active_id_isolates_archive_snapshot_promotes_due_and_merges_sync_archive() {
        let dir = temp_dir("phase1-atomic-rollover");
        let file = sample_v2_file();
        save(&dir.join(FILE_NAME), &file).expect("seed");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };

        let req = RolloverTodosRequest {
            expected_date: "2026-12-06".into(),
            target_date: "2026-12-07".into(),
            carry_over_incomplete: true,
            note_template: "## 模板".into(),
            archive_retention_days: 7,
            holiday_aware: None,
            left_behind_scheduled: Vec::new(),
        };
        let res = rollover_loaded(&mut loaded, &dir, &req, &RecurrenceConfig::default(), 1_765_065_600_000, false, None).expect("rollover");
        assert!(res.rolled_over);
        assert_eq!(res.revision, 5);
        assert_eq!(res.data.date, "2026-12-07");
        assert_eq!(res.data.daily_note, "## 模板");
        assert_eq!(res.data.active_todo_id, None);
        assert_eq!(res.archived_date.as_deref(), Some("2026-12-06"));
        assert_eq!(res.promoted_due.len(), 1);
        assert_eq!(res.promoted_due[0].id, "s-due");

        assert_eq!(res.data.todos.len(), 2);
        assert_eq!(res.data.todos[0].id, "s-due");
        assert_eq!(res.data.todos[0].subtasks.len(), 1);
        assert_eq!(res.data.todos[0].carried_from.as_deref(), Some("2026-12-05"));
        assert_eq!(res.data.todos[0].series_id.as_deref(), Some("ser-review"));
        assert_eq!(res.data.todos[0].time_of_day.as_deref(), Some("14:00"));

        let carried = &res.data.todos[1];
        assert_eq!(carried.id, "t-carry");
        assert_eq!(carried.entity_id, None);
        assert_eq!(carried.carried_from.as_deref(), Some("2026-12-06"));
        assert_eq!(carried.started_at, None);
        assert_eq!(carried.focus_minutes, None);
        assert_eq!(carried.focused_at, None);
        assert_eq!(carried.subtasks.len(), 1);
        assert_eq!(carried.series_id.as_deref(), Some("ser-arch"));
        assert_eq!(carried.time_of_day.as_deref(), Some("09:30"));

        assert_eq!(res.data.scheduled.len(), 1);
        assert_eq!(res.data.scheduled[0].id, "s-later");
        assert_eq!(res.data.notes.len(), 1);

        assert_eq!(res.data.archives.len(), 1);
        let arch = &res.data.archives[0];
        assert_eq!(arch.date, "2026-12-06");
        assert_eq!(arch.daily_note, "今日完整笔记");
        let arch_ids: Vec<&str> = arch.todos.iter().map(|todo| todo.id.as_str()).collect();
        assert_eq!(arch_ids, vec!["t-carry@2026-12-06", "t-done@2026-12-06", "sync-only"]);
        assert_eq!(arch.todos[0].entity_id.as_deref(), Some("t-carry"));
        assert_eq!(arch.todos[0].title, "09:30 完成架构方案");
        assert_eq!(arch.todos[1].entity_id.as_deref(), Some("t-done"));

        let stale_change: TodosChange = serde_json::from_value(json!({
            "baseRevision": 4,
            "date": "2026-12-06"
        })).expect("stale");
        let (kept, conflicts) = without_conflicts(&stale_change, &loaded.outside, &loaded.file.data.archives);
        assert_eq!(kept.date, None);
        assert_eq!(conflicts, vec!["date"]);

        let on_disk = load(&dir.join(FILE_NAME)).expect("reload").expect("present");
        assert_eq!(on_disk.revision, 5);
        assert_eq!(on_disk.data, res.data);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rollover_without_carry_over_atomically_inserts_left_behind_scheduled_todos() {
        let dir = temp_dir("phase1-rollover-no-carry");
        let file = sample_v2_file();
        save(&dir.join(FILE_NAME), &file).expect("seed");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };

        let next_repeat: ScheduledTodo = serde_json::from_value(json!({
            "id": "repeat-next",
            "title": "09:30 完成架构方案",
            "date": "2026-12-08",
            "createdAt": 1765065600001u64,
            "seriesId": "ser-arch",
            "timeOfDay": "09:30",
            "recurrence": { "kind": "daily" }
        })).expect("scheduled");
        let req = RolloverTodosRequest {
            expected_date: "2026-12-06".into(),
            target_date: "2026-12-07".into(),
            carry_over_incomplete: false,
            note_template: String::new(),
            archive_retention_days: 0,
            holiday_aware: None,
            left_behind_scheduled: vec![next_repeat],
        };
        let res = rollover_loaded(&mut loaded, &dir, &req, &RecurrenceConfig::default(), 1_765_065_600_000, false, None).expect("rollover");
        assert!(res.rolled_over);
        assert_eq!(res.data.todos.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["s-due"]);
        assert_eq!(
            res.data.scheduled.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["repeat-next", "s-later"]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rollover_is_idempotent_on_same_day_repeat_and_safe_under_two_window_concurrency() {
        let dir = temp_dir("phase1-rollover-idempotent");
        let file = sample_v2_file();
        save(&dir.join(FILE_NAME), &file).expect("seed");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };

        let req = RolloverTodosRequest {
            expected_date: "2026-12-06".into(),
            target_date: "2026-12-07".into(),
            carry_over_incomplete: true,
            note_template: String::new(),
            archive_retention_days: 0,
            holiday_aware: None,
            left_behind_scheduled: Vec::new(),
        };
        let cfg = RecurrenceConfig::default();
        let first = rollover_loaded(&mut loaded, &dir, &req, &cfg, 1_765_065_600_000, false, None).expect("first");
        let second = rollover_loaded(&mut loaded, &dir, &req, &cfg, 1_765_065_605_000, false, None).expect("second");
        assert!(first.rolled_over);
        assert!(!second.rolled_over);
        assert_eq!(second.revision, first.revision);
        assert_eq!(second.data, first.data);
        let _ = fs::remove_dir_all(dir);

        let concurrent_dir = temp_dir("phase1-rollover-concurrent");
        let file = sample_v2_file();
        save(&concurrent_dir.join(FILE_NAME), &file).expect("seed");
        let shared = Arc::new(Mutex::new(Loaded { file, outside: OutsideChanges::default() }));
        let barrier = Arc::new(Barrier::new(2));

        let mut handles = Vec::new();
        for _ in 0..2 {
            let shared = Arc::clone(&shared);
            let barrier = Arc::clone(&barrier);
            let dir_copy = concurrent_dir.clone();
            let req_copy = req.clone();
            handles.push(thread::spawn(move || {
                barrier.wait();
                let mut guard = shared.lock().expect("lock");
                rollover_loaded(&mut guard, &dir_copy, &req_copy, &RecurrenceConfig::default(), 1_765_065_600_000, false, None).expect("rollover")
            }));
        }
        let results: Vec<_> = handles.into_iter().map(|handle| handle.join().expect("join")).collect();
        let rolled_count = results.iter().filter(|res| res.rolled_over).count();
        assert_eq!(rolled_count, 1);
        assert_eq!(results[0].revision, results[1].revision);
        assert_eq!(results[0].data, results[1].data);
        let on_disk = load(&concurrent_dir.join(FILE_NAME)).expect("disk").expect("present");
        assert_eq!(on_disk.revision, 5);
        assert_eq!(on_disk.data.todos.iter().filter(|t| t.id == "t-carry").count(), 1);
        assert_eq!(on_disk.data.archives.iter().filter(|a| a.date == "2026-12-06").count(), 1);
        let _ = fs::remove_dir_all(concurrent_dir);
    }
}

mod phase2_recurrence_tests {
    use serde_json::json;
    use std::{collections::HashMap, fs};

    use super::super::{
        migration::FILE_NAME,
        model::{TodoRecurrence, TodosFile, FILE_VERSION},
        recurrence::{next_occurrence_date, next_recurrence, HolidayMark, RecurrenceConfig},
        rollover::RolloverTodosRequest,
        service::{apply_loaded, call_on_loaded, rollover_loaded, Loaded, OutsideChanges, TodosChange},
        store::{load, save},
    };
    use super::temp_dir;

    fn rec(value: serde_json::Value) -> TodoRecurrence {
        serde_json::from_value(value).expect("recurrence")
    }

    #[test]
    fn rust_recurrence_matches_frontend_golden_table_across_all_six_kinds_lunar_and_holidays() {
        let mut marks = HashMap::new();
        marks.insert("2026-10-01".into(), HolidayMark::Off);
        marks.insert("2026-10-02".into(), HolidayMark::Off);
        marks.insert("2026-10-05".into(), HolidayMark::Off);
        marks.insert("2026-10-10".into(), HolidayMark::Work);

        type RecurrenceCase<'a> = (&'a str, serde_json::Value, Option<&'a HashMap<String, HolidayMark>>, &'a str);
        let cases: &[RecurrenceCase<'_>] = &[
            ("2026-12-01", json!({ "kind": "daily" }), None, "2026-12-02"),
            ("2026-12-01", json!({ "kind": "daily", "interval": 3 }), None, "2026-12-04"),
            ("2026-12-02", json!({ "kind": "weekly", "weekdays": [1, 5] }), None, "2026-12-04"),
            ("2026-12-04", json!({ "kind": "weekly", "weekdays": [1, 5] }), None, "2026-12-07"),
            ("2026-12-04", json!({ "kind": "weekly", "interval": 2, "weekdays": [1, 5] }), None, "2026-12-14"),
            ("2026-01-31", json!({ "kind": "monthly", "monthDay": 31 }), None, "2026-02-28"),
            ("2026-02-28", json!({ "kind": "monthly", "monthDay": 31 }), None, "2026-03-31"),
            ("2026-12-06", json!({ "kind": "monthly", "monthDay": 15 }), None, "2026-12-15"),
            ("2026-12-20", json!({ "kind": "monthly", "monthDay": 15 }), None, "2027-01-15"),
            ("2024-02-29", json!({ "kind": "yearly" }), None, "2025-02-28"),
            ("2027-02-28", json!({ "kind": "yearly", "month": 2, "monthDay": 29 }), None, "2028-02-29"),
            ("2026-12-07", json!({ "kind": "lunarYearly", "month": 1, "monthDay": 1 }), None, "2027-02-06"),
            ("2026-09-25", json!({ "kind": "lunarYearly", "month": 8, "monthDay": 15 }), None, "2027-09-15"),
            ("2025-07-24", json!({ "kind": "lunarYearly", "month": 6, "monthDay": 30 }), None, "2026-08-12"),
            ("2026-08-12", json!({ "kind": "lunarYearly", "month": 6, "monthDay": 30 }), None, "2027-08-01"),
            ("2026-09-30", json!({ "kind": "workdays" }), Some(&marks), "2026-10-06"),
            ("2026-10-09", json!({ "kind": "workdays" }), Some(&marks), "2026-10-10"),
            ("2026-10-09", json!({ "kind": "workdays" }), None, "2026-10-12"),
        ];

        for &(from, ref rule, holiday_marks, expected) in cases {
            assert_eq!(
                next_occurrence_date(from, &rec(rule.clone()), holiday_marks),
                expected,
                "from={from} rule={rule}"
            );
        }

        assert_eq!(next_recurrence(&rec(json!({ "kind": "daily", "remaining": 1 }))), None);
        assert_eq!(
            next_recurrence(&rec(json!({ "kind": "daily", "remaining": 3 }))).and_then(|r| r.remaining),
            Some(2)
        );
    }

    #[test]
    fn api_completion_atomically_spawns_next_occurrence_backfills_series_id_and_stops_at_remaining_one() {
        let dir = temp_dir("phase2-api-complete");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 1,
            "date": "2026-12-06",
            "todos": [
                {
                    "id": "legacy-rec",
                    "title": "09:00 晨会",
                    "completed": false,
                    "createdAt": 100,
                    "project": "团队",
                    "priority": "high",
                    "timeOfDay": "09:00",
                    "recurrence": { "kind": "daily", "remaining": 2 }
                },
                {
                    "id": "last-one",
                    "title": "最后一次",
                    "completed": false,
                    "createdAt": 101,
                    "recurrence": { "kind": "daily", "remaining": 1 }
                }
            ],
            "scheduled": [],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null
        }))
        .expect("file");
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };
        let cfg = RecurrenceConfig::default();

        let (_, saved) = call_on_loaded(
            &mut loaded,
            &dir,
            "todos.update",
            &json!({ "id": "legacy-rec", "completed": true }),
            &cfg,
            1_765_065_600_000,
            false,
        )
        .expect("update");
        assert!(saved);
        assert_eq!(loaded.file.revision, 2);
        assert!(loaded.file.data.todos[0].completed);
        assert_eq!(loaded.file.data.todos[0].series_id.as_deref(), Some("legacy-rec"));
        assert_eq!(loaded.file.data.scheduled.len(), 1);
        let next = &loaded.file.data.scheduled[0];
        assert_eq!(next.date, "2026-12-07");
        assert_eq!(next.series_id.as_deref(), Some("legacy-rec"));
        assert_eq!(next.time_of_day.as_deref(), Some("09:00"));
        assert_eq!(next.recurrence.as_ref().and_then(|r| r.remaining), Some(1));

        call_on_loaded(&mut loaded, &dir, "todos.update", &json!({ "id": "legacy-rec", "completed": false }), &cfg, 1_765_065_601_000, false).expect("uncheck");
        call_on_loaded(&mut loaded, &dir, "todos.update", &json!({ "id": "legacy-rec", "title": "09:00 部门晨会", "completed": true }), &cfg, 1_765_065_602_000, false).expect("recheck renamed");
        assert_eq!(loaded.file.data.scheduled.len(), 1);

        call_on_loaded(&mut loaded, &dir, "todos.update", &json!({ "id": "last-one", "completed": true }), &cfg, 1_765_065_603_000, false).expect("last");
        assert_eq!(loaded.file.data.scheduled.len(), 1);

        let on_disk = load(&dir.join(FILE_NAME)).expect("load").expect("present");
        assert_eq!(on_disk.data.scheduled.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn taking_back_a_completion_also_takes_back_the_next_occurrence_it_made() {
        let dir = temp_dir("reopened-recurring");
        let todo = |completed: bool| {
            json!({
                "id": "daily",
                "title": "晨会",
                "completed": completed,
                "createdAt": 100,
                "seriesId": "daily",
                "recurrence": { "kind": "daily", "remaining": 3 }
            })
        };
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 1,
            "date": "2026-12-06",
            "todos": [todo(false)],
            "scheduled": [{ "id": "other", "title": "别的", "date": "2026-12-07", "createdAt": 1 }],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null
        }))
        .expect("file");
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };
        let cfg = RecurrenceConfig::default();
        let scheduled = |loaded: &Loaded| loaded.file.data.scheduled.iter().map(|item| item.title.clone()).collect::<Vec<_>>();
        let tick = |loaded: &mut Loaded, completed: bool, now: u64| {
            let change: TodosChange =
                serde_json::from_value(json!({ "baseRevision": loaded.file.revision, "todos": [todo(completed)] })).expect("change");
            apply_loaded(loaded, &dir, &change, &cfg, now).expect("apply").0
        };

        tick(&mut loaded, true, 1_765_065_600_000);
        assert_eq!(scheduled(&loaded), ["别的", "晨会"]);
        let applied = tick(&mut loaded, false, 1_765_065_601_000);
        assert_eq!(scheduled(&loaded), ["别的"]);
        assert!(applied.updated_fields.contains(&"scheduled"));
        tick(&mut loaded, true, 1_765_065_602_000);
        assert_eq!(scheduled(&loaded), ["别的", "晨会"]);

        let edited = loaded.file.data.scheduled.iter().find(|item| item.title == "晨会").expect("next").id.clone();
        let mut update = |id: &str, body: serde_json::Value| {
            let mut params = body;
            params["id"] = json!(id);
            call_on_loaded(&mut loaded, &dir, "todos.update", &params, &cfg, 1_765_065_603_000, false).expect("update");
        };
        update(&edited, json!({ "note": "带上周报" }));
        update("daily", json!({ "completed": false }));
        assert_eq!(scheduled(&loaded), ["别的", "晨会"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ui_apply_change_atomically_spawns_holiday_aware_workday_and_returns_updated_fields() {
        let dir = temp_dir("phase2-ui-apply");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 2,
            "date": "2026-09-30",
            "todos": [
                {
                    "id": "wd-1",
                    "title": "核对日报",
                    "completed": false,
                    "createdAt": 100,
                    "recurrence": { "kind": "workdays" }
                }
            ],
            "scheduled": [],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null
        }))
        .expect("file");
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };

        let mut marks = HashMap::new();
        marks.insert("2026-10-01".into(), HolidayMark::Off);
        marks.insert("2026-10-02".into(), HolidayMark::Off);
        let cfg = RecurrenceConfig { holiday_aware: true, marks };

        let change: TodosChange = serde_json::from_value(json!({
            "baseRevision": 2,
            "todos": [
                {
                    "id": "wd-1",
                    "title": "核对日报",
                    "completed": true,
                    "createdAt": 100,
                    "recurrence": { "kind": "workdays" }
                }
            ]
        }))
        .expect("change");
        let (applied, saved) = apply_loaded(&mut loaded, &dir, &change, &cfg, 1_765_065_600_000).expect("apply");
        assert!(saved.is_some());
        assert_eq!(applied.revision, 3);
        assert!(applied.conflicts.is_empty());
        assert!(applied.updated_fields.contains(&"todos"));
        assert!(applied.updated_fields.contains(&"scheduled"));
        let data = applied.data.expect("data returned");
        assert_eq!(data.scheduled.len(), 1);
        assert_eq!(data.scheduled[0].date, "2026-10-05");
        assert_eq!(data.scheduled[0].series_id.as_deref(), Some("wd-1"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rollover_without_carry_over_spawns_left_behind_recurrences_in_rust_and_respects_holiday_flag() {
        let dir = temp_dir("phase2-rollover-left-behind");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 1,
            "date": "2026-10-09",
            "todos": [
                {
                    "id": "wd-left",
                    "title": "值班巡检",
                    "completed": false,
                    "createdAt": 100,
                    "recurrence": { "kind": "workdays" }
                },
                {
                    "id": "already-queued",
                    "title": "已排队任务",
                    "completed": false,
                    "createdAt": 101,
                    "seriesId": "ser-existing",
                    "recurrence": { "kind": "daily" }
                }
            ],
            "scheduled": [
                {
                    "id": "s-existing",
                    "title": "旧标题但同系列",
                    "date": "2026-10-11",
                    "createdAt": 50,
                    "seriesId": "ser-existing",
                    "recurrence": { "kind": "daily" }
                }
            ],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null
        }))
        .expect("file");
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };

        let mut marks = HashMap::new();
        marks.insert("2026-10-10".into(), HolidayMark::Work);
        let cfg = RecurrenceConfig { holiday_aware: true, marks };

        let req = RolloverTodosRequest {
            expected_date: "2026-10-09".into(),
            target_date: "2026-10-10".into(),
            carry_over_incomplete: false,
            note_template: String::new(),
            archive_retention_days: 0,
            holiday_aware: Some(true),
            left_behind_scheduled: Vec::new(),
        };
        let res = rollover_loaded(&mut loaded, &dir, &req, &cfg, 1_765_065_600_000, false, None).expect("rollover");
        assert!(res.rolled_over);
        assert_eq!(res.promoted_due.len(), 1);
        assert_eq!(res.promoted_due[0].title, "值班巡检");
        assert_eq!(res.promoted_due[0].date, "2026-10-10");
        assert_eq!(res.promoted_due[0].series_id.as_deref(), Some("wd-left"));
        assert_eq!(res.data.todos.len(), 1);
        assert_eq!(res.data.todos[0].title, "值班巡检");
        assert_eq!(res.data.scheduled.len(), 1);
        assert_eq!(res.data.scheduled[0].id, "s-existing");
        let _ = fs::remove_dir_all(dir);
    }
}

mod phase4_notes_tests {
    use serde_json::json;
    use std::fs;

    use super::super::{
        migration::FILE_NAME,
        model::{validate, TodosFile, FILE_VERSION},
        recurrence::RecurrenceConfig,
        rollover::RolloverTodosRequest,
        service::{apply_loaded, call_on_loaded, rollover_loaded, Loaded, OutsideChanges, TodosChange},
        store::{load, save},
    };
    use super::temp_dir;

    #[test]
    fn note_set_and_apply_changes_keep_notes_and_daily_note_projection_atomically_in_sync() {
        let dir = temp_dir("phase4-notes-projection");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 1,
            "date": "2026-12-07",
            "todos": [],
            "scheduled": [],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null,
            "notes": [
                { "id": "n-permanent", "content": "长期笔记", "pinned": true, "createdAt": 10, "modifiedAt": 10 }
            ]
        }))
        .expect("file");
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };
        let cfg = RecurrenceConfig::default();

        let (_, saved) = call_on_loaded(
            &mut loaded,
            &dir,
            "note.set",
            &json!({ "note": "上午纪要" }),
            &cfg,
            1_765_100_000_000,
            false,
        )
        .expect("note.set");
        assert!(saved);
        assert_eq!(loaded.file.data.daily_note, "上午纪要");
        assert_eq!(loaded.file.data.notes.len(), 2);
        assert_eq!(loaded.file.data.notes[0].id, "daily-2026-12-07");
        assert_eq!(loaded.file.data.notes[0].daily_date.as_deref(), Some("2026-12-07"));
        assert_eq!(loaded.file.data.notes[0].content, "上午纪要");

        call_on_loaded(
            &mut loaded,
            &dir,
            "note.set",
            &json!({ "append": "![截图](</kept/daily.png>)" }),
            &cfg,
            1_765_100_001_000,
            false,
        )
        .expect("note.set append");
        assert_eq!(loaded.file.data.notes.len(), 2);
        assert_eq!(loaded.file.data.daily_note, "上午纪要\n![截图](</kept/daily.png>)");
        assert_eq!(loaded.file.data.notes[0].content, "上午纪要\n![截图](</kept/daily.png>)");

        let edit_notes: TodosChange = serde_json::from_value(json!({
            "baseRevision": loaded.file.revision,
            "notes": [
                {
                    "id": "daily-2026-12-07",
                    "content": "UI 编辑后的今日笔记",
                    "createdAt": 1765100000000u64,
                    "modifiedAt": 1765100002000u64,
                    "dailyDate": "2026-12-07"
                },
                {
                    "id": "n-permanent",
                    "content": "长期笔记",
                    "pinned": true,
                    "createdAt": 10,
                    "modifiedAt": 10
                }
            ]
        }))
        .expect("edit notes");
        let (applied, _) = apply_loaded(&mut loaded, &dir, &edit_notes, &cfg, 1_765_100_002_000).expect("apply notes");
        assert!(applied.updated_fields.contains(&"dailyNote"));
        assert_eq!(applied.data.expect("data").daily_note, "UI 编辑后的今日笔记");

        let delete_daily_note: TodosChange = serde_json::from_value(json!({
            "baseRevision": loaded.file.revision,
            "notes": [
                {
                    "id": "n-permanent",
                    "content": "长期笔记",
                    "pinned": true,
                    "createdAt": 10,
                    "modifiedAt": 10
                }
            ]
        }))
        .expect("delete daily");
        let (deleted_applied, _) = apply_loaded(&mut loaded, &dir, &delete_daily_note, &cfg, 1_765_100_003_000).expect("apply delete");
        assert!(deleted_applied.updated_fields.contains(&"dailyNote"));
        assert_eq!(deleted_applied.data.expect("data").daily_note, "");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rollover_freezes_daily_bound_note_into_archive_and_keeps_permanent_note_while_validating_daily_date() {
        let dir = temp_dir("phase4-rollover-notes");
        let file: TodosFile = serde_json::from_value(json!({
            "version": FILE_VERSION,
            "revision": 3,
            "date": "2026-12-07",
            "todos": [],
            "scheduled": [],
            "archives": [],
            "dailyNote": "",
            "activeTodoId": null,
            "notes": [
                {
                    "id": "daily-2026-12-07",
                    "content": "复盘总结\n![截图](</kept/review.png>)",
                    "createdAt": 100,
                    "modifiedAt": 200,
                    "dailyDate": "2026-12-07"
                }
            ]
        }))
        .expect("file");
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };

        let req = RolloverTodosRequest {
            expected_date: "2026-12-07".into(),
            target_date: "2026-12-08".into(),
            carry_over_incomplete: true,
            note_template: "## 新一天".into(),
            archive_retention_days: 0,
            holiday_aware: None,
            left_behind_scheduled: Vec::new(),
        };
        let res = rollover_loaded(&mut loaded, &dir, &req, &RecurrenceConfig::default(), 1_765_152_000_000, false, None).expect("rollover");
        assert!(res.rolled_over);
        assert_eq!(res.archived_date.as_deref(), Some("2026-12-07"));
        assert_eq!(res.data.archives.len(), 1);
        assert_eq!(res.data.archives[0].daily_note, "复盘总结\n![截图](</kept/review.png>)");
        assert_eq!(res.data.notes.len(), 1);
        assert_eq!(res.data.notes[0].daily_date.as_deref(), Some("2026-12-07"));
        assert_eq!(res.data.daily_note, "## 新一天");

        let mut invalid = load(&dir.join(FILE_NAME)).expect("load").expect("present").data;
        invalid.notes[0].daily_date = Some("2026-02-30".into());
        assert!(validate(&invalid).is_err());

        let _ = fs::remove_dir_all(dir);
    }
}

mod broadcast {
    use serde_json::{json, Value};
    use std::fs;

    use super::super::{
        migration::FILE_NAME,
        recurrence::RecurrenceConfig,
        service::{apply_loaded, hears_todo_changes, Loaded, OutsideChanges, TodosChange},
        store::save,
    };
    use super::{sample, temp_dir};

    #[test]
    fn every_todo_window_but_the_one_that_saved_hears_the_change() {
        let labels = ["main", "desktop-widgets-0", "desktop-widgets-1", "side-left", "side-right", "settings", "translation", "pin-1"];
        let hearing = |caller: Option<&str>| labels.into_iter().filter(|label| hears_todo_changes(label, caller)).collect::<Vec<_>>();
        assert_eq!(hearing(None), ["main", "desktop-widgets-0", "desktop-widgets-1", "side-left", "side-right"]);
        assert_eq!(hearing(Some("main")), ["desktop-widgets-0", "desktop-widgets-1", "side-left", "side-right"]);
        assert_eq!(hearing(Some("desktop-widgets-1")), ["main", "desktop-widgets-0", "side-left", "side-right"]);
        assert_eq!(hearing(Some("settings")), hearing(None));
    }

    #[test]
    fn a_window_that_has_not_seen_another_windows_todos_is_refused_and_told_what_they_are() {
        let dir = temp_dir("two-windows-apply");
        let file = sample();
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };
        let cfg = RecurrenceConfig::default();
        let write = |base: u64, note: &str| -> TodosChange {
            serde_json::from_value(json!({
                "baseRevision": base,
                "todos": [{ "id": "a", "title": "写报告", "completed": false, "createdAt": 1762300000000u64, "note": note }]
            }))
            .expect("change")
        };

        let (island, _) = apply_loaded(&mut loaded, &dir, &write(3, "typed on the island"), &cfg, 1_762_300_000_000).expect("island");
        assert!(island.conflicts.is_empty());
        let (card, saved) = apply_loaded(&mut loaded, &dir, &write(3, "from the desktop card"), &cfg, 1_762_300_000_100).expect("card");
        assert_eq!(card.conflicts, vec!["todos"]);
        assert!(saved.is_none());
        assert_eq!(card.data.expect("latest").todos[0].note.as_deref(), Some("typed on the island"));

        let (again, _) = apply_loaded(&mut loaded, &dir, &write(island.revision, "typed some more"), &cfg, 1_762_300_000_200).expect("again");
        assert!(again.conflicts.is_empty(), "a window is never refused because of its own save");
        assert_eq!(loaded.file.data.todos[0].note.as_deref(), Some("typed some more"));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_window_that_saved_something_else_first_is_still_refused_for_the_lists_it_has_not_seen() {
        let dir = temp_dir("two-windows-other-field");
        let file = sample();
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };
        let cfg = RecurrenceConfig::default();
        let mut apply = |change: Value| {
            let change: TodosChange = serde_json::from_value(change).expect("change");
            apply_loaded(&mut loaded, &dir, &change, &cfg, 1_762_300_000_000).expect("apply").0
        };
        let later = |id: &str| json!([{ "id": id, "title": id, "createdAt": 1762300000000u64, "date": "2030-01-01" }]);

        assert!(apply(json!({ "baseRevision": 3, "todos": [], "scheduled": later("card") })).conflicts.is_empty());
        let note = apply(json!({ "baseRevision": 3, "dailyNote": "typed on the island" }));
        assert!(note.conflicts.is_empty());
        let lists = apply(json!({
            "baseRevision": note.revision,
            "fieldRevisions": { "todos": 3, "scheduled": 3 },
            "todos": [],
            "scheduled": later("island"),
            "dailyNote": "typed some more"
        }));
        assert_eq!(lists.conflicts, vec!["todos", "scheduled"]);
        let latest = lists.data.expect("latest");
        assert_eq!(latest.scheduled[0].id, "card");
        assert_eq!(latest.daily_note, "typed some more");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_saved_window_change_carries_the_new_revision_data_and_fields_and_an_unchanged_one_nothing() {
        let dir = temp_dir("broadcast-apply");
        let file = sample();
        save(&dir.join(FILE_NAME), &file).expect("save");
        let mut loaded = Loaded { file, outside: OutsideChanges::default() };
        let cfg = RecurrenceConfig::default();
        let check: TodosChange = serde_json::from_value(json!({
            "baseRevision": 3,
            "todos": [{ "id": "a", "title": "写报告", "completed": true, "createdAt": 1762300000000u64 }]
        }))
        .expect("change");

        let (applied, payload) = apply_loaded(&mut loaded, &dir, &check, &cfg, 1_762_300_000_000).expect("apply");
        let payload = payload.expect("a saved change is announced");
        assert_eq!(applied.revision, 4);
        assert_eq!(payload["revision"], json!(4));
        assert_eq!(payload["fields"], json!(["todos"]));
        assert_eq!(payload["reason"], json!("update"));
        assert_eq!(payload["completed"], json!([]));
        assert_eq!(payload["data"]["todos"][0]["completed"], json!(true));
        assert_eq!(payload["data"]["dailyNote"], json!("今天"));
        assert_eq!(loaded.outside, OutsideChanges { todos: 4, ..OutsideChanges::default() });

        let again: TodosChange = serde_json::from_value(json!({ "baseRevision": 4, "todos": loaded.file.data.todos.clone() })).expect("same");
        let (unchanged, nothing) = apply_loaded(&mut loaded, &dir, &again, &cfg, 1_762_300_001_000).expect("apply again");
        assert_eq!(unchanged.revision, 4);
        assert!(nothing.is_none());

        let _ = fs::remove_dir_all(dir);
    }
}
