use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_contracts_ai::ai::AiV1;
use fuyu_contracts_ai::fake::FakeAi;
use fuyu_contracts_search::source::{FakeSources, SearchSourceV1};
use fuyu_contracts_sync::data::{FakeSyncData, SyncDataV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{Due, FakeTimer, TURN_BYTES, TimerV1};
use fuyu_system_data::db::{
    Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Statement, Transaction, Value,
};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use notes::Notes;
use notes::book::{Book, lock};
use notes::note::Note;
use notes::old::{self, Keys, Old, take};

const MANIFEST: &str = include_str!("../Cargo.toml");
const OLD: &str = include_str!("samples/old-todos.json");
const FILE: &str = "C:/old-home/todos.json";
const NOW: i64 = 1_800_000_000_000;

fn parse(text: &str, keys: &Keys) -> Option<Old> {
    let mut work = Box::pin(old::parse(text, keys, Arc::new(FakeTimer::default())));
    match work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(old) => old,
        Poll::Pending => panic!("the made-up timer answers at once"),
    }
}

#[derive(Default)]
struct Counting {
    inner: Arc<FakeDb>,
    largest: std::sync::atomic::AtomicUsize,
    most: std::sync::atomic::AtomicUsize,
}

impl Db for Counting {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        self.inner.open(caller, request)
    }

    fn execute(&self, caller: Caller, request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        self.inner.execute(caller, request)
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        let most = self.most.load(std::sync::atomic::Ordering::SeqCst);
        if most == 1 {
            return Box::pin(async { Err(Failure::new("disk-full", "no room")) });
        }
        self.most.store(most.saturating_sub(1), std::sync::atomic::Ordering::SeqCst);
        let size = serde_json::to_string(&request).map_or(0, |text| text.len());
        self.largest.fetch_max(size, std::sync::atomic::Ordering::SeqCst);
        self.inner.transaction(caller, request)
    }

    fn close(&self, caller: Caller, request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.close(caller, request)
    }

    fn query(&self, caller: Caller, request: Query, out: Out<Page>) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.query(caller, request, out)
    }
}

struct World {
    db: Arc<Counting>,
    fs: Arc<FakeFs>,
    legacy: Arc<FakeLegacy>,
}

impl World {
    fn new() -> Self {
        let legacy = Arc::new(FakeLegacy::default());
        legacy.set_home("C:\\old-home\\");
        Self { db: Arc::default(), fs: Arc::default(), legacy }
    }

    fn start(&self) -> Fake<Notes> {
        self.builder().serve::<DbV1>(self.db.clone()).start()
    }

    fn builder(&self) -> Fake<Notes> {
        Fake::<Notes>::new()
            .manifest(MANIFEST)
            .at(NOW.unsigned_abs())
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<ImageV1>(Arc::new(FakeImage::default()))
            .serve::<SearchSourceV1>(Arc::new(FakeSources::default()))
            .serve::<AiV1>(Arc::new(FakeAi::default()))
    }

    fn written(&self) -> Vec<Statement> {
        self.db.inner.ran().into_iter().filter(|one| one.sql.starts_with("INSERT")).collect()
    }

    fn marked(&self) -> bool {
        self.written().iter().any(|one| one.params.first() == Some(&Value::Text("upgraded".into())))
    }
}

fn page() -> Surface {
    Surface::page("main")
}

fn shows(fake: &mut Fake<Notes>, part: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text.contains(part))
}

fn held(fake: &Fake<Notes>, id: &str) -> Note {
    lock(&fake.plugin().book).find(id).cloned().unwrap_or_else(|| panic!("no note {id}"))
}

fn ids(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|note| note.id.as_str()).collect()
}

