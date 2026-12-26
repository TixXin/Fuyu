mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use file_shelf::{COUNT, FileShelf, LIST};
use fuyu_contracts_clipboard::shelf::State;
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Failure, Row};
use fuyu_system_base::timer::TURN_BYTES;
use fuyu_system_data::fs::{Contents, FakeFs, Fs, FsV1, Listing, Put, Read, Remove, Rename, Stat, Status};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use serde_json::{Value, json};

use support::{START, World, all_rows, drop_in, id_of, page, titles};

const OLD_HOME: &str = "C:\\old-fuyu\\";
const OLD_FILE: &str = "C:/old-fuyu/file-shelf.json";
const OLD_BAK: &str = "C:/old-fuyu/file-shelf.json.bak";

fn row_of(fake: &mut Fake<FileShelf>, title: &str) -> Row {
    all_rows(fake)
        .into_iter()
        .find(|row| row.title.iter().map(|s| s.text.as_str()).collect::<String>() == title)
        .unwrap_or_else(|| panic!("no row {title}"))
}

#[test]
fn imports_old_list_and_settings_once_without_touching_old_files() {
    let files = [
        "C:/docs/a.pdf",
        "C:/docs/b.txt",
        "C:/docs/folder",
        "C:/old-fuyu/screenshots/kept/shot1.png",
    ];
    let world = World::default();
    world.fs.put("C:/docs/a.pdf", "123456");
    world.fs.put("C:/docs/b.txt", "123");
    world.fs.put("C:/docs/folder/child.txt", "x");
    world.fs.put("C:/old-fuyu/screenshots/kept/shot1.png", "png");

    let raw_old = r#"{
        "items": [
            {"id": "193f-1", "path": "C:\\docs\\a.pdf", "name": "年度报告", "isDir": false, "size": 10, "addedAt": 2000, "pinned": true},
            {"id": "193f-2", "path": "C:\\old-fuyu\\screenshots\\kept\\shot1.png", "name": "shot1.png", "isDir": false, "size": 3, "addedAt": 3000, "pinned": false},
            {"id": "193f-3", "path": "C:\\docs\\b.txt", "name": "b.txt", "isDir": false, "size": 3, "addedAt": 3000, "pinned": false},
            {"id": "193f-4", "path": "C:\\docs\\folder", "name": "资料夹", "isDir": true, "size": 0, "addedAt": 1000, "pinned": false},
            {"id": "193f-5", "path": "C:\\docs\\gone-pinned.txt", "name": "钉住的旧文件", "isDir": false, "size": 8, "addedAt": 1500, "pinned": true},
            {"id": "193f-6", "path": "C:\\docs\\gone-unpinned.txt", "name": "gone-unpinned.txt", "isDir": false, "size": 8, "addedAt": 1500, "pinned": false},
            {"id": "", "path": "C:\\docs\\bad.txt", "name": "bad.txt"},
            {"id": "bad2", "path": "relative.txt", "name": "relative.txt"}
        ]
    }"#;
    world.fs.put(OLD_FILE, raw_old);
    world.legacy.set_home(OLD_HOME);
    world.legacy.put("fuyu-file-shelf-layout", "grid");
    world.legacy.put(
        "fuyu-settings",
        r#"{"shelfEnabled":true,"shelfExpandOnDrop":false,"shelfDoubleClick":"reveal","shelfShowCount":false,"shelfAutoCleanupDays":7,"shelfRemoveAfterDragOut":false,"shelfRemoveMissing":true,"shelfMaxItems":150}"#,
    );

    let mut fake = world.fake().at(5_000).start();
    assert!(fake.plugin().imported);
    assert!(fake.plugin().grid);
    assert!(fake.wants_afresh());
    assert!(fake.trail(COUNT).is_none());

    let carried = world.legacy.carried();
    assert_eq!(carried.get("showCount"), Some(&json!(false)));
    assert_eq!(carried.get("autoCleanupDays"), Some(&json!(7)));
    assert_eq!(carried.get("removeAfterDragOut"), Some(&json!(false)));
    assert_eq!(carried.get("removeMissing"), Some(&json!(true)));
    assert_eq!(carried.get("maxItems"), Some(&json!(150)));
    assert!(!carried.contains_key("shelfEnabled"));
    assert!(!carried.contains_key("shelfExpandOnDrop"));
    assert!(!carried.contains_key("shelfDoubleClick"));

    fake.show(&page());
    assert_eq!(
        titles(&mut fake),
        ["年度报告", "钉住的旧文件", "shot1.png", "b.txt", "资料夹"]
    );
    let missing_pinned = row_of(&mut fake, "钉住的旧文件");
    assert_eq!(missing_pinned.title[0].tone, Tone::Dim);
    let items = fake.plugin().shelf.lock().items.clone();
    assert_eq!(items[0].added_ms, 2000);
    assert_eq!(items[0].label, "年度报告");
    assert_eq!(items[2].label, "", "unchanged basename leaves label empty");
    assert!(items[4].folder);

    assert_eq!(world.fs.file(OLD_FILE).as_deref(), Some(raw_old.as_bytes()));
    for path in files {
        assert!(world.fs.file(path).is_some() || path.ends_with("folder"));
    }

    let id = id_of(&fake, "b.txt");
    fake.pick_row(&page(), LIST, &[&id], "拿掉（不删文件）");
    let saved = fake.stop();

    let mut restarted = world.fake().at(6_000).state(saved).start();
    assert!(!restarted.wants_afresh());
    restarted.show(&page());
    assert_eq!(
        titles(&mut restarted),
        ["年度报告", "钉住的旧文件", "shot1.png", "资料夹"]
    );
}

