use fuyu_contracts_sync::data::{Asked as Wanted, Entry, FakeSyncData, NOTES, Since, SyncDataV1, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_ai::ai::AiV1;
use fuyu_contracts_ai::fake::FakeAi;
use fuyu_contracts_planner::notes::NotesV1;
use fuyu_contracts_search::source::{Asked, FakeSources, Look, Run, SearchSourceV1};
use fuyu_plugin::api::{BoxFuture, Caller, Contract, Failure, Inbound, Out, raw};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1, retry_after};
use fuyu_system_data::db::{
    Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Transaction, Value,
};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, Info, ImageV1};
use notes::book::lock;
use notes::note::Note;
use notes::Notes;
use serde_json::{Value as Json, json};

const MANIFEST: &str = include_str!("../Cargo.toml");
const OLD: &str = include_str!("samples/old-notes.json");
const D: &str = "2027-01-15";

#[derive(Default)]
struct Flaky {
    inner: Arc<FakeDb>,
    shut: AtomicBool,
    full: AtomicBool,
}

fn refused<T: Send + 'static>() -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(std::future::ready(Err(Failure::new(Failure::NOT_READY, "the disk said no"))))
}

impl Db for Flaky {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        if self.shut.load(Ordering::SeqCst) { refused() } else { self.inner.open(caller, request) }
    }

    fn execute(&self, caller: Caller, request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        self.inner.execute(caller, request)
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        let schema = request.statements.first().is_some_and(|one| one.sql.starts_with("CREATE"));
        if self.full.load(Ordering::SeqCst) && !schema { refused() } else { self.inner.transaction(caller, request) }
    }

    fn close(&self, caller: Caller, request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.close(caller, request)
    }

    fn query(&self, caller: Caller, request: Query, out: Out<Page>) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.query(caller, request, out)
    }
}

#[derive(Default)]
struct World {
    db: Arc<Flaky>,
    timer: Arc<FakeTimer>,
    fs: Arc<FakeFs>,
    image: Arc<FakeImage>,
    search: Arc<FakeSources>,
    ai: Arc<FakeAi>,
    sync: Arc<FakeSyncData>,
}

impl World {
    fn builder(&self) -> Fake<Notes> {
        Fake::new()
            .manifest(MANIFEST)
            .serve::<DbV1>(self.db.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<SearchSourceV1>(self.search.clone())
            .serve::<AiV1>(self.ai.clone())
            .serve::<SyncDataV1>(self.sync.clone())
    }

    fn start(&self) -> Fake<Notes> {
        self.builder().start()
    }

    fn call(&self, fake: &mut Fake<Notes>, method: &str, body: Json) {
        let now = i64::try_from(fake.now()).unwrap();
        self.timer.set_now(Now { unix_ms: now, utc_offset_minutes: 480 });
        fake.send(Inbound::Call {
            id: 9_000,
            service: NotesV1::NAME.to_owned(),
            method: method.to_owned(),
            body: raw(&body).unwrap(),
            caller: vec!["@someone/else".to_owned()],
        });
    }

    fn written(&self) -> Vec<String> {
        let ran = self.db.inner.ran();
        ran.iter().filter(|one| one.sql.starts_with("INSERT OR REPLACE INTO notes")).filter_map(|one| {
            match one.params.get(1) {
                Some(Value::Text(body)) => Some(body.clone()),
                _ => None,
            }
        }).collect()
    }
}

fn page() -> Surface {
    Surface::page("main")
}

fn contents(fake: &Fake<Notes>) -> Vec<String> {
    lock(&fake.plugin().book).notes.iter().map(|note| note.content.clone()).collect()
}

fn body_key(fake: &Fake<Notes>) -> String {
    let id = fake.plugin().open.as_ref().expect("an editor is open").id.clone();
    let seen = lock(&fake.plugin().book).revision(&id);
    format!("body-{id}-{seen}")
}

fn type_body(fake: &mut Fake<Notes>, text: &str) {
    let key = body_key(fake);
    fake.type_into(&page(), &key, text);
}

fn due(fake: &mut Fake<Notes>, id: &str) {
    let at = i64::try_from(fake.now()).unwrap();
    let due = Due { id: id.to_owned(), seq: 1, due_ms: at, fired_ms: at, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
}

#[test]
fn both_languages_have_the_same_words() {
    assert_texts(Notes::TEXT);
}

#[test]
fn opening_today_writes_nothing_until_something_is_typed() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "今天的笔记");
    fake.click(&page(), "返回笔记列表");
    assert!(world.written().is_empty());
    fake.click(&page(), "今天的笔记");
    type_body(&mut fake, "买牛奶");
    assert_eq!(world.written().len(), 1);
    assert!(world.written()[0].contains("\"dailyDate\":\"2027-01-15\""));
    let timers = world.timer.set_ids();
    assert!(timers.contains(&"day".to_owned()) && timers.contains(&"told".to_owned()));
    due(&mut fake, "told");
    assert!(lock(&fake.plugin().book).told.is_empty());
}