#[test]
fn old_notes_days_and_pictures_are_read_and_the_old_files_stay() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    world.fs.put("C:/old-shots/sample.png", b"picture".to_vec());
    let fake = world.start();
    let daily = held(&fake, "daily-2027-01-15");
    let folder = lock(&fake.plugin().book).image_folder();
    assert!(daily.content.contains(&format!("(<{folder}/old-sample.png>)")), "{}", daily.content);
    assert_eq!(daily.modified_at, 1_799_970_000_000);
    assert_eq!(daily.extra["deviceId"], "sample-device");
    let pinned = held(&fake, "sample-pinned");
    assert!(pinned.pinned && pinned.content.contains("(<D:/gone/missing.png>)"));
    assert_eq!(pinned.title.as_deref(), Some("常用 清单"));
    {
        let book = lock(&fake.plugin().book);
        assert_eq!(book.frozen["2027-01-14"], "示例：昨天归档时的笔记");
        assert_eq!(book.frozen["2027-01-12"], "示例：删掉过的笔记");
        assert_eq!(book.notes.len(), 3);
    }
    let copied = world.fs.file(&format!("data/test-plugin/{folder}/old-sample.png"));
    assert_eq!(copied.as_deref(), Some(&b"picture"[..]));
    assert_eq!(world.fs.file(FILE).as_deref(), Some(OLD.as_bytes()));
    assert_eq!(world.fs.file("C:/old-shots/sample.png").as_deref(), Some(&b"picture"[..]));
    let written = world.written();
    assert_eq!(written.last().and_then(|one| one.params.first()), Some(&Value::Text("upgraded".into())));
}

#[test]
fn once_marked_nothing_is_imported_again() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    let empty = Page { columns: Vec::new(), rows: Vec::new() };
    for _ in 0..3 {
        world.db.inner.answer(empty.clone());
    }
    let row = vec![Value::Text("upgraded".into()), Value::Text("1".into())];
    world.db.inner.answer(Page { columns: Vec::new(), rows: vec![row] });
    let fake = world.start();
    assert!(lock(&fake.plugin().book).notes.is_empty() && !world.marked());
    assert!(!fake.wants_afresh());
}

#[test]
fn a_second_pass_adds_nothing_and_what_was_written_here_stays() {
    let old = parse(OLD, &Keys::new()).unwrap();
    let mut book = Book::default();
    book.append_today("新版里写的", NOW);
    let mine = book.notes[0].clone();
    take(&mut book, old, NOW);
    assert_eq!(book.find(&mine.id), Some(&mine));
    let moved = book.find(&format!("old-{}", mine.id)).expect("the old text is kept beside it");
    assert!(moved.daily_date.is_none() && moved.content.contains("整理书架"));
    let count = book.notes.len();
    take(&mut book, parse(OLD, &Keys::new()).unwrap(), NOW);
    assert_eq!(book.notes.len(), count);
    book.delete("sample-pinned", NOW);
    take(&mut book, parse(OLD, &Keys::new()).unwrap(), NOW);
    assert!(book.find("sample-pinned").is_none());
}

