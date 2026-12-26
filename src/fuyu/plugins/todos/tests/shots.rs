use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_capture::actions::{Action, FakeScreenshotActions, Picture, Place, Ran, Run, ScreenshotActionsV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_system_data::db::{Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Transaction};
use fuyu_system_data::fs::{FakeFs, FsV1};
use todos::item::MAX_NOTE;
use todos::shots::title_and_note;
use todos::{Todos, lock};

const MANIFEST: &str = include_str!("../Cargo.toml");
const CHAT: &str = "王经理 10:02\r\n麻烦今天下午把\tQ4  预算表发一下\n\n顺便核对华东区差旅明细";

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
    shots: Arc<FakeScreenshotActions>,
}

impl World {
    fn without_db(&self) -> Fake<Todos> {
        Fake::new()
            .manifest(MANIFEST)
            .serve::<FsV1>(Arc::new(FakeFs::default()))
            .serve::<ScreenshotActionsV1>(self.shots.clone())
    }

    fn fake(&self) -> Fake<Todos> {
        self.without_db().serve::<DbV1>(self.db.clone())
    }
}

fn run(number: u64, picture: Picture) -> Run {
    let picture = Picture { path: "C:/shots/a.png".into(), ..picture };
    Run { run: number, plugin: "@fuyu/todos".into(), action: "todo".into(), place: Place::Card, picture }
}

fn reading(text: &str) -> Picture {
    Picture { text: text.into(), app: "chat.exe".into(), title: "工作群".into(), ..Picture::default() }
}

fn press(fake: &mut Fake<Todos>, run: &Run) {
    assert_eq!(fake.emit(ScreenshotActionsV1::run(), run), 1);
}

fn made(fake: &Fake<Todos>) -> Vec<(String, String)> {
    lock(&fake.plugin().core).book.live.iter().map(|todo| (todo.title.clone(), todo.note.clone())).collect()
}

fn done(number: u64, message: &str) -> Ran {
    Ran { run: number, problem: None, message: message.into() }
}

fn failed(number: u64, problem: &str) -> Ran {
    Ran { run: number, problem: Some(problem.into()), message: String::new() }
}

#[test]
fn the_title_and_the_note_come_from_the_text() {
    let pair = |title: &str, note: &str| Some((title.to_owned(), note.to_owned()));
    assert_eq!(title_and_note(""), None);
    assert_eq!(title_and_note("   \n \u{a0} "), None);
    assert_eq!(title_and_note("下午三点提交季度报告"), pair("下午三点提交季度报告", ""));
    assert_eq!(title_and_note("王经理\n发预算表"), pair("王经理 · 发预算表", ""));
    let first = "王经理 10:02 · 麻烦今天下午把 Q4 预算表发一下";
    assert_eq!(title_and_note(CHAT), pair(first, &format!("{first} · 顺便核对华东区差旅明细")));
    let long = "这一行超过十四个字所以不当成发信人";
    assert_eq!(title_and_note(&format!("{long}\n第二行")), pair(long, &format!("{long} · 第二行")));
    let line = format!("紧急任务：{}", "核对合同条款并反馈法务修订意见".repeat(10));
    let (title, note) = title_and_note(&line).unwrap();
    assert!(title.chars().count() == 80 && title.ends_with('…') && line.starts_with(title.trim_end_matches('…')));
    assert_eq!(note, line);
    for letter in ["字", "😀"] {
        let (_, note) = title_and_note(&letter.repeat(MAX_NOTE * 2)).unwrap();
        assert!(note.ends_with('…') && (MAX_NOTE - 1..=MAX_NOTE).contains(&note.encode_utf16().count()));
    }
}

#[test]
fn the_button_is_offered_at_every_start_in_the_language_of_the_user_and_when_asked_for() {
    let world = World::default();
    let mut fake = world.fake().start();
    let button = Action {
        id: "todo".into(),
        title: "建成待办".into(),
        icon: "list-todo".into(),
        order: 31,
        reads_text: true,
        ..Action::default()
    };
    assert_eq!(world.shots.actions(), std::slice::from_ref(&button));
    drop(world.fake().locale("en").start());
    assert_eq!(world.shots.actions(), [Action { title: "Make a todo".into(), ..button.clone() }]);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    assert_eq!(world.shots.actions(), [button]);
}

