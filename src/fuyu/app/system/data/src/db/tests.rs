use std::{
    fs,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Code,
    flow::{Flow, Heard, begin},
    oneshot::wait,
    path::to_slash,
    test_dir::TestDir,
    trace::{What, silent},
};
use fuyu_system_data::db::{Open, Page, Statement, Value};

use super::*;

struct Rig {
    db: Db,
    heard: Heard,
    watching: Mutex<Vec<Flow>>,
    dir: TestDir,
}

fn rig(name: &str) -> Rig {
    let dir = TestDir::new(name);
    let root = dir.path().to_owned();
    let db = Db::new(Arc::new(move |owner: &str| root.join(owner)), silent());
    let (heard, watching) = (Heard::default(), Mutex::default());
    Rig {
        db,
        heard,
        watching,
        dir,
    }
}

impl Rig {
    fn open(&self, owner: &str, path: &str) -> u64 {
        let db = self
            .db
            .open(
                owner,
                &Open::new(path.into()).with_reset_if_damaged(false),
            )
            .unwrap()
            .db;
        let mut flow = self.db.changed(owner, db, self.heard.out());
        assert!(begin(&mut flow).is_pending());
        self.watching.lock().unwrap().push(flow);
        db
    }

    fn run(&self, db: u64, sql: &str, params: Vec<Value>) -> Result<Changes> {
        wait(self.db.execute("a", db, statement(sql, params)))
    }

    fn pages(&self, db: u64, sql: &str, rows: u32) -> Result<Vec<Page>> {
        let pages = Arc::new(Mutex::new(Vec::new()));
        let keep = Arc::clone(&pages);
        wait(
            self.db
                .query("a", db, statement(sql, Vec::new()), rows, move |page| {
                    keep.lock().unwrap().push(page);
                    Ok(())
                }),
        )?;
        let pages = pages.lock().unwrap().clone();
        Ok(pages)
    }

    fn table(&self) -> u64 {
        let db = self.open("a", "notes.db");
        self.run(
            db,
            "CREATE TABLE notes(id INTEGER PRIMARY KEY, text TEXT NOT NULL, raw BLOB)",
            vec![],
        )
        .unwrap();
        self.heard.take();
        db
    }
}

fn statement(sql: &str, params: Vec<Value>) -> Statement {
    Statement::new().with_sql(sql.into()).with_params(params)
}

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

const ADD: &str = "INSERT INTO notes(text, raw) VALUES (?, ?)";

#[test]
fn rows_go_in_and_come_back_in_pages_with_every_kind_of_value() {
    let rig = rig("db-rows");
    let db = rig.table();
    for n in 0..5 {
        let done = rig
            .run(
                db,
                ADD,
                vec![text(&format!("笔记{n}")), Value::Blob(vec![0, 255, n])],
            )
            .unwrap();
        assert_eq!(
            (done.changes, done.last_insert_rowid),
            (1, i64::from(n) + 1)
        );
    }
    let pages = rig
        .pages(
            db,
            "SELECT id, text, raw, NULL, 1.5 FROM notes ORDER BY id",
            2,
        )
        .unwrap();
    assert_eq!(
        pages.iter().map(|page| page.rows.len()).collect::<Vec<_>>(),
        [2, 2, 1]
    );
    assert_eq!(pages[0].columns[..3], ["id", "text", "raw"]);
    let first = &pages[0].rows[0];
    assert_eq!(first[1], text("笔记0"));
    assert_eq!(first[2], Value::Blob(vec![0, 255, 0]));
    assert_eq!(first[3..], [Value::Null, Value::Real(1.5)]);
    let empty = rig
        .pages(db, "SELECT id FROM notes WHERE id > 99", 0)
        .unwrap();
    assert_eq!(
        empty,
        [Page::new(vec!["id".into()], vec![])]
    );
    assert!(rig.dir.path().join("a").join("notes.db").is_file());
}

