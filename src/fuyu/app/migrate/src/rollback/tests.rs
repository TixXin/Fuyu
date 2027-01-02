use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};

use rusqlite::Connection;
use serde_json::{Value, json};

use super::{Choice, Group, Plan, Prepared, current::{FAVORITES, NOTES, SNIPPETS, TODOS}, stage_current};

fn database(data: &Path, name: &str, sql: &str) {
    let path = data.join("engine/data").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    Connection::open(path).unwrap().execute_batch(sql).unwrap();
}

fn stage(home: &Path, data: &Path, destination: &Path) -> std::io::Result<Prepared> {
    stage_current(home, data, destination, &Plan {
        old_version: "0.4.2", new_version: "0.5.0", now_ms: 1000,
        exported_at: "2026-12-26", upgrade_day: &BTreeMap::new(),
    })
}

fn journal() -> Value {
    json!({
        "version":2, "revision":2, "date":"2026-12-26", "dailyNote":"old day", "extra":3,
        "todos":[{"id":"old","title":"old todo","completed":false,"createdAt":5}],
        "scheduled":[], "notes":[{"id":"before","content":"old","createdAt":1,"modifiedAt":2}],
        "archives":[{"date":"2026-12-25","todos":[],"dailyNote":"old past","extra":4,"savedAt":1,"savedToDisk":false}]
    })
}

