use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_capture::actions::{Action, FakeScreenshotActions, Picture, Place, Ran, Run, ScreenshotActionsV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, Now, TimerV1};
use fuyu_system_data::db::{Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Transaction, Value};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_image::{Error, Source};
use notes::Notes;
use notes::book::{MAX_CHARS, lock};
use serde_json::json;

const MANIFEST: &str = include_str!("../Cargo.toml");
const SHOT: &str = "C:/shots/a.png";

#[derive(Default)]
struct Door {
    inner: FakeDb,
    shut: AtomicBool,
}

impl Db for Door {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        if self.shut.load(Ordering::SeqCst) {
            return Box::pin(std::future::ready(Err(Failure::new(Failure::NOT_READY, "the disk said no"))));
        }
        self.inner.open(caller, request)
    }

    fn execute(&self, caller: Caller, request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        self.inner.execute(caller, request)
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        self.inner.transaction(caller, request)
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
    db: Arc<Door>,
    timer: Arc<FakeTimer>,
    image: Arc<FakeImage>,
    shots: Arc<FakeScreenshotActions>,
}

impl World {
    fn without_db(&self) -> Fake<Notes> {
        let fake = Fake::new()
            .manifest(MANIFEST)
            .serve::<TimerV1>(self.timer.clone())
            .serve::<FsV1>(Arc::new(FakeFs::default()))
            .serve::<ImageV1>(self.image.clone())
            .serve::<ScreenshotActionsV1>(self.shots.clone());
        self.timer.set_now(Now { unix_ms: i64::try_from(fake.now()).unwrap(), utc_offset_minutes: 480 });
        fake
    }

    fn fake(&self) -> Fake<Notes> {
        self.without_db().serve::<DbV1>(self.db.clone())
    }

    fn problems(&self) -> Vec<Option<String>> {
        self.shots.reports().into_iter().map(|ran| ran.problem).collect()
    }
}

fn run(number: u64) -> Run {
    Run {
        run: number,
        plugin: "@fuyu/notes".into(),
        action: "note".into(),
        place: Place::Card,
        picture: Picture { path: SHOT.into(), width: 20, height: 10, ..Picture::default() },
    }
}

fn press(fake: &mut Fake<Notes>, run: &Run) {
    assert_eq!(fake.emit(ScreenshotActionsV1::run(), run), 1);
}

fn contents(fake: &Fake<Notes>) -> Vec<String> {
    lock(&fake.plugin().book).notes.iter().map(|note| note.content.clone()).collect()
}

fn done(number: u64, message: &str) -> Ran {
    Ran { run: number, problem: None, message: message.into() }
}

#[test]
fn the_button_is_offered_at_every_start_in_the_language_of_the_user_and_when_asked_for() {
    let world = World::default();
    let mut fake = world.fake().start();
    let button = Action { id: "note".into(), title: "放进今日笔记".into(), icon: "notebook".into(), order: 30, ..Action::default() };
    assert_eq!(world.shots.actions(), std::slice::from_ref(&button));
    drop(world.fake().locale("en").start());
    assert_eq!(world.shots.actions(), [Action { title: "Add to today's note".into(), ..button.clone() }]);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    assert_eq!(world.shots.actions(), [button]);
}

#[test]
fn without_the_screenshot_plugin_the_notes_work_and_the_button_comes_later() {
    let world = World::default();
    world.shots.set_off(true);
    let mut fake = world.fake().start();
    assert!(world.shots.actions().is_empty());
    assert!(fake.texts(&Surface::page("main")).contains(&"新建笔记".to_owned()));
    world.shots.set_off(false);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    assert_eq!(world.shots.actions().len(), 1);
}

#[test]
fn a_shot_is_copied_into_todays_note_once() {
    let world = World::default();
    let mut fake = world.fake().start();
    press(&mut fake, &run(1));
    press(&mut fake, &run(1));
    let runs = world.image.runs();
    assert_eq!(runs.iter().map(|run| &run.source).collect::<Vec<_>>(), [&Source::Path(SHOT.into())]);
    let note = contents(&fake).remove(0);
    assert!(note.starts_with("![截图](<images/note-") && note.ends_with(".png>)") && !note.contains("shots"), "{note}");
    assert_eq!(world.shots.reports(), [done(1, "已放进今日笔记")]);
    press(&mut fake, &run(2));
    assert_eq!(contents(&fake)[0].lines().count(), 2);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    press(&mut fake, &run(1));
    assert_eq!(contents(&fake)[0].lines().count(), 3, "after a restart of the other side the numbers begin again");
}

#[test]
fn the_buttons_of_others_are_left_to_them() {
    let world = World::default();
    let mut fake = world.fake().start();
    press(&mut fake, &Run { plugin: "@someone/else".into(), ..run(1) });
    press(&mut fake, &Run { action: "todo".into(), ..run(1) });
    assert!(world.shots.reports().is_empty() && world.image.runs().is_empty());
    press(&mut fake, &run(1));
    assert_eq!(world.shots.reports(), [done(1, "已放进今日笔记")]);
}

#[test]
fn a_press_before_the_notes_are_read_waits_for_them() {
    let world = World::default();
    let mut fake = world.without_db().start();
    press(&mut fake, &run(1));
    assert!(world.shots.reports().is_empty() && world.image.runs().is_empty() && contents(&fake).is_empty());
    let open = fake.calls().iter().find(|call| call.service == "db/v1").map(|call| call.id).unwrap();
    fake.fail(open, Failure::NOT_READY, "the disk said no");
    assert_eq!(world.problems(), [Some("笔记文件现在读不出来，没放进去".to_owned())]);
    assert!(world.image.runs().is_empty());
}

#[test]
fn a_press_opens_a_file_that_was_shut_and_keeps_what_is_in_it() {
    let world = World::default();
    let day = json!({ "id": "daily-2027-01-15", "content": "茶", "createdAt": 1, "modifiedAt": 1, "dailyDate": "2027-01-15" });
    let row = vec![Value::Text("daily-2027-01-15".into()), Value::Text(day.to_string())];
    world.db.inner.answer(Page { columns: Vec::new(), rows: vec![row] });
    world.db.shut.store(true, Ordering::SeqCst);
    let mut fake = world.fake().start();
    world.db.shut.store(false, Ordering::SeqCst);
    press(&mut fake, &run(1));
    assert_eq!(world.shots.reports(), [done(1, "已放进今日笔记")]);
    let notes = contents(&fake);
    assert!(notes.len() == 1 && notes[0].starts_with("茶\n![截图](<"), "{notes:?}");
}

#[test]
fn what_went_wrong_is_said_in_the_language_of_the_user() {
    for (locale, failed, full) in [
        ("zh-CN", "图片没存上，没放进今日笔记", "今天的笔记写满了，没放进去"),
        ("en", "The picture could not be stored, so nothing was added", "Today's note is full, so nothing was added"),
    ] {
        let world = World::default();
        let mut fake = world.fake().locale(locale).start();
        world.image.set_failure(Some(Error::invalid("not a picture")));
        press(&mut fake, &run(1));
        assert!(contents(&fake).is_empty());
        world.image.set_failure(None);
        press(&mut fake, &run(2));
        let long = "字".repeat(MAX_CHARS - 5);
        lock(&fake.plugin().book).notes[0].content.clone_from(&long);
        press(&mut fake, &run(3));
        assert_eq!(world.problems(), [Some(failed.to_owned()), None, Some(full.to_owned())]);
        assert_eq!(contents(&fake), [long]);
    }
}