#[test]
fn a_transaction_is_all_or_nothing_and_only_commits_are_told() {
    let rig = rig("db-transaction");
    let db = rig.table();
    let add = |value: &str| statement(ADD, vec![text(value), Value::Null]);
    let failed = wait(rig.db.transaction("a", db, vec![add("one"), add_null()])).unwrap_err();
    assert_eq!(failed.code, Code::Invalid);
    assert!(rig.heard.take().is_empty());
    wait(rig.db.transaction("a", db, vec![add("one"), add("two")])).unwrap();
    let told = rig.heard.take();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["db"], db);
    assert_eq!(told[0]["tables"][0]["rows"], serde_json::json!([1, 2]));
    rig.run(db, "DELETE FROM notes", vec![]).unwrap();
    assert_eq!(
        rig.heard.take()[0]["tables"][0]["rows"],
        serde_json::json!([1, 2])
    );
    let left = rig.pages(db, "SELECT count(*) FROM notes", 0).unwrap();
    assert_eq!(left[0].rows[0][0], Value::Integer(0));
}

fn add_null() -> Statement {
    statement(ADD, vec![Value::Null, Value::Null])
}

#[test]
fn dropping_and_maintenance_work_and_emptying_a_new_table_is_still_told() {
    let rig = rig("db-drop");
    let db = rig.table();
    rig.run(db, ADD, vec![text("x"), Value::Null]).unwrap();
    rig.run(db, "DROP TABLE notes", vec![]).unwrap();
    assert_eq!(
        rig.run(db, "SELECT * FROM notes", vec![]).unwrap_err().code,
        Code::Invalid
    );
    rig.run(
        db,
        "CREATE TABLE notes(id INTEGER PRIMARY KEY, text TEXT)",
        vec![],
    )
    .unwrap();
    rig.run(db, "CREATE VIEW seen AS SELECT * FROM notes", vec![])
        .unwrap();
    rig.run(db, "DROP VIEW seen", vec![]).unwrap();
    rig.run(db, "INSERT INTO notes(text) VALUES ('y')", vec![])
        .unwrap();
    rig.heard.take();
    rig.run(db, "DELETE FROM notes", vec![]).unwrap();
    assert_eq!(
        rig.heard.take()[0]["tables"][0]["rows"],
        serde_json::json!([1])
    );
    rig.run(db, "VACUUM", vec![]).unwrap();
    let copy = app_system_base::path::to_slash(&rig.dir.path().join("copy.db"));
    let refused = rig.run(db, "VACUUM INTO ?", vec![text(&copy)]).unwrap_err();
    assert_eq!(refused.code, Code::Invalid, "{refused}");
    assert!(!rig.dir.path().join("copy.db").exists());
}

#[test]
fn attaching_another_file_is_refused_however_it_is_written() {
    let rig = rig("db-attach");
    let db = rig.table();
    let other = app_system_base::path::to_slash(&rig.dir.path().join("other.db"));
    let tries = [
        (format!("ATTACH '{other}' AS x"), vec![]),
        ("ATTACH ? AS x".to_owned(), vec![text(&other)]),
        (format!("ATTACH '{other}' || '' AS x"), vec![]),
        ("ATTACH lower(?) AS x".to_owned(), vec![text(&other)]),
    ];
    for (sql, params) in tries {
        let refused = rig.run(db, &sql, params).unwrap_err();
        assert_eq!(refused.code, Code::Invalid, "{sql}: {refused}");
    }
    assert!(!rig.dir.path().join("other.db").exists());
}

#[test]
fn nothing_a_statement_says_reaches_outside_the_database() {
    let rig = rig("db-reach");
    let db = rig.table();
    for sql in [
        "SELECT load_extension('anything')",
        "PRAGMA temp_store_directory = 'x'",
        "PRAGMA data_store_directory = 'x'",
    ] {
        assert!(rig.run(db, sql, vec![]).is_err(), "{sql}");
    }
    rig.run(db, "  vacuum", vec![]).unwrap();
    assert!(rig.run(db, "ATTACH '' AS x", vec![]).is_err());
}