#[test]
fn without_old_notes_the_daily_texts_become_notes_but_not_deleted_ones() {
    let mut file: serde_json::Value = serde_json::from_str(OLD).unwrap();
    file.as_object_mut().unwrap().remove("notes");
    let keys = Keys::from([("fuyu-todo-prefs".to_owned(), r#"{"noteTemplate":"开头模板"}"#.to_owned())]);
    let old = parse(&file.to_string(), &keys).unwrap();
    assert_eq!(ids(&old.notes), ["legacy-daily-2027-01-15", "legacy-archive-2027-01-14"]);
    assert_eq!(old.notes[1].created_at, 1_799_910_000_000);
    assert!(!old.days.contains_key("2027-01-13"));
    let mut seeded = keys.clone();
    seeded.insert("fuyu-notes-seeded-v1".to_owned(), "1".to_owned());
    assert_eq!(ids(&parse(&file.to_string(), &seeded).unwrap().notes), ["daily-2027-01-15"]);
}

#[test]
fn damaged_or_unknown_files_are_refused() {
    for text in [
        "{\"version\": 2,",
        "[]",
        r#"{"version":3,"date":"","dailyNote":"","archives":[]}"#,
        r#"{"version":2,"date":"soon","dailyNote":"","archives":[]}"#,
        r#"{"version":2,"date":"","dailyNote":"","archives":{}}"#,
        r#"{"version":2,"date":"","dailyNote":"","archives":[],"notes":"all"}"#,
        r#"{"version":2,"date":"","dailyNote":"","archives":[],"notes":[{"id":"a","content":7}]}"#,
    ] {
        assert!(parse(text, &Keys::new()).is_none(), "{text}");
    }
}

#[test]
fn a_damaged_file_marks_nothing_says_so_and_is_not_touched() {
    let world = World::new();
    world.fs.put(FILE, "{\"version\": 2,");
    world.fs.put("C:/old-home/todos.json.bak", OLD);
    let mut fake = world.start();
    assert!(!world.marked() && lock(&fake.plugin().book).notes.is_empty());
    assert!(shows(&mut fake, "旧版的笔记没读进来，旧文件没有动"));
    assert_eq!(world.fs.file(FILE).as_deref(), Some(&b"{\"version\": 2,"[..]));
}

#[test]
fn with_no_old_data_or_half_read_settings_nothing_is_marked() {
    let world = World::new();
    let mut fake = world.start();
    assert!(!world.marked() && !shows(&mut fake, "旧版"));
    world.fs.put("C:/old-home/todos.json.bak", OLD);
    world.legacy.set_incomplete(true);
    let fake = world.start();
    assert!(!world.marked() && lock(&fake.plugin().book).notes.is_empty());
    world.legacy.set_incomplete(false);
    let fake = world.start();
    assert!(world.marked() && !lock(&fake.plugin().book).notes.is_empty());
}

#[test]
fn the_old_template_and_day_start_become_settings_unless_chosen_here() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    world.legacy.put("fuyu-todo-prefs", r#"{"noteTemplate":"开头模板","dayStartHour":4,"sortBy":"priority"}"#);
    let fake = world.start();
    let told = world.legacy.carried();
    assert_eq!(told["noteTemplate"], serde_json::json!("开头模板"));
    assert_eq!(told["dayStartHour"], serde_json::json!(4));
    assert_eq!(told.len(), 2);
    let book = lock(&fake.plugin().book);
    assert_eq!((book.template.as_str(), book.clock.start_hour), ("开头模板", 4));
    drop(book);

    let world = World::new();
    world.fs.put(FILE, OLD);
    world.legacy.put("fuyu-todo-prefs", r#"{"noteTemplate":"开头模板","dayStartHour":9}"#);
    world.legacy.choose("noteTemplate");
    let fake = world.start();
    assert!(world.legacy.carried().is_empty());
    let book = lock(&fake.plugin().book);
    assert_eq!((book.template.as_str(), book.clock.start_hour), ("", 0));
}

#[test]
fn a_long_history_and_a_large_picture_go_in_pieces() {
    let world = World::new();
    let body = "长".repeat(50_000);
    let notes: Vec<_> = (0..40).map(|at| serde_json::json!({ "id": format!("n{at}"), "content": body })).collect();
    let mut file: serde_json::Value = serde_json::from_str(OLD).unwrap();
    file["notes"] = notes.into();
    file["dailyNote"] = "![大图](<C:\\old-shots\\large.png>)".into();
    let text = file.to_string();
    let picture: Vec<u8> = (0..3_000_000_u32).map(|at| (at % 251) as u8).collect();
    world.fs.put(FILE, text.as_str());
    world.fs.put("C:/old-shots/large.png", picture.clone());
    let fake = world.start();
    assert_eq!(lock(&fake.plugin().book).notes.len(), 41);
    let folder = lock(&fake.plugin().book).image_folder();
    assert_eq!(world.fs.file(&format!("data/test-plugin/{folder}/old-large.png")), Some(picture));
    assert!(world.marked());
    assert!(world.db.largest.load(std::sync::atomic::Ordering::SeqCst) < 2 << 20);
}

#[test]
fn thousands_of_old_notes_come_over_whole_a_little_at_a_time() {
    let body = "写了很多字的一篇。".repeat(160);
    for count in [1_000, 3_000] {
        let world = World::new();
        let notes: Vec<_> = (0..count).map(|at| serde_json::json!({ "id": format!("n{at}"), "content": format!("{at} {body}") })).collect();
        let mut file: serde_json::Value = serde_json::from_str(OLD).unwrap();
        file["notes"] = notes.into();
        file["tombstones"] = serde_json::json!([]);
        let text = file.to_string();
        assert!(text.len() > count * 4_300);
        world.fs.put(FILE, text.as_str());
        let mut fake = world.start();
        assert!(world.marked());
        assert!(world.db.largest.load(std::sync::atomic::Ordering::SeqCst) < 2 * TURN_BYTES);
        let mut kept: Vec<String> = world.written().into_iter().filter(|one| one.sql.contains("INTO notes")).filter_map(|one| match one.params.first() {
            Some(Value::Text(id)) if id.starts_with('n') => Some(id.clone()),
            _ => None,
        }).collect();
        let written = kept.len();
        kept.sort();
        kept.dedup();
        assert_eq!((written, kept.len()), (count, count));
        told(&mut fake);
        assert!(fake.wants_afresh());
    }
}

fn saves(fake: &mut Fake<Notes>) -> Vec<String> {
    loop {
        let asked = fake.calls().iter().find(|call| !call.body.to_string().contains("INSERT")).map(|call| (call.id, call.method.clone()));
        let Some((id, method)) = asked else {
            return fake.calls().iter().map(|call| call.body.to_string()).collect();
        };
        match method.as_str() {
            "open" => fake.reply(id, &Opened { db: 1, set_aside: None }),
            "transaction" => fake.reply(id, &Vec::<Changes>::new()),
            _ => fake.reply(id, &()),
        }
    }
}

#[test]
fn stopped_while_a_batch_is_being_written_the_import_is_not_called_finished() {
    let world = World::new();
    let body = "长".repeat(50_000);
    let mut file: serde_json::Value = serde_json::from_str(OLD).unwrap();
    file["notes"] = (0..3).map(|at| serde_json::json!({ "id": format!("n{at}"), "content": body })).collect::<Vec<_>>().into();
    world.fs.put(FILE, file.to_string().as_str());
    let mut fake = world.builder().serve::<SyncDataV1>(Arc::new(FakeSyncData::default())).start();
    assert_eq!(saves(&mut fake).len(), 1);
    let stop = fake.begin_stop();
    let asked = saves(&mut fake);
    assert_eq!(asked.len(), 2);
    assert!(!asked.iter().any(|one| one.contains("upgraded")));
    assert!(fake.take_stopped(stop).is_none());
    let write = fake.calls().iter().find(|call| call.during == Some(stop) && call.method == "transaction").unwrap().id;
    fake.reply(write, &Vec::<Changes>::new());
    assert!(fake.take_stopped(stop).is_some());
}

fn told(fake: &mut Fake<Notes>) {
    fake.emit(TimerV1::due(), &Due { id: "told".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false });
}

#[test]
fn it_starts_afresh_only_once_the_old_notes_are_saved_and_told() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    let mut fake = world.start();
    assert!(world.marked() && !fake.wants_afresh());
    told(&mut fake);
    assert!(fake.wants_afresh());
    let world = World::new();
    world.fs.put(FILE, r#"{"version":2,"date":"","dailyNote":"","todos":[],"notes":[],"archives":[]}"#);
    let mut fake = world.start();
    told(&mut fake);
    assert!(world.marked() && !fake.wants_afresh());
}

#[test]
fn an_import_cut_short_is_finished_next_time_with_nothing_lost_or_doubled() {
    let body = "长".repeat(50_000);
    let notes: Vec<_> = (0..40).map(|at| serde_json::json!({ "id": format!("n{at}"), "content": body })).collect();
    let mut file: serde_json::Value = serde_json::from_str(OLD).unwrap();
    file["notes"] = notes.into();
    let world = World::new();
    world.db.most.store(4, std::sync::atomic::Ordering::SeqCst);
    world.fs.put(FILE, file.to_string().as_str());
    let mut fake = world.start();
    told(&mut fake);
    assert!(!world.marked() && !fake.wants_afresh());
    let held: Vec<Vec<Value>> =
        world.written().into_iter().filter(|one| one.sql.contains("INTO notes")).map(|one| one.params).collect();
    assert!(!held.is_empty() && held.len() < 40, "{}", held.len());
    let world = World::new();
    world.db.inner.answer(Page { columns: Vec::new(), rows: held });
    world.fs.put(FILE, file.to_string().as_str());
    let mut fake = world.start();
    told(&mut fake);
    assert!(world.marked() && fake.wants_afresh());
    let mut ids: Vec<String> = lock(&fake.plugin().book).notes.iter().map(|note| note.id.clone()).collect();
    ids.sort();
    ids.retain(|id| id.starts_with('n') || id.starts_with("old-"));
    let mut wanted: Vec<String> = (0..40).map(|at| format!("n{at}")).collect();
    wanted.sort();
    assert_eq!(ids, wanted);
}