#[test]
fn does_not_overwrite_existing_items_user_layout_or_chosen_settings() {
    let world = World::with(&["C:/docs/same.txt", "C:/docs/old-only.txt", "C:/docs/new-only.txt"]);
    world.fs.put(
        OLD_FILE,
        r#"{"items":[
            {"id":"1","path":"c:\\DOCS\\same.txt","name":"旧名字","addedAt":100,"pinned":false},
            {"id":"2","path":"C:\\docs\\old-only.txt","name":"旧独有","addedAt":50,"pinned":false}
        ]}"#,
    );
    world.legacy.set_home(OLD_HOME);
    world.legacy.put("fuyu-file-shelf-layout", "grid");
    world.legacy.put("fuyu-settings", r#"{"shelfMaxItems":5,"shelfAutoCleanupDays":99}"#);
    world.legacy.choose("maxItems");

    let mut fake = world
        .without_fs()
        .serve::<FsV1>(world.fs.clone())
        .setting("maxItems", 40)
        .state(json!({
            "grid": false,
            "layout_chosen": true,
            "shelf": {
                "items": [
                    {"id": "f0", "path": "C:/docs/same.txt", "label": "新名字", "addedMs": 500, "pinned": true},
                    {"id": "f1", "path": "C:/docs/new-only.txt", "addedMs": 400, "pinned": false}
                ],
                "next": 2
            }
        }))
        .start();

    assert!(fake.plugin().imported);
    assert!(!fake.plugin().grid);
    assert!(world.legacy.carried().is_empty());
    assert_eq!(fake.plugin().shelf.lock().rules.max, 40);

    fake.show(&page());
    assert_eq!(titles(&mut fake), ["新名字", "new-only.txt", "旧独有"]);
}

#[test]
fn delayed_import_after_user_edits_merges_without_overwriting_layout_or_new_entries() {
    let world = World::with(&["C:/new.txt", "C:/old.txt"]);
    world.fs.put(
        OLD_FILE,
        r#"{"items":[{"id":"1","path":"C:/old.txt","name":"old.txt","addedAt":10,"pinned":false}]}"#,
    );
    let mut fake = Fake::<FileShelf>::new()
        .manifest(support::MANIFEST)
        .at(START)
        .serve::<FsV1>(world.fs.clone())
        .serve::<fuyu_system_base::timer::TimerV1>(world.timer.clone())
        .start();

    fake.show(&page());
    drop_in(&mut fake, &["C:/new.txt"]);
    fake.click(&page(), "改成网格");
    fake.click(&page(), "改成列表");
    assert!(fake.plugin().layout_chosen && !fake.plugin().grid);

    let settings_id = fake.calls().iter().find(|c| c.service == "legacy/v1" && c.method == "settings").unwrap().id;
    fake.reply(
        settings_id,
        &json!({
            "values": { "fuyu-file-shelf-layout": "grid" },
            "complete": true
        }),
    );
    let home_id = fake.calls().iter().find(|c| c.service == "legacy/v1" && c.method == "home").unwrap().id;
    fake.reply(home_id, &json!({ "path": OLD_HOME }));

    assert!(fake.plugin().imported);
    assert!(!fake.plugin().grid);
    assert_eq!(titles(&mut fake), ["new.txt", "old.txt"]);
}

struct FlakyFs {
    inner: Arc<FakeFs>,
    fail_reads: AtomicBool,
}