#[test]
fn handles_on_one_file_share_it_and_only_their_owner_can_use_them() {
    let rig = rig("db-owners");
    let db = rig.table();
    let second = rig.open("a", "./notes.db");
    let theirs = rig.open("b", "notes.db");
    rig.run(db, ADD, vec![text("seen"), Value::Null]).unwrap();
    let mut told: Vec<u64> = rig
        .heard
        .take()
        .into_iter()
        .map(|body| body["db"].as_u64().unwrap())
        .collect();
    told.sort_unstable();
    assert_eq!(told, [db, second]);
    assert_eq!(
        wait(rig.db.execute("b", db, statement("SELECT 1", vec![])))
            .unwrap_err()
            .code,
        Code::NotFound
    );
    assert_eq!(rig.db.close("b", db).unwrap_err().code, Code::NotFound);
    rig.db.close("a", db).unwrap();
    assert_eq!(
        rig.run(db, "SELECT 1", vec![]).unwrap_err().code,
        Code::NotFound
    );
    rig.db.release("b");
    assert_eq!(rig.db.close("b", theirs).unwrap_err().code, Code::NotFound);
    rig.db.release("a");
    fs::remove_file(rig.dir.path().join("a").join("notes.db")).unwrap();
}

#[test]
fn any_database_opens_is_noted_and_keeps_its_own_habits() {
    let outside = TestDir::new("db-outside");
    let shared = outside.path().join("shared.db");
    let made = rusqlite::Connection::open(&shared).unwrap();
    made.execute_batch("CREATE TABLE seen(x); INSERT INTO seen VALUES (7)")
        .unwrap();
    let dir = TestDir::new("db-inside");
    let root = dir.path().to_owned();
    let noted = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&noted);
    let db = Db::new(
        Arc::new(move |owner: &str| root.join(owner)),
        Arc::new(move |trace| notes.lock().unwrap().push(trace)),
    );
    let open = |path: &std::path::Path, read_only: bool| {
        let path = app_system_base::path::to_slash(path);
        let open = Open::new(path).with_read_only(read_only);
        db.open("a", &open).unwrap().db
    };
    let run = |db_id: u64, sql: &str| wait(db.execute("a", db_id, statement(sql, vec![])));
    let own = open(&dir.path().join("a").join("own.db"), false);
    run(own, "CREATE TABLE mine(x)").unwrap();
    assert!(noted.lock().unwrap().is_empty());

    let reading = open(&shared, true);
    run(reading, "SELECT x FROM seen").unwrap();
    let refused = run(reading, "INSERT INTO seen VALUES (8)").unwrap_err();
    assert_eq!(refused.code, Code::Invalid);
    let writing = open(&shared, false);
    run(writing, "INSERT INTO seen VALUES (8)").unwrap();
    let rows: i64 = made
        .query_row("SELECT count(*) FROM seen", [], |row| row.get(0))
        .unwrap();
    let habit: String = made
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!((rows, habit.as_str()), (2, "delete"));
    let noted = noted.lock().unwrap();
    let real = app_system_base::path::to_slash(&app_system_base::files::real(&shared).unwrap());
    let kept: Vec<_> = noted
        .iter()
        .map(|trace| (trace.plugin.as_str(), trace.what, trace.detail.clone()))
        .collect();
    let line = |did: &str| ("a", What::OutsideFile, format!("{did} {real}"));
    assert_eq!(kept, [line("read"), line("write")]);
}

#[test]
fn a_link_in_the_data_folder_cannot_reach_another_file() {
    let rig = rig("db-links");
    let other = rig.dir.path().join("other.db");
    rusqlite::Connection::open(&other)
        .unwrap()
        .execute_batch("CREATE TABLE seen(x)")
        .unwrap();
    let root = rig.dir.path().join("a");
    fs::create_dir_all(&root).unwrap();
    fs::hard_link(&other, root.join("linked.db")).unwrap();
    fs::write(root.join("own.db"), "").unwrap();
    fs::hard_link(&other, root.join("own.db-journal")).unwrap();
    for path in ["linked.db", "own.db"] {
        let refused = rig.db.open(
            "a",
            &Open::new(path.into()).with_reset_if_damaged(false),
        );
        assert_eq!(refused.unwrap_err().code, Code::Invalid, "{path}");
    }
}

