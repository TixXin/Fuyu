use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use clipboard_history::book::lock;
use clipboard_history::{History, LIST};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_system_data::db::{
    Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Statement, Transaction, Value,
};
use fuyu_system_base::timer::{TURN_BYTES, retry_after};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::{Value as Json, json};

#[allow(dead_code)]
mod support;
use support::*;

const OLD: &str = include_str!("samples/old-items.json");
const DATABASE: &str = "C:/old-home/clipboard-history.db";
const FILE: &str = "C:/old-home/clipboard-history.json";

fn legacy() -> Arc<FakeLegacy> {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home("C:\\old-home");
    legacy
}

fn page_of(cells: impl IntoIterator<Item = String>) -> Page {
    let rows = cells.into_iter().map(|cell| vec![Value::Text(cell)]).collect();
    Page { columns: vec!["value".to_owned()], rows }
}

fn old_items() -> Vec<Json> {
    let mut items: Vec<Json> = serde_json::from_str(OLD).unwrap();
    for (id, hash, name) in [("1780000000000-eeeeeeeeeeee", "eeee", "e"), ("1779000000000-ffffffffffff", "ffff", "gone")] {
        let at: i64 = id[..13].parse().unwrap();
        items.push(json!({
            "id": id, "kind": "image", "hash": hash, "createdAt": at, "copiedAt": at, "preview": "10 x 10",
            "text": null, "fileImage": null,
            "image": {
                "width": 10, "height": 10, "byteSize": 7, "thumbnailDataUrl": null,
                "originalPath": format!("C:\\old-home\\clipboard-images\\{name}.png"),
                "thumbnailPath": format!("C:\\old-home\\clipboard-images\\{name}-thumb.png"),
            },
        }));
    }
    items.push(json!({
        "id": "1778000000000-999999999999", "kind": "text", "hash": "9999", "createdAt": 1_778_000_000_000_i64,
        "copiedAt": 1_778_000_000_000_i64, "preview": "sk-***", "text": "sample-masked-value", "masked": true,
    }));
    items
}

fn with_database(world: &World, held: &[Json], schema: &str, items: &[Json]) {
    world.fs.put(DATABASE, b"sqlite".to_vec());
    world.db.answer(page_of(held.iter().map(Json::to_string)));
    world.db.answer(page_of([]));
    world.db.answer(page_of([schema.to_owned()]));
    world.db.answer(page_of(items.iter().map(Json::to_string)));
}

fn start(world: &World, legacy: Arc<FakeLegacy>) -> Fake<History> {
    world.fake().setting("maxItems", 500).serve::<LegacyV1>(legacy).start()
}

fn inserted(world: &World) -> Vec<Statement> {
    world.db.ran().into_iter().filter(|one| one.sql.starts_with("INSERT OR REPLACE")).collect()
}

fn marked(world: &World) -> bool {
    inserted(world).iter().any(|one| one.params == [Value::Text("upgraded".to_owned())])
}

fn shows(fake: &mut Fake<History>, part: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text.contains(part))
}

#[test]
fn the_old_database_is_read_pictures_move_over_and_private_entries_stay_behind() {
    let world = World::new();
    world.fs.put("C:/old-home/clipboard-images/e.png", b"picture".to_vec());
    world.fs.put("C:/old-home/clipboard-images/e-thumb.png", b"thumb".to_vec());
    with_database(&world, &[], "1", &old_items());
    let mut fake = start(&world, legacy());
    assert_eq!(titles(&mut fake), ["old favorite", "old rich", "report.pdf", "图片 10×10", "图片 10×10", "sk-***"]);
    assert!(format!("{:?}", fake.rows(&page(), LIST, 0, 60)).contains("图片丢了"));
    let stored = world.stored();
    assert!(stored.contains("\"originalPath\":\"images/e.png\"") && stored.contains("images/e-thumb.png"), "{stored}");
    assert!(stored.contains("<b>old rich</b>") && stored.contains("kept as written"));
    assert!(!stored.contains("old private words") && !stored.contains("fileImage"));
    assert_eq!(world.fs.file("data/test-plugin/images/e.png").as_deref(), Some(&b"picture"[..]));
    assert_eq!(world.fs.file("data/test-plugin/images/e-thumb.png").as_deref(), Some(&b"thumb"[..]));
    assert_eq!(world.fs.file("C:/old-home/clipboard-images/e.png").as_deref(), Some(&b"picture"[..]));
    assert_eq!(world.fs.file(DATABASE).as_deref(), Some(&b"sqlite"[..]));
    assert!(fake.wants_afresh());
    assert_eq!(inserted(&world).last().map(|one| one.params.clone()), Some(vec![Value::Text("upgraded".to_owned())]));
}