#[test]
fn a_new_note_left_blank_is_not_kept_and_a_title_is_tidied() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    type_body(&mut fake, "   ");
    fake.click(&page(), "返回笔记列表");
    assert!(contents(&fake).is_empty());
    fake.click(&page(), "新建笔记");
    let id = fake.plugin().open.as_ref().unwrap().id.clone();
    fake.type_into(&page(), &format!("title-{id}-0"), "  周末   计划 ");
    fake.hide(&page());
    assert!(fake.plugin().open.is_some(), "a note with a title stays open");
    fake.show(&page());
    fake.click(&page(), "返回笔记列表");
    assert_eq!(lock(&fake.plugin().book).notes[0].title.as_deref(), Some("周末 计划"));
    assert!(fake.row_texts(&page(), "notes", 0, 1).contains(&"周末 计划".to_owned()));
}

#[test]
fn a_deleted_note_can_be_undone_and_its_picture_goes_when_the_undo_does() {
    let world = World::default();
    let mut fake = world.start();
    world.fs.put("data/test-plugin/images/a.png", b"picture".to_vec());
    fake.click(&page(), "新建笔记");
    type_body(&mut fake, "![shot](<images/a.png>)");
    let id = fake.plugin().open.as_ref().unwrap().id.clone();
    let toast = format!("removed-{id}");
    fake.click(&page(), "删除笔记");
    assert!(contents(&fake).is_empty());
    fake.undo(&page(), &toast);
    assert_eq!(contents(&fake).len(), 1);
    assert!(world.fs.trashed().is_empty());
    fake.tap(&page(), &id);
    fake.click(&page(), "删除笔记");
    fake.expire(&page(), &toast);
    assert_eq!(world.fs.trashed(), ["data/test-plugin/images/a.png"]);
}

#[test]
fn a_picture_the_note_just_deleted_still_shows_is_not_thrown_away() {
    let world = World::default();
    let mut fake = world.start();
    world.fs.put("data/test-plugin/images/a.png", b"picture".to_vec());
    for text in ["one ![shot](<images/a.png>)", "two ![shot](<images/a.png>)"] {
        fake.click(&page(), "新建笔记");
        type_body(&mut fake, text);
        fake.click(&page(), "返回笔记列表");
    }
    let ids: Vec<String> = lock(&fake.plugin().book).notes.iter().map(|note| note.id.clone()).collect();
    for id in &ids {
        fake.tap(&page(), id);
        fake.click(&page(), "删除笔记");
    }
    assert!(world.fs.trashed().is_empty());
    fake.expire(&page(), &format!("removed-{}", ids[1]));
    assert_eq!(world.fs.trashed(), ["data/test-plugin/images/a.png"]);
}