fn todos(data: &Path) {
    database(data, TODOS, r#"
        CREATE TABLE meta(key TEXT,value TEXT);
        INSERT INTO meta VALUES('upgraded','1'),('today','2026-12-26');
        CREATE TABLE item(bucket INTEGER,day TEXT,ord INTEGER,data TEXT);
        INSERT INTO item VALUES(0,'',0,'{"id":"a","title":"new","completed":false,"createdAt":1,"extra":9}'),
            (1,'',0,'{"id":"b","title":"future","completed":false,"createdAt":2,"date":"2026-12-30"}'),
            (2,'2026-12-25',0,'{"id":"c","title":"past","completed":true,"createdAt":3}');
    "#);
}

fn notes(data: &Path) {
    database(data, NOTES, r#"
        CREATE TABLE meta(key TEXT,value TEXT);
        INSERT INTO meta VALUES('upgraded','1');
        CREATE TABLE notes(id TEXT,body TEXT);
        INSERT INTO notes VALUES('d','{"id":"d","content":"today","dailyDate":"2026-12-26","createdAt":1,"modifiedAt":2}');
        CREATE TABLE days(date TEXT,content TEXT);
        INSERT INTO days VALUES('2026-12-25','past note');
        CREATE TABLE gone(id TEXT,at INTEGER);
    "#);
}

fn read(file: &Path) -> Value {
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

#[test]
fn only_imported_sections_replace_their_part_of_a_shared_file() {
    let (old, data, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (old, data, copy) = (old.path(), data.path(), copy.path());
    fs::write(old.join("todos.json"), journal().to_string()).unwrap();
    todos(data);
    database(data, NOTES, "CREATE TABLE meta(key TEXT,value TEXT)");
    let prepared = stage(old, data, copy).unwrap();
    let files = copy.join("backups").join(&prepared.id).join("files");
    let document = read(&files.join("todos.json"));
    assert_eq!(prepared.contents.todos, Some(3));
    assert_eq!(prepared.contents.notes, None);
    assert_eq!(document["notes"], journal()["notes"]);
    assert_eq!(document["dailyNote"], "old day");
    assert_eq!(document["archives"][0]["dailyNote"], "old past");
    assert_eq!(document["todos"][0]["extra"], 9);
    assert_eq!(document["scheduled"][0]["title"], "future");
    assert_eq!(document["archives"][0]["todos"][0]["title"], "past");
    assert!(!files.join("clipboard-history.db").exists());
    assert!(!files.join("clipboard-links.json").exists());
    assert_eq!(read(&old.join("todos.json")), journal());
    assert!(!old.join("backups").exists());
}

#[test]
fn an_install_failure_never_queues_a_restore_and_both_edits_need_a_decision() {
    let (old, data, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (old, data, copy) = (old.path(), data.path(), copy.path());
    let source = old.join("todos.json");
    fs::write(&source, journal().to_string()).unwrap();
    notes(data);
    todos(data);
    let prepared = stage(old, data, copy).unwrap();
    let pending = copy.join("backups/restore-pending.json");
    assert!(!prepared.install(old, data, || Ok(false)).unwrap());
    assert!(!pending.exists());
    assert!(super::review_return(copy, old, data).unwrap().is_none());
    assert!(prepared.install(old, data, || Ok(true)).unwrap());
    assert_eq!(read(&pending), json!({"id":prepared.id}));
    assert!(!old.join("backups").exists());
    assert_eq!(read(&source), journal());
    let again = Prepared::open(copy, &prepared.id).unwrap();
    let restored = copy.join("backups").join(&prepared.id).join("files/todos.json");
    let mut document = read(&restored);
    assert_eq!(document["dailyNote"], "today");
    assert_eq!(document["notes"][0]["content"], "today");
    assert_eq!(document["archives"][0]["dailyNote"], "past note");
    assert_eq!(document["archives"][0]["extra"], 4);
    fs::copy(restored, &source).unwrap();
    assert!(again.review(old, data).unwrap().changed.is_empty());
    document["todos"][0]["title"] = "changed in old".into();
    fs::write(&source, document.to_string()).unwrap();
    assert_eq!(again.review(old, data).unwrap().changed, BTreeSet::from([Group::Todos]));
    document["dailyNote"] = "another day".into();
    fs::write(&source, document.to_string()).unwrap();
    database(data, TODOS, "UPDATE meta SET value='2026-12-27' WHERE key='today'");
    let review = again.review(old, data).unwrap();
    assert_eq!(review.both, BTreeSet::from([Group::Todos]));
    assert_eq!(super::review_return(copy, old, data).unwrap().unwrap(), review);
    assert!(review.resolve(&BTreeMap::new()).is_err());
    let choices = BTreeMap::from([(Group::Todos, Choice::KeepCurrent), (Group::Notes, Choice::ImportOld)]);
    assert_eq!(review.resolve(&choices).unwrap(), BTreeSet::from([Group::Notes]));
    assert_eq!(read(&source), document);
}

#[test]
fn favorite_text_comes_from_the_side_table_and_unrelated_history_and_settings_survive() {
    let (old, data, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (old, data, copy) = (old.path(), data.path(), copy.path());
    let original = old.join("clipboard-history.db");
    Connection::open(&original).unwrap().execute_batch(r#"
        CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT);
        INSERT INTO meta VALUES
            ('schema','1'),
            ('settings','{"enabled":true,"maxItems":81,"captureImages":false}'),
            ('order','["old"]'),
            ('backupSha256','stale-sha'),
            ('backupHashes','["h"]'),
            ('backupSnippets','["a"]'),
            ('backupSince','1'),
            ('backupOpenCount','1');
        CREATE TABLE items(id TEXT PRIMARY KEY,hash TEXT,copied_at INTEGER,body TEXT);
        INSERT INTO items VALUES('old','h',1,'{"id":"old","favorite":false}');
    "#).unwrap();
    let before = fs::read(&original).unwrap();
    fs::write(old.join("clipboard-links.json"), r#"{"version":2,"settings":{"notice":false}}"#).unwrap();
    database(data, SNIPPETS, r#"
        CREATE TABLE kept(key TEXT,value TEXT);
        INSERT INTO kept VALUES('imported','1'),('order','{"phrases":["b","a"]}'),
            ('p:a','{"title":"A","text":"one"}'),('p:b','{"title":"B","text":"two"}'),
            ('l:example','{"title":"example","url":"https://example.org","addedAt":11}');
    "#);
    database(data, FAVORITES, r#"
        CREATE TABLE meta(key TEXT,value TEXT);
        INSERT INTO meta VALUES('upgraded','upgraded');
        CREATE TABLE items(id TEXT,copied_at INTEGER,body TEXT);
        INSERT INTO items VALUES('new',2,'{"id":"new","kind":"text","hash":"x","createdAt":1,"copiedAt":2,"favorite":true,"preview":"x","long":true}'),
            ('image',3,'{"id":"image","kind":"image","favorite":true}'),('skip',4,'{"id":"skip","favorite":false}');
        CREATE TABLE texts(id TEXT,text TEXT,html TEXT);
        INSERT INTO texts VALUES('new','the whole text',null);
    "#);
    let prepared = stage(old, data, copy).unwrap();
    let counts = prepared.contents;
    assert_eq!((counts.links, counts.phrases, counts.favorites, counts.skipped_images), (Some(1), Some(2), Some(1), 1));
    let files = copy.join("backups").join(prepared.id).join("files");
    let links = read(&files.join("clipboard-links.json"));
    assert_eq!(links["settings"]["notice"], false);
    assert_eq!(links["links"][0]["id"], "example");
    let db = Connection::open(files.join("clipboard-history.db")).unwrap();
    let query = |sql| -> Value {
        let text: String = db.query_row(sql, [], |row| row.get(0)).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(query("SELECT value FROM meta WHERE key='settings'")["maxItems"], 81);
    assert_eq!(query("SELECT value FROM meta WHERE key='snippets'")[0]["text"], "two");
    assert_eq!(query("SELECT value FROM meta WHERE key='order'"), json!(["new", "old"]));
    let backup_meta: i64 = db.query_row(
        "SELECT count(*) FROM meta WHERE key IN ('backupSha256','backupHashes','backupSnippets','backupSince','backupOpenCount')",
        [],
        |row| row.get(0),
    ).unwrap();
    assert_eq!(backup_meta, 0);
    assert_eq!(query("SELECT body FROM items WHERE id='old'")["id"], "old");
    let new_fav = query("SELECT body FROM items WHERE id='new'");
    assert_eq!(new_fav["text"], "the whole text");
    assert!(new_fav.get("long").is_none());
    assert!(new_fav.get("html").is_none());
    assert_eq!(db.query_row("SELECT count(*) FROM items", [], |row| row.get::<_,i64>(0)).unwrap(), 2);
    assert_eq!(fs::read(original).unwrap(), before);
}

#[test]
fn damaged_or_changed_inputs_do_not_authorize_an_empty_restore() {
    let (old, data, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (old, data, copy) = (old.path(), data.path(), copy.path());
    assert!(stage(old, data, old).is_err());
    let initial = stage(old, data, copy).unwrap();
    fs::write(copy.join("backups").join(&initial.id).join("files/settings.json"), "{}").unwrap();
    assert!(initial.install(old, data, || panic!("damaged copy")).is_err());
    todos(data);
    let next = stage(old, data, copy).unwrap();
    database(data, TODOS, "UPDATE item SET data='{'");
    assert!(next.install(old, data, || panic!("stale copy")).is_err());
    assert!(stage(old, data, copy).is_err());
    assert!(!copy.join("backups/restore-pending.json").exists());
    assert!(!old.join("backups").exists());
}

#[test]
fn a_json_only_clipboard_gets_an_import_file_without_replacing_unmigrated_history() {
    let (old, data, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (old, data, copy) = (old.path(), data.path(), copy.path());
    let history = old.join("clipboard-history.json");
    fs::write(&history, r#"{"version":3,"items":[{"id":"keep"}]}"#).unwrap();
    fs::write(old.join("todos.json"), "{").unwrap();
    database(data, SNIPPETS, r#"
        CREATE TABLE kept(key TEXT,value TEXT);
        INSERT INTO kept VALUES('imported','1'),('p:mine','{"title":"A","text":"new"}');
    "#);
    let saved = stage(old, data, copy).unwrap();
    let manual = read(&saved.manual_clipboard().unwrap());
    assert_eq!(manual["app"], "fuyu-clipboard");
    assert_eq!(manual["snippets"][0]["text"], "new");
    assert_eq!(manual["items"], json!([]));
    let files = copy.join("backups").join(&saved.id).join("files");
    assert!(!files.join("clipboard-history.db").exists());
    assert!(!files.join("todos.json").exists());
    assert_eq!(read(&history)["items"][0]["id"], "keep");
}

#[test]
fn rollback_journal_trims_titles_validates_calendar_dates_ignores_done_active_and_keeps_notes_only_today() {
    let (old, data, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (old, data, copy) = (old.path(), data.path(), copy.path());
    database(data, TODOS, r#"
        CREATE TABLE meta(key TEXT,value TEXT);
        INSERT INTO meta VALUES('upgraded','1'),('today','2026-02-31');
        CREATE TABLE item(bucket INTEGER,day TEXT,ord INTEGER,data TEXT);
    "#);
    assert!(stage(old, data, copy).is_err());

    database(data, TODOS, r#"
        UPDATE meta SET value='2026-02-28' WHERE key='today';
        INSERT INTO item VALUES
            (0,'',0,'{"id":"done","title":"  finished  ","completed":true,"createdAt":1,"startedAt":900}'),
            (0,'',1,'{"id":"live","title":"working ","completed":false,"createdAt":2,"startedAt":500}');
    "#);
    let prepared = stage(old, data, copy).unwrap();
    let doc = read(&copy.join("backups").join(&prepared.id).join("files/todos.json"));
    assert_eq!(doc["todos"][0]["title"], "finished");
    assert_eq!(doc["todos"][1]["title"], "working");
    assert_eq!(doc["activeTodoId"], "live");

    let (old2, data2, copy2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (old2, data2, copy2) = (old2.path(), data2.path(), copy2.path());
    fs::write(old2.join("todos.json"), json!({
        "version": 2, "revision": 1, "date": "2026-12-20", "dailyNote": "",
        "todos": [], "scheduled": [], "archives": []
    }).to_string()).unwrap();
    database(data2, NOTES, r#"
        CREATE TABLE meta(key TEXT,value TEXT);
        INSERT INTO meta VALUES('upgraded','1');
        CREATE TABLE notes(id TEXT,body TEXT);
        INSERT INTO notes VALUES
            ('legacy-daily-2026-12-26','{"id":"legacy-daily-2026-12-26","content":"today diary","dailyDate":"2026-12-26","createdAt":1,"modifiedAt":2}'),
            ('legacy-archive-2026-12-25','{"id":"legacy-archive-2026-12-25","content":"past diary","dailyDate":"2026-12-25","createdAt":1,"modifiedAt":2}'),
            ('legacy-archive-2026-12-24','{"id":"legacy-archive-2026-12-24","title":"kept","content":"titled","dailyDate":"2026-12-24","createdAt":1,"modifiedAt":2}'),
            ('free','{"id":"free","content":"standalone","createdAt":3,"modifiedAt":4}');
        CREATE TABLE days(date TEXT,content TEXT);
        CREATE TABLE gone(id TEXT,at INTEGER);
    "#);
    let notes_only = stage(old2, data2, copy2).unwrap();
    assert_eq!(notes_only.contents.notes, Some(4));
    let doc2 = read(&copy2.join("backups").join(&notes_only.id).join("files/todos.json"));
    assert_eq!(doc2["date"], "2026-12-26");
    assert_eq!(doc2["dailyNote"], "today diary");
    assert_eq!(doc2["archives"].as_array().unwrap().len(), 2);
    let ids: Vec<&str> = doc2["notes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["legacy-daily-2026-12-26", "legacy-archive-2026-12-25", "legacy-archive-2026-12-24", "free"]);
}