impl Fs for FlakyFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        if self.fail_reads.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("io", "disk busy")) });
        }
        self.inner.read(caller, request)
    }
    fn write(&self, c: Caller, r: Put) -> BoxFuture<'_, Result<(), Failure>> { self.inner.write(c, r) }
    fn edit(&self, c: Caller, r: fuyu_system_data::fs::Edit) -> BoxFuture<'_, Result<(), Failure>> { self.inner.edit(c, r) }
    fn undo(&self, c: Caller, r: fuyu_system_data::fs::At) -> BoxFuture<'_, Result<bool, Failure>> { self.inner.undo(c, r) }
    fn append(&self, c: Caller, r: Put) -> BoxFuture<'_, Result<(), Failure>> { self.inner.append(c, r) }
    fn list(&self, c: Caller, r: fuyu_system_data::fs::At) -> BoxFuture<'_, Result<Listing, Failure>> { self.inner.list(c, r) }
    fn stat(&self, c: Caller, r: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> { self.inner.stat(c, r) }
    fn create_dir(&self, c: Caller, r: fuyu_system_data::fs::At) -> BoxFuture<'_, Result<(), Failure>> { self.inner.create_dir(c, r) }
    fn rename(&self, c: Caller, r: Rename) -> BoxFuture<'_, Result<(), Failure>> { self.inner.rename(c, r) }
    fn remove(&self, c: Caller, r: Remove) -> BoxFuture<'_, Result<(), Failure>> { self.inner.remove(c, r) }
    fn trash(&self, c: Caller, r: fuyu_system_data::fs::At) -> BoxFuture<'_, Result<(), Failure>> { self.inner.trash(c, r) }
    fn known_dirs(&self, c: Caller, r: ()) -> BoxFuture<'_, Result<fuyu_system_data::fs::KnownDirs, Failure>> { self.inner.known_dirs(c, r) }
}

struct FlakyLegacy {
    inner: FakeLegacy,
    fail_adopt: AtomicBool,
}

impl Legacy for FlakyLegacy {
    fn home(&self, c: Caller, p: ()) -> BoxFuture<'_, Result<Home, Failure>> { self.inner.home(c, p) }
    fn settings(&self, c: Caller, w: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> { self.inner.settings(c, w) }
    fn adopt_secrets(&self, c: Caller, p: ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> { self.inner.adopt_secrets(c, p) }
    fn adopt_settings(&self, c: Caller, v: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        if self.fail_adopt.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("busy", "closing")) });
        }
        self.inner.adopt_settings(c, v)
    }
}