#[test]
fn entries_already_here_are_not_doubled_and_secrets_stay_out_when_they_are_not_recorded() {
    let world = World::new();
    let held = json!({
        "id": "1800000000000-aaaaaaaaaaaa", "kind": "text", "hash": "aaaa", "createdAt": 1_800_000_000_000_i64,
        "copiedAt": 1_800_000_000_000_i64, "preview": "old favorite", "text": "old favorite",
    });
    with_database(&world, &[held], "1", &old_items());
    let mut fake = world.fake().setting("maxItems", 500).setting("secrets", "skip").serve::<LegacyV1>(legacy()).start();
    let listed = titles(&mut fake);
    assert_eq!(listed.iter().filter(|title| *title == "old favorite").count(), 1);
    assert!(!listed.contains(&"sk-***".to_owned()) && !world.stored().contains("sample-masked-value"));
    assert!(ids(&mut fake).contains(&"1800000000000-aaaaaaaaaaaa".to_owned()));
}

#[test]
fn without_a_database_the_json_file_is_read() {
    let world = World::new();
    let file = json!({ "version": 3, "settings": {}, "items": old_items() }).to_string();
    world.fs.put(FILE, file.as_str());
    let mut fake = start(&world, legacy());
    assert_eq!(titles(&mut fake), ["old favorite", "old rich", "report.pdf", "图片 10×10", "图片 10×10", "sk-***"]);
    assert!(marked(&world));
    assert_eq!(world.fs.file(FILE).as_deref(), Some(file.as_bytes()));
}

#[test]
fn once_marked_nothing_is_read_again() {
    let world = World::new();
    world.fs.put(FILE, json!({ "version": 3, "items": old_items() }).to_string().as_str());
    world.db.answer(page_of([]));
    world.db.answer(page_of(["upgraded".to_owned()]));
    let mut fake = start(&world, legacy());
    assert!(titles(&mut fake).is_empty() && !marked(&world));
}

#[test]
fn an_unknown_or_damaged_history_marks_nothing_and_says_so() {
    for (schema, bodies) in [("2", "{}"), ("1", "{broken")] {
        let world = World::new();
        world.fs.put(DATABASE, b"sqlite".to_vec());
        for cells in [vec![], vec![], vec![schema.to_owned()], vec![bodies.to_owned()]] {
            world.db.answer(page_of(cells));
        }
        let mut fake = start(&world, legacy());
        assert!(shows(&mut fake, "旧版的剪贴板历史没读进来") && !marked(&world), "{schema} {bodies}");
    }
    for file in [r#"{"version":4,"items":[]}"#, r#"{"version":3}"#, "[1"] {
        let world = World::new();
        world.fs.put(FILE, file);
        let mut fake = start(&world, legacy());
        assert!(shows(&mut fake, "旧版的剪贴板历史没读进来") && !marked(&world), "{file}");
        assert_eq!(world.fs.file(FILE).as_deref(), Some(file.as_bytes()));
    }
}

#[test]
fn with_nothing_old_the_plugin_says_nothing() {
    let world = World::new();
    let mut fake = start(&world, legacy());
    assert!(!marked(&world) && !shows(&mut fake, "旧版"));
    let world = World::new();
    let mut fake = start(&world, Arc::default());
    assert!(!marked(&world) && !shows(&mut fake, "旧版"));
}

#[test]
fn old_settings_are_carried_and_already_count_for_this_import() {
    let world = World::new();
    let items: Vec<Json> = (0..40)
        .map(|at| json!({ "id": format!("n{at}"), "kind": "text", "hash": format!("h{at}"), "copiedAt": at, "text": format!("entry {at}"), "preview": format!("entry {at}") }))
        .collect();
    let settings = json!({
        "enabled": false, "captureImages": true, "maxItems": 9000, "retentionDays": 14, "secretExpiryMinutes": 0,
        "maxTextKb": 8000, "copyCardSeconds": 7, "secrets": "skip", "excludedApps": ["keepass.exe", 3],
        "popupLayout": "compact", "openIn": "island", "popupPosition": "cursor", "winV": true, "skipSensitive": false,
    });
    world.fs.put(FILE, json!({ "version": 3, "settings": settings, "items": items }).to_string().as_str());
    let old = legacy();
    let mut fake = world.fake().serve::<LegacyV1>(old.clone()).start();
    let told = serde_json::to_value(old.carried()).unwrap();
    let expected = json!({
        "enabled": false, "captureImages": true, "maxItems": 500, "retentionDays": 30, "secretExpiryMinutes": 0,
        "maxTextKb": 0, "copyCardSeconds": 8, "secrets": "skip", "excludedApps": ["keepass.exe"], "openIn": "main", "popupPosition": "pointer",
    });
    assert_eq!(told, expected);
    assert_eq!(ids(&mut fake).len(), 40);
    assert!(marked(&world));
}