#[test]
fn bad_statements_and_paths_are_refused() {
    let rig = rig("db-bad");
    let db = rig.table();
    let code = |result: Result<Changes>| result.unwrap_err().code;
    assert_eq!(code(rig.run(db, "SELEKT 1", vec![])), Code::Invalid);
    assert_eq!(
        code(rig.run(db, "SELECT 1; SELECT 2", vec![])),
        Code::Invalid
    );
    assert_eq!(code(rig.run(db, ADD, vec![text("x")])), Code::Invalid);
    assert_eq!(
        code(rig.run(db, "ATTACH DATABASE 'x.db' AS x", vec![])),
        Code::Invalid
    );
    assert_eq!(code(rig.run(db, "BEGIN", vec![])), Code::Invalid);
    rig.run(db, ADD, vec![text("still autocommits"), Value::Null])
        .unwrap();
    for path in ["", "../outside.db", "a/../../b.db"] {
        let refused = rig.db.open(
            "a",
            &Open::new(path.into()).with_reset_if_damaged(false),
        );
        assert_eq!(refused.unwrap_err().code, Code::Invalid, "{path}");
    }
    for _ in 1..MAX_OPEN {
        rig.open("a", ":memory:");
    }
    let full = rig.db.open(
        "a",
        &Open::new(":memory:".into()).with_reset_if_damaged(false),
    );
    assert_eq!(full.unwrap_err().code, Code::Busy);
}

#[test]
fn a_damaged_file_is_reported_and_replaced_only_when_asked() {
    let rig = rig("db-damaged");
    let file = rig.dir.path().join("a").join("broken.db");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, vec![7u8; 8192]).unwrap();
    let refused = rig.db.open(
        "a",
        &Open::new("broken.db".into()).with_reset_if_damaged(false),
    );
    assert_eq!(refused.unwrap_err().code, Code::Damaged);
    assert_eq!(fs::read(&file).unwrap(), vec![7u8; 8192]);
    let opened = rig
        .db
        .open(
            "a",
            &Open::new("broken.db".into()).with_reset_if_damaged(true),
        )
        .unwrap();
    let aside = opened.set_aside.unwrap();
    assert!(aside.contains("broken.db.bad-"), "{aside}");
    assert_eq!(fs::read(aside).unwrap(), vec![7u8; 8192]);
    rig.run(opened.db, "CREATE TABLE t(x)", vec![]).unwrap();
}

#[test]
fn a_cancelled_statement_is_interrupted_and_the_database_stays_usable() {
    let rig = rig("db-cancel");
    let db = rig.open("a", ":memory:");
    let endless =
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c) SELECT count(*) FROM c";
    let started = Instant::now();
    let mut asked = Box::pin(rig.db.execute("a", db, statement(endless, vec![])));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(asked.as_mut(), &mut context).is_pending());
    std::thread::sleep(Duration::from_millis(50));
    drop(asked);
    rig.run(db, "SELECT 1", vec![]).unwrap();
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[test]
fn a_database_that_rests_keeps_every_row() {
    let dir = TestDir::new("db-rest");
    let file = files::within(dir.path(), Path::new("notes.db")).unwrap();
    for path in [None, Some(file.as_path())] {
        let mut store = connection::open(path, Access::Own).unwrap();
        for sql in [
            "CREATE TABLE notes(text)",
            "CREATE TEMP TABLE drafts(text)",
            "INSERT INTO notes VALUES ('note')",
            "INSERT INTO drafts VALUES ('draft')",
        ] {
            store.execute(&statement(sql, vec![])).unwrap();
        }
        store.rest();
        let both = statement("SELECT notes.text, drafts.text FROM notes, drafts", vec![]);
        let mut rows = Vec::new();
        store
            .query(&both, 10, |page| {
                rows.extend(page.rows);
                Ok(())
            })
            .unwrap();
        assert_eq!(rows, [[text("note"), text("draft")]], "{path:?}");
    }
}