#[test]
fn another_program_appends_without_undoing_what_is_being_typed() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "今天的笔记");
    type_body(&mut fake, "typed");
    let old_key = body_key(&fake);
    world.call(&mut fake, "set", json!({ "append": "added" }));
    assert_eq!(contents(&fake), ["typed\nadded"]);
    assert_ne!(body_key(&fake), old_key, "the box is drawn again with the new text");
    world.call(&mut fake, "set", json!({ "note": "x", "append": "y" }));
    assert_eq!(contents(&fake), ["typed\nadded"]);
    world.call(&mut fake, "set", json!({ "note": "replaced" }));
    assert_eq!(contents(&fake), ["replaced"]);
}

#[test]
fn a_picture_is_copied_in_and_a_large_one_changes_nothing() {
    let world = World::default();
    let mut fake = world.start();
    world.image.set_info(Info { size: 26 * 1024 * 1024, ..Info::default() });
    world.call(&mut fake, "attach", json!({ "path": "C:/shots/a.jpg", "label": "截图" }));
    assert!(contents(&fake).is_empty() && world.image.runs().is_empty());
    world.image.set_info(Info { size: 1024, ..Info::default() });
    world.call(&mut fake, "attach", json!({ "path": "a.jpg", "label": "截图" }));
    assert!(contents(&fake).is_empty());
    world.call(&mut fake, "attach", json!({ "path": "C:/shots/a.jpg", "label": "截图" }));
    assert_eq!(world.image.runs().len(), 1);
    let note = contents(&fake).remove(0);
    assert!(note.starts_with("![截图](<images/note-") && note.ends_with(".png>)"), "{note}");
    fake.click(&page(), "今天的笔记");
    let shown = body_key(&fake);
    fake.click(&page(), "移除这张图片");
    assert_ne!(body_key(&fake), shown, "the box is drawn again without the picture");
    assert!(contents(&fake).iter().all(String::is_empty));
}

#[test]
fn a_new_day_is_armed_again_and_the_editor_moves_on_to_it() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "今天的笔记");
    fake.pass(9 * 3_600_000);
    due(&mut fake, "day");
    assert_eq!(fake.plugin().open.as_ref().unwrap().daily.as_deref(), Some("2027-01-16"));
    assert!(world.timer.set_ids().contains(&"day".to_owned()));
}

#[test]
fn another_time_zone_changes_the_day_at_once() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "今天的笔记");
    type_body(&mut fake, "written at home");
    fake.click(&page(), "返回笔记列表");
    let now = Now { unix_ms: i64::try_from(fake.now()).unwrap(), utc_offset_minutes: 960 };
    assert_eq!(fake.emit(TimerV1::clock(), &now), 1);
    assert_eq!(lock(&fake.plugin().book).day_note(D, now.unix_ms).note, "written at home");
    assert!(lock(&fake.plugin().book).day_note(D, now.unix_ms).archived);
}

#[test]
fn the_template_and_the_hour_a_day_starts_come_from_the_settings() {
    let world = World::default();
    let mut fake = world.builder().setting("noteTemplate", "## 今天").setting("dayStartHour", 6).utc_offset(-180).start();
    fake.click(&page(), "今天的笔记");
    assert_eq!(fake.plugin().open.as_ref().unwrap().daily.as_deref(), Some("2027-01-14"));
    let key = body_key(&fake);
    fake.type_into(&page(), &key, "## 今天");
    assert!(world.written().is_empty(), "the template alone is nothing");
}

#[test]
fn a_change_that_could_not_be_written_is_written_later() {
    let world = World::default();
    let mut fake = world.start();
    world.db.full.store(true, Ordering::SeqCst);
    fake.click(&page(), "今天的笔记");
    type_body(&mut fake, "kept");
    assert!(world.written().is_empty());
    assert!(fake.texts(&page()).iter().any(|text| text.starts_with("改动还没存上")));
    assert!(world.timer.set_ids().contains(&"retry".to_owned()));
    world.db.full.store(false, Ordering::SeqCst);
    due(&mut fake, "retry");
    assert!(world.written().last().unwrap().contains("kept"));
    assert!(!fake.texts(&page()).iter().any(|text| text.starts_with("改动还没存上")));
}