#[test]
fn settings_in_the_old_database_are_carried_too_and_a_chosen_one_stays() {
    let world = World::new();
    with_database(&world, &[], "1", &old_items());
    world.db.answer(page_of([json!({ "maxItems": 100, "autoPaste": false }).to_string()]));
    let old = legacy();
    old.choose("autoPaste");
    let _fake = world.fake().serve::<LegacyV1>(old.clone()).start();
    assert_eq!(serde_json::to_value(old.carried()).unwrap(), json!({ "maxItems": 100 }));
    assert!(marked(&world));
}

#[derive(Default)]
struct Counting {
    inner: Arc<FakeDb>,
    largest: AtomicUsize,
    most: AtomicUsize,
    batches: AtomicUsize,
}

impl Db for Counting {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        self.inner.open(caller, request)
    }

    fn execute(&self, caller: Caller, request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        self.inner.execute(caller, request)
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        let most = self.most.load(Ordering::SeqCst);
        if most == 1 {
            return Box::pin(async { Err(Failure::new("disk-full", "no room")) });
        }
        self.most.store(most.saturating_sub(1), Ordering::SeqCst);
        let size = serde_json::to_string(&request).map_or(0, |text| text.len());
        self.largest.fetch_max(size, Ordering::SeqCst);
        self.batches.fetch_add(1, Ordering::SeqCst);
        self.inner.transaction(caller, request)
    }

    fn close(&self, caller: Caller, request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.close(caller, request)
    }

    fn query(&self, caller: Caller, request: Query, out: Out<Page>) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.query(caller, request, out)
    }
}

#[test]
fn five_hundred_old_entries_survive_the_next_copy_even_without_old_settings() {
    let mut world = World::new();
    let items: Vec<Json> = (1..=500)
        .map(|at| json!({ "id": format!("n{at}"), "kind": "text", "hash": format!("h{at}"), "copiedAt": at, "text": format!("entry {at}"), "preview": format!("entry {at}") }))
        .collect();
    world.fs.put(FILE, json!({ "version": 3, "items": items }).to_string().as_str());
    let old = legacy();
    let mut fake = world.fake().serve::<LegacyV1>(old.clone()).start();
    assert_eq!(serde_json::to_value(old.carried()).unwrap(), json!({ "maxItems": 500 }));
    world.text(&mut fake, "copied afterwards");
    let listed: Vec<String> = (0..11).flat_map(|n| fake.rows(&page(), LIST, n * 50, n * 50 + 50)).map(|row| row.id).collect();
    assert_eq!(listed.len(), 501, "{}", listed.len());
    assert!((1..=500).all(|at| listed.contains(&format!("n{at}"))));
    assert!(world.stored().contains("room:500:501"));
}

#[test]
fn the_room_made_for_old_entries_is_kept_until_the_limit_is_changed() {
    for (set, left) in [(30, 31), (10, 10)] {
        let world = World::new();
        let held: Vec<Json> = (1..=31)
            .map(|at| json!({ "id": format!("n{at}"), "kind": "text", "hash": format!("h{at}"), "copiedAt": at, "text": "words", "preview": "words" }))
            .collect();
        world.db.answer(page_of(held.iter().map(Json::to_string)));
        world.db.answer(page_of(["upgraded".to_owned(), "room:30:31".to_owned()]));
        let mut fake = world.fake().setting("maxItems", set).start();
        assert_eq!(ids(&mut fake).len(), left, "{set}");
    }
}

#[test]
fn a_long_history_is_saved_in_pieces() {
    let world = World::new();
    let db = Arc::new(Counting::default());
    let body = "word ".repeat(100_000);
    let items: Vec<Json> = (0..12)
        .map(|at| json!({ "id": format!("n{at}"), "kind": "text", "hash": format!("h{at}"), "copiedAt": at, "text": body }))
        .collect();
    world.fs.put(FILE, json!({ "version": 3, "items": items }).to_string().as_str());
    let _fake = world.fake().setting("maxItems", 500).serve::<DbV1>(db.clone()).serve::<LegacyV1>(legacy()).start();
    let largest = db.largest.load(Ordering::SeqCst);
    assert!(largest > 0 && largest < 2 << 20, "{largest}");
    assert!(db.inner.ran().iter().any(|one| one.params == [Value::Text("upgraded".to_owned())]));
}

