use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use rusqlite::Connection;

use super::*;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fuyu-hermes-{label}-{}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn create_state_db(path: &Path) -> Connection {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE sessions (
            id TEXT PRIMARY KEY,
            title TEXT,
            display_name TEXT,
            model TEXT,
            cwd TEXT,
            started_at REAL,
            last_activity_at REAL,
            ended_at REAL,
            parent_session_id TEXT,
            archived INTEGER DEFAULT 0,
            hidden INTEGER DEFAULT 0
        );",
    )
    .unwrap();
    conn
}

#[test]
fn scans_root_state_db_and_multiple_profile_databases() {
    let root = temp_dir("multi");
    let hermes_home = root.join(".hermes");
    let now_sec = 1_770_000_000.0;
    let now_ms = (now_sec * 1000.0) as i64;

    let root_db = create_state_db(&hermes_home.join("state.db"));
    root_db
        .execute(
            "INSERT INTO sessions (id, title, display_name, model, cwd, started_at, last_activity_at, ended_at, parent_session_id, archived, hidden)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, 0, 0)",
            ("s-root", "Fix auth", Option::<&str>::None, "claude-sonnet-4", "/repo/fuyu", now_sec - 60.0, now_sec - 5.0, Option::<f64>::None),
        )
        .unwrap();
    root_db
        .execute(
            "INSERT INTO sessions (id, title, display_name, model, cwd, started_at, last_activity_at, ended_at, parent_session_id, archived, hidden)
             VALUES ('child-1', 'Subtask', NULL, 'gpt-5', '/repo/fuyu', ?1, ?1, NULL, 's-root', 0, 0)",
            [now_sec - 2.0],
        )
        .unwrap();
    root_db
        .execute(
            "INSERT INTO sessions (id, title, display_name, model, cwd, started_at, last_activity_at, ended_at, parent_session_id, archived, hidden)
             VALUES ('arch-1', 'Old', NULL, 'gpt-5', '/repo/fuyu', ?1, ?1, NULL, NULL, 1, 0)",
            [now_sec - 2.0],
        )
        .unwrap();
    root_db
        .execute(
            "INSERT INTO sessions (id, title, display_name, model, cwd, started_at, last_activity_at, ended_at, parent_session_id, archived, hidden)
             VALUES ('hid-1', 'Hidden', NULL, 'gpt-5', '/repo/fuyu', ?1, ?1, NULL, NULL, 0, 1)",
            [now_sec - 2.0],
        )
        .unwrap();
    drop(root_db);

    let work_db = create_state_db(&hermes_home.join("profiles").join("work").join("state.db"));
    work_db
        .execute(
            "INSERT INTO sessions (id, title, display_name, model, cwd, started_at, last_activity_at, ended_at, parent_session_id, archived, hidden)
             VALUES (?1, NULL, ?2, ?3, ?4, ?5, NULL, ?6, NULL, 0, 0)",
            ("s-1", "Deploy checklist", "gpt-5.4", "/work/api", now_sec - 30.0, now_sec - 10.0),
        )
        .unwrap();
    drop(work_db);

    let lab_db = create_state_db(&hermes_home.join("profiles").join("lab").join("state.db"));
    lab_db
        .execute(
            "INSERT INTO sessions (id, title, display_name, model, cwd, started_at, last_activity_at, ended_at, parent_session_id, archived, hidden)
             VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, NULL, NULL, 0, 0)",
            ("s-1", "Benchmark", "gemini-2.5", "/lab/bench", now_sec - 120.0, now_sec - 3.0),
        )
        .unwrap();
    drop(lab_db);

    let env = |_: &str| Option::<OsString>::None;
    let found = sessions_with(&root, &env, now_ms, 60 * 60 * 1000);
    assert_eq!(found.len(), 3);

    let root_session = found.iter().find(|s| s.session_id == "s-root").unwrap();
    assert_eq!(root_session.provider, "hermes");
    assert_eq!(root_session.title.as_deref(), Some("Fix auth"));
    assert_eq!(root_session.model.as_deref(), Some("claude-sonnet-4"));
    assert_eq!(root_session.phase, "running");

    let work_session = found.iter().find(|s| s.session_id == "work:s-1").unwrap();
    assert_eq!(work_session.title.as_deref(), Some("[work] Deploy checklist"));
    assert_eq!(work_session.phase, "completed");

    let lab_session = found.iter().find(|s| s.session_id == "lab:s-1").unwrap();
    assert_eq!(lab_session.title.as_deref(), Some("[lab] Benchmark"));
    assert_eq!(lab_session.phase, "running");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn hermes_home_env_and_iso_timestamps_are_supported_and_deduplicated() {
    let root = temp_dir("env-iso");
    let custom = root.join("custom-hermes");
    let db = create_state_db(&custom.join("state.db"));
    db.execute(
        "INSERT INTO sessions (id, title, model, cwd, started_at, last_activity_at, ended_at)
         VALUES ('iso-1', 'ISO session', 'claude-opus', '/repo/app', '2026-06-01T10:00:00Z', '2026-06-01T10:05:00Z', NULL)",
        [],
    )
    .unwrap();
    drop(db);

    let now_ms = parse_timestamp_ms("2026-06-01T10:05:10Z").unwrap();
    let custom_os = custom.as_os_str().to_os_string();
    let env = |name: &str| (name == HOME_ENV).then(|| custom_os.clone());
    let paths = database_paths(&root, &env);
    assert_eq!(paths.len(), 1);
    let found = sessions_with(&root, &env, now_ms, 60 * 60 * 1000);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].session_id, "iso-1");
    assert_eq!(found[0].title.as_deref(), Some("ISO session"));
    assert_eq!(found[0].phase, "running");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn handles_minimal_schema_without_optional_columns() {
    let root = temp_dir("minimal");
    let db_path = root.join(".hermes").join("state.db");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let conn = Connection::open(&db_path).unwrap();
    conn.execute_batch(
        "CREATE TABLE sessions (id TEXT PRIMARY KEY, started_at INTEGER);
         INSERT INTO sessions (id, started_at) VALUES ('min-1', 1770000000000);",
    )
    .unwrap();
    drop(conn);

    let rows = read_database(&db_path, None, 1_769_999_000_000).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].summary.session_id, "min-1");
    assert_eq!(rows[0].summary.updated_at, 1_770_000_000_000);

    let _ = fs::remove_dir_all(&root);
}