#[test]
fn a_disk_that_stays_full_is_tried_less_and_less_often() {
    let world = World::default();
    let mut fake = world.start();
    world.db.full.store(true, Ordering::SeqCst);
    fake.click(&page(), "今天的笔记");
    type_body(&mut fake, "kept");
    for tries in 1..=9 {
        assert_eq!(world.timer.set_for("retry"), Some(retry_after(tries)), "{tries}");
        due(&mut fake, "retry");
    }
    world.db.full.store(false, Ordering::SeqCst);
    fake.click(&page(), "再试一次");
    assert!(world.written().last().unwrap().contains("kept"));
    assert!(!fake.texts(&page()).contains(&"再试一次".to_owned()));
}

#[test]
fn what_could_not_be_written_yet_is_written_when_the_plugin_stops() {
    let world = World::default();
    let mut fake = world.start();
    world.db.full.store(true, Ordering::SeqCst);
    fake.click(&page(), "今天的笔记");
    type_body(&mut fake, "kept");
    assert!(world.written().is_empty());
    world.db.full.store(false, Ordering::SeqCst);
    fake.stop();
    assert!(world.written().last().unwrap().contains("kept"));
}

#[test]
fn a_file_that_cannot_be_opened_is_neither_written_nor_edited() {
    let world = World::default();
    world.db.shut.store(true, Ordering::SeqCst);
    let mut fake = world.start();
    assert!(fake.texts(&page()).iter().any(|text| text.starts_with("读不出笔记文件")));
    fake.command("today");
    world.call(&mut fake, "set", json!({ "append": "lost?" }));
    assert!(fake.plugin().open.is_none() && world.db.inner.ran().is_empty());
    world.db.shut.store(false, Ordering::SeqCst);
    due(&mut fake, "retry");
    assert!(fake.texts(&page()).contains(&"新建笔记".to_owned()));
}

fn texts(rows: Vec<(&str, String)>) -> Page {
    let rows = rows.into_iter().map(|(key, value)| vec![Value::Text(key.to_owned()), Value::Text(value)]).collect();
    Page { columns: Vec::new(), rows }
}

#[test]
fn notes_in_the_old_shape_are_read_back_with_what_they_carried() {
    let old: Vec<Json> = serde_json::from_str(OLD).unwrap();
    let world = World::default();
    let stored = old.iter().map(|note| (note["id"].as_str().unwrap(), note.to_string())).collect();
    world.db.inner.answer(texts(stored));
    let mut fake = world.start();
    let notes: Vec<Note> = lock(&fake.plugin().book).notes.clone();
    assert_eq!(notes.len(), 2);
    assert_eq!(serde_json::to_value(&notes[0]).unwrap(), old[0]);
    assert_eq!(serde_json::to_value(&notes[1]).unwrap(), old[1]);
    assert_eq!(fake.row_texts(&page(), "notes", 0, 1).iter().find(|text| *text == "常用清单").map(String::as_str), Some("常用清单"));
    assert_eq!(lock(&fake.plugin().book).frozen.get("2027-01-14").map(String::is_empty), Some(false));
    assert!(world.db.inner.ran().iter().any(|one| one.sql.starts_with("INSERT OR REPLACE INTO days")));
}

fn found(world: &World) -> Vec<String> {
    world.search.items("notes").into_iter().map(|item| item.title).collect()
}