#[test]
fn a_thousand_long_entries_come_over_whole_a_little_at_a_time() {
    let body = "复制过的一段话。".repeat(180);
    let items: Vec<Json> = (0..1_000)
        .map(|at| json!({ "id": format!("n{at}"), "kind": "text", "hash": format!("h{at}"), "copiedAt": at, "favorite": at < 500, "text": format!("{at} {body}") }))
        .collect();
    let bodies: Vec<String> = items.iter().map(Json::to_string).collect();
    let bytes: usize = bodies.iter().map(String::len).sum();
    assert!(bytes > 4_300_000);
    let world = World::new();
    let db = Arc::new(Counting::default());
    world.fs.put(DATABASE, b"sqlite".to_vec());
    for answer in [Vec::new(), Vec::new(), vec!["1".to_owned()], bodies] {
        db.inner.answer(page_of(answer));
    }
    let fake = world.fake().setting("maxItems", 500).serve::<DbV1>(db.clone()).serve::<LegacyV1>(legacy()).start();
    assert_eq!(lock(&fake.plugin().book).items.len(), 1_000);
    assert!(db.largest.load(Ordering::SeqCst) < 2 * TURN_BYTES);
    assert!(db.batches.load(Ordering::SeqCst) > bytes / TURN_BYTES);
    let ran = db.inner.ran();
    let written = ran.iter().filter(|one| one.sql.contains("INTO items")).count();
    let marks = ran.iter().rposition(|one| one.params == [Value::Text("upgraded".to_owned())]);
    let last = ran.iter().rposition(|one| one.sql.contains("INTO items"));
    assert!(written == 1_000 && marks > last && fake.wants_afresh());
}

#[test]
fn a_disk_that_stays_full_is_tried_less_and_less_often_and_the_page_says_so() {
    let mut world = World::new();
    let db = Arc::new(Counting::default());
    let mut fake = world.fake().serve::<DbV1>(db.clone()).start();
    db.most.store(1, Ordering::SeqCst);
    world.text(&mut fake, "kept in memory");
    for tries in 1..=9 {
        assert_eq!((fake.plugin().failures, world.timer.set_for("save")), (tries, Some(retry_after(tries))));
        ring(&mut fake, "save");
    }
    fake.hide(&page());
    fake.show(&page());
    assert!(shows(&mut fake, "历史还没存上"));
    let kept = |db: &Counting| db.inner.ran().iter().filter(|one| one.sql.contains("INTO items")).count();
    assert_eq!(kept(&db), 0);
    db.most.store(0, Ordering::SeqCst);
    fake.click(&page(), "再试一次");
    assert!(!shows(&mut fake, "历史还没存上") && kept(&db) == 1);
    db.most.store(1, Ordering::SeqCst);
    world.text(&mut fake, "copied before it stopped");
    db.most.store(0, Ordering::SeqCst);
    fake.stop();
    assert_eq!(kept(&db), 2);
}

#[test]
fn an_import_cut_short_is_finished_next_time_with_nothing_lost_or_doubled() {
    let body = "word ".repeat(700);
    let items: Vec<Json> = (0..480)
        .map(|at| json!({ "id": format!("n{at}"), "kind": "text", "hash": format!("h{at}"), "copiedAt": at, "text": format!("{at}"), "note": body }))
        .collect();
    let file = json!({ "version": 3, "items": items }).to_string();
    let begin = |db: &Arc<Counting>| {
        let world = World::new();
        world.fs.put(FILE, file.as_str());
        world.fake().setting("maxItems", 500).serve::<DbV1>(db.clone()).serve::<LegacyV1>(legacy()).start()
    };
    let bodies = |db: &Counting| -> Vec<Vec<Value>> {
        let ran = db.inner.ran().into_iter().filter(|one| one.sql.contains("INTO items"));
        ran.map(|one| vec![one.params[3].clone()]).collect()
    };
    let is_marked = |db: &Counting| db.inner.ran().iter().any(|one| one.params == [Value::Text("upgraded".to_owned())]);
    let db = Arc::new(Counting::default());
    db.most.store(3, Ordering::SeqCst);
    let fake = begin(&db);
    let held = bodies(&db);
    assert!(!is_marked(&db) && !fake.wants_afresh() && !held.is_empty() && held.len() < 480, "{}", held.len());
    let db = Arc::new(Counting::default());
    db.inner.answer(Page { columns: Vec::new(), rows: held });
    let fake = begin(&db);
    assert!(is_marked(&db) && fake.wants_afresh());
    let mut there: Vec<String> = lock(&fake.plugin().book).items.iter().map(|item| item.id.clone()).collect();
    there.sort();
    let mut wanted: Vec<String> = (0..480).map(|at| format!("n{at}")).collect();
    wanted.sort();
    assert_eq!(there, wanted);
}

#[test]
fn nothing_brought_over_is_no_reason_to_start_afresh() {
    let world = World::new();
    world.fs.put(FILE, json!({ "version": 3, "items": [] }).to_string().as_str());
    let fake = start(&world, legacy());
    assert!(marked(&world) && !fake.wants_afresh());
}