#[test]
fn without_the_screenshot_plugin_the_todos_work_and_the_button_comes_later() {
    let world = World::default();
    world.shots.set_off(true);
    let mut fake = world.fake().start();
    fake.submit(&Surface::page("main"), "new", "买菜");
    assert_eq!(made(&fake).len(), 1);
    world.shots.set_off(false);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    assert_eq!(world.shots.actions().len(), 1);
}

#[test]
fn a_shot_becomes_one_todo_without_the_path_of_the_picture() {
    let world = World::default();
    let mut fake = world.fake().start();
    press(&mut fake, &run(1, reading(CHAT)));
    press(&mut fake, &run(1, reading(CHAT)));
    let todos = made(&fake);
    assert_eq!(todos.len(), 1);
    assert!(todos[0].0.starts_with("王经理 10:02 · ") && todos[0].1.ends_with("差旅明细") && !todos[0].1.contains("shots"));
    assert_eq!(world.shots.reports(), [done(1, "已建成待办")]);
    let saved = world.db.inner.ran().iter().any(|one| one.sql.starts_with("INSERT INTO item"));
    assert!(saved, "it is written to the file");
    fake.emit(ScreenshotActionsV1::wanted(), &());
    press(&mut fake, &run(1, reading("另一件")));
    assert_eq!(made(&fake)[0].0, "另一件", "after a restart of the other side the numbers begin again");
}

#[test]
fn without_text_the_title_says_where_or_when_it_was_taken() {
    let world = World::default();
    let mut fake = world.fake().start();
    let long = "很长的窗口标题".repeat(20);
    let from = |title: &str, app: &str| Picture { title: title.into(), app: app.into(), ..Picture::default() };
    for (number, picture) in [from("季度报告 - Word", "word.exe"), from(" ", "word.exe"), from("", ""), from(&long, "")].into_iter().zip(1..).map(|(picture, number)| (number, picture)) {
        press(&mut fake, &run(number, picture));
    }
    let mut titles: Vec<String> = made(&fake).into_iter().map(|(title, note)| title + &note).collect();
    titles.reverse();
    assert_eq!(titles[..3], ["截图: 季度报告 - Word", "截图: word.exe", "截图 16:00"]);
    assert!(titles[3].chars().count() == 80 && titles[3].ends_with('…'));
}

#[test]
fn the_buttons_of_others_are_left_to_them() {
    let world = World::default();
    let mut fake = world.fake().start();
    press(&mut fake, &Run { plugin: "@someone/else".into(), ..run(1, reading("一")) });
    press(&mut fake, &Run { action: "note".into(), ..run(1, reading("一")) });
    assert!(world.shots.reports().is_empty() && made(&fake).is_empty());
    press(&mut fake, &run(1, reading("一")));
    assert_eq!(world.shots.reports(), [done(1, "已建成待办")]);
}

#[test]
fn a_press_before_the_todos_are_read_waits_for_them() {
    for (locale, problem) in [
        ("zh-CN", "待办文件现在读不出来，没建成"),
        ("en", "The to-dos cannot be read right now, so none was made"),
    ] {
        let world = World::default();
        let mut fake = world.without_db().locale(locale).start();
        press(&mut fake, &run(1, reading("一")));
        assert!(world.shots.reports().is_empty() && made(&fake).is_empty());
        let open = fake.calls().iter().find(|call| call.service == "db/v1").map(|call| call.id).unwrap();
        fake.fail(open, Failure::NOT_READY, "the disk said no");
        assert_eq!(world.shots.reports(), [failed(1, problem)]);
        assert!(made(&fake).is_empty());
    }
}

#[test]
fn a_press_opens_a_file_that_was_shut_and_is_done_once() {
    let world = World::default();
    world.db.shut.store(true, Ordering::SeqCst);
    let mut fake = world.fake().start();
    world.db.shut.store(false, Ordering::SeqCst);
    press(&mut fake, &run(1, reading("一")));
    press(&mut fake, &run(1, reading("一")));
    assert_eq!(world.shots.reports(), [done(1, "已建成待办")]);
    assert_eq!(made(&fake), [("一".to_owned(), String::new())]);
}