#[test]
fn notes_are_handed_to_the_search_and_kept_up_to_date() {
    let world = World::default();
    let mut fake = world.start();
    assert_eq!(world.search.sources()[0].id, "notes");
    assert!(world.search.sources()[0].asks.is_none() && found(&world).is_empty());
    assert_eq!(fake.emit(SearchSourceV1::asked(), &Asked::Look(Look::default())), 0);
    fake.click(&page(), "新建笔记");
    type_body(&mut fake, "周末计划\n去公园![图](<images/a.png>)");
    assert!(found(&world).is_empty(), "nothing is sent while typing");
    due(&mut fake, "told");
    let item = world.search.items("notes").remove(0);
    assert_eq!((item.title.as_str(), item.subtitle.as_str()), ("周末计划", "去公园"));
    assert_eq!(item.words, ["周末计划 去公园"]);
    fake.click(&page(), "删除笔记");
    due(&mut fake, "told");
    assert!(found(&world).is_empty());
    fake.click(&page(), "今天的笔记");
    type_body(&mut fake, "开会");
    due(&mut fake, "told");
    assert_eq!(world.search.items("notes")[0].words[0], D);
    world.search.forget();
    assert_eq!(fake.emit(SearchSourceV1::wanted(), &()), 1);
    assert_eq!(found(&world), ["开会"]);
}

#[test]
fn picking_a_result_opens_that_note() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    type_body(&mut fake, "kept");
    let id = fake.plugin().open.as_ref().unwrap().id.clone();
    fake.click(&page(), "返回笔记列表");
    let run = Run { run: 7, plugin: "@fuyu/notes".to_owned(), source: "notes".to_owned(), item: id.clone(), ..Run::default() };
    assert_eq!(fake.emit(SearchSourceV1::run(), &run), 1);
    assert_eq!(fake.plugin().open.as_ref().map(|open| open.id.as_str()), Some(id.as_str()));
    assert_eq!(world.search.ran().last().map(|ran| (ran.run, ran.page.as_str())), Some((7, "main")));
    fake.emit(SearchSourceV1::run(), &Run { run: 8, item: "no-such-note".to_owned(), ..run });
    assert_eq!(world.search.ran().last().and_then(|ran| ran.problem.clone()).as_deref(), Some("这篇笔记已经删了"));
}

#[test]
fn a_title_can_be_asked_for_once_there_is_text() {
    let world = World::default();
    let mut fake = world.start();
    fake.click(&page(), "新建笔记");
    type_body(&mut fake, "![图](<images/a.png>)");
    assert!(!fake.texts(&page()).iter().any(|text| text.contains("生成标题")));
    type_body(&mut fake, "周末去公园野餐");
    fake.click(&page(), "用 AI 生成标题");
    assert!(fake.texts(&page()).iter().any(|text| text.starts_with("请先在")));
    world.ai.answer(&["「# 写作风格与 ", "AI 交互。」\n多余解释"]);
    fake.click(&page(), "用 AI 生成标题");
    assert_eq!(lock(&fake.plugin().book).notes[0].title.as_deref(), Some("写作风格与 AI 交互"));
    assert_eq!(world.ai.asked().last().map(|ask| ask.messages[0].text.as_str()), Some("周末去公园野餐"));
}

#[test]
fn the_note_of_today_goes_to_sync_and_what_it_writes_back_is_kept() {
    let world = World::default();
    let mut fake = world.start();
    let at = i64::try_from(fake.now()).unwrap();
    world.timer.set_now(Now { unix_ms: at, utc_offset_minutes: 480 });
    assert!(world.sync.offers().iter().any(|offer| offer.store == NOTES));
    let ask = |number| Wanted::Changes(Since { ask: number, store: NOTES.to_owned(), since: 0 });

    fake.emit(SyncDataV1::asked(), &ask(1));
    let first = world.sync.pages().pop().unwrap().entries.remove(0);
    assert!(first.value.get("text").is_none());

    let value = serde_json::json!({ "text": "from the other one" });
    let entry = Entry { id: first.id.clone(), value, ..Entry::default() };
    let write = Write { ask: 2, store: NOTES.to_owned(), entries: vec![entry] };
    fake.emit(SyncDataV1::asked(), &Wanted::Write(write));
    assert_eq!(contents(&fake), ["from the other one"]);

    fake.emit(SyncDataV1::asked(), &ask(3));
    let kept = world.sync.pages().pop().unwrap().entries.remove(0);
    assert_eq!(kept.value["text"], "from the other one");
}