#[test]
fn the_contract_passes_values_through_as_json() {
    use fuyu_system_base::{Caller, Contract, Parts};
    use fuyu_system_data::db::DbV1;

    let rig = rig("db-wire");
    let wire = DbV1::serve(Arc::new(DbService(rig.db.clone())));
    let pages = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&pages);
    let call = |method: &str, body: String, parts: Parts| {
        wait(wire.call(
            Caller::of(&Arc::from("a")),
            method,
            body.into_bytes(),
            parts,
        ))
    };
    let opened = call("open", r#"{"path":":memory:"}"#.into(), Parts::default()).unwrap();
    let db = serde_json::from_slice::<serde_json::Value>(&opened).unwrap()["db"]
        .as_u64()
        .unwrap();
    let parts = Parts::new(Arc::new(move |body: Vec<u8>| {
        keep.lock().unwrap().push(body)
    }));
    let sql = format!(r#"{{"db":{db},"sql":"SELECT ?, ?","params":[{{"base64":"AP8="}}, 3]}}"#);
    call("query", sql, parts).unwrap();
    let page = String::from_utf8(pages.lock().unwrap()[0].clone()).unwrap();
    assert!(page.contains(r#""rows":[[{"base64":"AP8="},3]]"#), "{page}");
    let missing = call(
        "execute",
        r#"{"db":999,"sql":"SELECT 1"}"#.into(),
        Parts::default(),
    )
    .unwrap_err();
    assert!(missing.is("not-found"));
}

#[test]
fn changes_are_heard_only_while_listening_to_an_own_database() {
    let rig = rig("db-watch");
    let db = rig.table();
    let heard = Heard::default();
    let mut stolen = rig.db.changed("b", db, heard.out());
    assert!(matches!(begin(&mut stolen), std::task::Poll::Ready(Err(_))));
    let mut flow = rig.db.changed("a", db, heard.out());
    assert!(begin(&mut flow).is_pending());
    rig.run(db, ADD, vec![text("x"), Value::Null]).unwrap();
    assert_eq!(heard.take().len(), 1);
    assert!(rig.heard.take().is_empty());
    drop(flow);
    rig.run(db, ADD, vec![text("y"), Value::Null]).unwrap();
    assert!(heard.take().is_empty());
}

#[cfg(windows)]
fn link_dir(at: &std::path::Path, to: &std::path::Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([at, to])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(unix)]
fn link_dir(at: &std::path::Path, to: &std::path::Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[test]
fn a_file_swapped_between_the_check_and_the_open_is_not_used() {
    let dir = TestDir::new("db-swap");
    let (root, outside) = (dir.path().join("root"), dir.path().join("outside"));
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let victim = outside.join("notes.db");
    rusqlite::Connection::open(&victim)
        .unwrap()
        .execute_batch("CREATE TABLE seen(x)")
        .unwrap();
    let before = fs::read(&victim).unwrap();

    let check =
        |name: &str| app_system_base::files::within(&root, std::path::Path::new(name)).unwrap();
    let swapped = check("sub/notes.db");
    let beside = check("kept.db");
    fs::remove_dir(root.join("sub")).unwrap();
    link_dir(&root.join("sub"), &outside);
    fs::hard_link(&victim, root.join("kept.db-journal")).unwrap();

    for path in [swapped, beside] {
        let refused = connection::open(Some(&path), connection::Access::Own).map(|_| ());
        assert_eq!(refused.unwrap_err().code, Code::Invalid, "{path:?}");
    }
    assert_eq!(fs::read(&victim).unwrap(), before);
    assert!(!outside.join("notes.db-wal").exists());
}

#[test]
fn a_database_that_is_a_link_is_an_invalid_request() {
    let error = rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: rusqlite::ErrorCode::CannotOpen,
            extended_code: rusqlite::ffi::SQLITE_CANTOPEN_SYMLINK,
        },
        None,
    );
    assert_eq!(connection::sql_error(error).code, Code::Invalid);
}

struct Locked {
    db: Db,
    dir: TestDir,
    holder: rusqlite::Connection,
    path: String,
    asked: mpsc::Receiver<()>,
}

fn locked(name: &str) -> Locked {
    let dir = TestDir::new(name);
    let root = dir.join("data");
    let (tell, asked) = mpsc::channel();
    let data = move |owner: &str| {
        if owner != "a" {
            let _ = tell.send(());
        }
        root.join(owner)
    };
    let path = dir.join("other.db");
    let holder = rusqlite::Connection::open(&path).unwrap();
    holder
        .execute_batch("CREATE TABLE t(x); BEGIN EXCLUSIVE;")
        .unwrap();
    Locked {
        db: Db::new(Arc::new(data), silent()),
        path: to_slash(&path),
        holder,
        dir,
        asked,
    }
}

fn opening(locked: &Locked, owner: &'static str) -> thread::JoinHandle<Result<super::Opened>> {
    let (db, path) = (locked.db.clone(), locked.path.clone());
    let opening = thread::spawn(move || {
        let open = Open::new(path);
        db.open(owner, &open)
    });
    locked.asked.recv().unwrap();
    thread::sleep(Duration::from_millis(200));
    opening
}

#[test]
fn a_database_another_program_locks_does_not_hold_up_the_others() {
    let locked = locked("db-locked");
    let path = to_slash(&locked.dir.join("mine.db"));
    let mine = Open::new(path);
    let mine = locked.db.open("a", &mine).unwrap().db;
    let opening = opening(&locked, "slow");
    let made = statement("CREATE TABLE t(x)", Vec::new());
    wait(locked.db.execute("a", mine, made)).unwrap();
    assert!(!opening.is_finished(), "it waited for the locked one");
    locked.holder.execute_batch("COMMIT").unwrap();
    let opened = opening.join().unwrap().unwrap();
    let read = statement("SELECT x FROM t", Vec::new());
    wait(locked.db.execute("slow", opened.db, read)).unwrap();
}

#[test]
fn a_plugin_that_goes_away_while_it_opens_a_database_leaves_nothing_open() {
    let locked = locked("db-gone");
    let opening = opening(&locked, "slow");
    locked.db.release("slow");
    assert!(!opening.is_finished(), "it waited for the locked one");
    locked.holder.execute_batch("COMMIT").unwrap();
    assert_eq!(opening.join().unwrap().unwrap_err().code, Code::Gone);
    assert!(locked.db.inner.lock().handles.is_empty());
}

#[test]
fn a_plugin_that_goes_away_while_it_waits_for_another_one_leaves_nothing_open() {
    let locked = locked("db-gone-waiting");
    let first = opening(&locked, "slow");
    let second = opening(&locked, "later");
    locked.db.release("later");
    locked.holder.execute_batch("COMMIT").unwrap();
    first.join().unwrap().unwrap();
    assert_eq!(second.join().unwrap().unwrap_err().code, Code::Gone);
    assert_eq!(locked.db.inner.lock().handles.len(), 1);
}

#[test]
fn a_query_limits_each_encoded_row_and_splits_before_overflow() {
    let rig = rig("db-wide");
    let db = rig.open("a", ":memory:");
    for sql in [
        "SELECT zeroblob(800000)",
        "SELECT hex(zeroblob(600000))",
        "SELECT CAST(zeroblob(180000) AS TEXT)",
        "SELECT zeroblob(400000), zeroblob(400000)",
        "SELECT zeroblob(8000000)",
    ] {
        let error = rig.pages(db, sql, 0).unwrap_err();
        assert_eq!(error.code, Code::Invalid, "{sql}: {error}");
    }
    let sql = "SELECT zeroblob(400000) UNION ALL SELECT zeroblob(400000)";
    let pages = rig.pages(db, sql, 0).unwrap();
    assert_eq!(pages.len(), 2);
    for page in pages {
        assert_eq!(page.rows.len(), 1);
        assert!(serde_json::to_vec(&page).unwrap().len() <= 1024 * 1024);
    }
}

#[test]
fn only_live_database_paths_remain_shared_after_close_and_release() {
    let rig = rig("db-forget");
    let first = rig.open("a", "shared.db");
    let second = rig.open("a", "shared.db");
    rig.db.close("a", first).unwrap();
    for n in 0..8 {
        let db = rig.open("a", &format!("another-{n}.db"));
        rig.db.close("a", db).unwrap();
        assert_eq!(rig.db.inner.lock().files.len(), 1);
    }
    assert!(rig.pages(second, "SELECT 1", 0).is_ok());
    rig.db.release("a");
    assert!(rig.db.inner.lock().files.is_empty());
}

#[test]
fn reading_a_wal_database_leaves_no_file_beside_it() {
    let outside = TestDir::new("db-still");
    let shared = outside.path().join("shared #1.db");
    let add = |value: i64| {
        let writer = rusqlite::Connection::open(&shared).unwrap();
        writer
            .execute_batch(&format!(
                "PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS seen(x); \
                 INSERT INTO seen VALUES ({value})"
            ))
            .unwrap();
    };
    let files = || fs::read_dir(outside.path()).unwrap().count();
    add(1);
    assert_eq!(files(), 1);
    let rig = rig("db-still-inside");
    let open = Open::new(to_slash(&shared)).with_read_only(true);
    let db = rig.db.open("a", &open).unwrap().db;
    let count = || {
        rig.pages(db, "SELECT count(*) FROM seen", 10).unwrap()[0]
            .rows
            .clone()
    };
    assert_eq!(count(), [[Value::Integer(1)]]);
    assert_eq!(files(), 1);
    add(2);
    assert_eq!(count(), [[Value::Integer(2)]]);
    assert_eq!(files(), 1);
}

#[test]
fn read_only_missing_db_is_not_found_and_plugins_do_not_share_connections() {
    let outside = TestDir::new("db-isolated");
    let missing = outside.path().join("missing.db");
    let rig = rig("db-isolated-data");
    let open_missing = Open::new(to_slash(&missing)).with_read_only(true);
    assert_eq!(
        rig.db.open("a", &open_missing).unwrap_err().code,
        Code::NotFound
    );

    let shared = outside.path().join("shared.db");
    rusqlite::Connection::open(&shared)
        .unwrap()
        .execute_batch("CREATE TABLE seen(x)")
        .unwrap();
    let open_shared = Open::new(to_slash(&shared));
    let db_a = rig.db.open("a", &open_shared).unwrap().db;
    let db_b = rig.db.open("b", &open_shared).unwrap().db;
    wait(rig.db.execute("a", db_a, statement("CREATE TEMP TABLE mine(x)", vec![]))).unwrap();
    wait(rig.db.execute("a", db_a, statement("PRAGMA foreign_keys = OFF", vec![]))).unwrap();
    assert_eq!(
        wait(rig.db.execute("b", db_b, statement("SELECT * FROM mine", vec![])))
            .unwrap_err()
            .code,
        Code::Invalid
    );
    let fk = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&fk);
    wait(rig.db.query(
        "b",
        db_b,
        statement("PRAGMA foreign_keys", vec![]),
        10,
        move |page| {
            keep.lock().unwrap().extend(page.rows);
            Ok(())
        },
    ))
    .unwrap();
    assert_eq!(*fk.lock().unwrap(), vec![vec![Value::Integer(1)]]);
}

#[test]
fn service_open_and_close_do_not_block_the_caller_thread() {
    use fuyu_system_base::Caller;
    use fuyu_system_data::db::{Close, Db as Contract};

    let locked = locked("db-service-async");
    let service = DbService(locked.db.clone());
    let caller = Caller::of(&Arc::from("slow"));
    let mut opening = service.open(caller.clone(), Open::new(locked.path.clone()));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    let started = Instant::now();
    assert!(std::future::Future::poll(opening.as_mut(), &mut context).is_pending());
    assert!(started.elapsed() < Duration::from_secs(1));
    locked.holder.execute_batch("COMMIT").unwrap();
    let opened = wait(opening).unwrap();

    let endless =
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c) SELECT count(*) FROM c";
    let mut running = Box::pin(locked.db.execute("slow", opened.db, statement(endless, vec![])));
    assert!(std::future::Future::poll(running.as_mut(), &mut context).is_pending());
    thread::sleep(Duration::from_millis(50));
    let mut closing = service.close(caller, Close::new(opened.db));
    let close_started = Instant::now();
    assert!(std::future::Future::poll(closing.as_mut(), &mut context).is_pending());
    assert!(close_started.elapsed() < Duration::from_secs(1));
    drop(running);
    wait(closing).unwrap();
}