#[test]
fn retries_when_settings_are_incomplete_or_reading_or_adopting_fails() {
    let world = World::with(&["C:/a.txt"]);
    world.fs.put(
        OLD_FILE,
        r#"{"items":[{"id":"1","path":"C:/a.txt","name":"a.txt","addedAt":1,"pinned":false}]}"#,
    );
    let flaky_fs = Arc::new(FlakyFs { inner: world.fs.clone(), fail_reads: AtomicBool::new(false) });
    let flaky_legacy = Arc::new(FlakyLegacy { inner: FakeLegacy::default(), fail_adopt: AtomicBool::new(false) });
    flaky_legacy.inner.set_home(OLD_HOME);
    flaky_legacy.inner.put("fuyu-settings", r#"{"shelfMaxItems":12}"#);

    flaky_legacy.inner.set_incomplete(true);
    let fake = world.without_fs().serve::<FsV1>(flaky_fs.clone()).serve::<LegacyV1>(flaky_legacy.clone()).start();
    assert!(!fake.plugin().imported && fake.plugin().shelf.lock().items.is_empty());

    flaky_legacy.inner.set_incomplete(false);
    flaky_fs.fail_reads.store(true, Ordering::SeqCst);
    let fake = world.without_fs().serve::<FsV1>(flaky_fs.clone()).serve::<LegacyV1>(flaky_legacy.clone()).start();
    assert!(!fake.plugin().imported && fake.plugin().shelf.lock().items.is_empty());

    flaky_fs.fail_reads.store(false, Ordering::SeqCst);
    flaky_legacy.fail_adopt.store(true, Ordering::SeqCst);
    let fake = world.without_fs().serve::<FsV1>(flaky_fs.clone()).serve::<LegacyV1>(flaky_legacy.clone()).start();
    assert!(!fake.plugin().imported && fake.plugin().shelf.lock().items.is_empty());

    flaky_legacy.fail_adopt.store(false, Ordering::SeqCst);
    let mut fake = world.without_fs().serve::<FsV1>(flaky_fs).serve::<LegacyV1>(flaky_legacy.clone()).start();
    assert!(fake.plugin().imported);
    assert_eq!(flaky_legacy.inner.carried().get("maxItems"), Some(&json!(20)));
    fake.show(&page());
    assert_eq!(titles(&mut fake), ["a.txt"]);
}

#[test]
fn damaged_file_falls_back_to_backup_or_leaves_shelf_usable_and_clean_machine_marks_imported() {
    let clean = World::default();
    let clean_fake = clean.fake().start();
    assert!(clean_fake.plugin().imported);
    assert!(!clean_fake.wants_afresh());

    let rescue = World::with(&["C:/from-bak.txt"]);
    rescue.legacy.set_home(OLD_HOME);
    rescue.fs.put(OLD_FILE, "{broken");
    rescue.fs.put(
        OLD_BAK,
        r#"{"items":[{"id":"b1","path":"C:/from-bak.txt","name":"备份恢复","addedAt":9,"pinned":false}]}"#,
    );
    let mut rescued = rescue.fake().start();
    assert!(rescued.plugin().imported);
    rescued.show(&page());
    assert_eq!(titles(&mut rescued), ["备份恢复"]);

    for bad in ["{not json", r#"{"version":2,"items":[]}"#, r#"{"items":"wrong"}"#] {
        let broken = World::with(&["C:/fresh.txt"]);
        broken.legacy.set_home(OLD_HOME);
        broken.fs.put(OLD_FILE, bad);
        let mut fake = broken.fake().start();
        assert!(!fake.plugin().imported, "{bad}");
        assert_eq!(broken.fs.file(OLD_FILE).as_deref(), Some(bad.as_bytes()));
        fake.show(&page());
        drop_in(&mut fake, &["C:/fresh.txt"]);
        assert_eq!(titles(&mut fake), ["fresh.txt"]);
    }
}

#[test]
fn a_five_thousand_item_old_list_is_read_in_chunks_paced_and_trimmed_by_imported_cap() {
    let world = World::default();
    world.legacy.set_home(OLD_HOME);
    world.legacy.put(
        "fuyu-settings",
        r#"{"shelfMaxItems":140,"shelfRemoveMissing":false}"#,
    );
    let mut entries = Vec::with_capacity(5_000);
    for at in 0..5_000 {
        let path = format!(
            "C:/archive/project_alpha_backup_2026/department_records/folder_{at:04}/quarterly_report_document_with_a_realistic_long_name_{at:04}.txt"
        );
        if at < 10 {
            world.fs.put(&path, "ok");
        }
        let added = 10_000 - i64::from(at);
        entries.push(format!(
            r#"{{"id":"old-{at}","path":"{path}","name":"doc-{at}","isDir":false,"size":2,"addedAt":{added},"pinned":false}}"#
        ));
    }
    let big_json = format!(r#"{{"items":[{}]}}"#, entries.join(","));
    assert!(big_json.len() > 1 << 20);
    world.fs.put(OLD_FILE, big_json.as_bytes());

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert!(fake.wants_afresh());
    assert!(world.timer.waits().len() >= big_json.len() / TURN_BYTES);

    let shelf = fake.plugin().shelf.lock();
    assert_eq!(shelf.items.len(), 140);
    assert_eq!(shelf.items[0].label, "doc-0");
    assert_eq!(shelf.items[0].state, State::Present);
    assert_eq!(shelf.items[15].state, State::Missing);
}

#[test]
fn an_old_picture_on_a_mounted_share_gets_no_small_picture() {
    let world = World::with(&["/Volumes/photos/far.png", "/Users/me/near.png"]);
    world.fs.on_network("/Volumes/photos");
    world.fs.put(
        OLD_FILE,
        r#"{"items": [
            {"id": "a", "path": "/Volumes/photos/far.png", "name": "far.png", "isDir": false, "size": 3, "addedAt": 3000, "pinned": false},
            {"id": "b", "path": "/Users/me/near.png", "name": "near.png", "isDir": false, "size": 3, "addedAt": 2000, "pinned": false}
        ]}"#,
    );
    world.legacy.set_home(OLD_HOME);
    let mut fake = world.fake().at(5_000).start();
    assert_eq!(titles(&mut fake), ["far.png", "near.png"]);
    fake.show(&page());
    assert_eq!(world.image.thumbnails().len(), 1, "only the one on this computer is read");
}
