use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use fuyu_contracts_planner::holidays::{FakeHolidays, HolidaysV1};
use fuyu_contracts_planner::notes::{Ask, Attach, Daily, Days, FakeNotes, Notes, NotesV1, Range as NoteRange, Write};
use fuyu_contracts_planner::todos::Add;
use fuyu_plugin::api::{BoxFuture, Caller, Out, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, BadgeKind, Clock, Node, Row, Tone};
use fuyu_plugin::{Failure, Point, Surface};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_data::db::{Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Statement, Transaction, Value};
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, Status,
};
use todos::book::Book;
use todos::repeat::Marks;
use todos::serve::add;
use todos::settings::Rules;
use todos::{Act, Core, Todos};

const CARGO: &str = include_str!("../Cargo.toml");
const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const NOW: u64 = 1_800_000_000_000;
const TODAY: &str = "2027-01-15";

fn page() -> Surface {
    Surface::new(Point::IslandPage, "main")
}

#[derive(Default)]
struct Kept {
    items: BTreeMap<String, (i64, String, i64, String)>,
    meta: BTreeMap<String, String>,
}

impl Kept {
    fn apply(&mut self, statement: &Statement) {
        let text = |at: usize| match statement.params.get(at) {
            Some(Value::Text(text)) => text.clone(),
            _ => String::new(),
        };
        let number = |at: usize| match statement.params.get(at) {
            Some(Value::Integer(number)) => *number,
            _ => 0,
        };
        if statement.sql.starts_with("INSERT INTO item") {
            self.items.insert(text(0), (number(1), text(2), number(3), text(4)));
        } else if statement.sql.contains("AND day = ?1") {
            self.items.retain(|_, item| item.1 != text(0));
        } else if statement.sql.starts_with("DELETE FROM item") {
            self.items.remove(&text(0));
        } else if statement.sql.starts_with("INSERT INTO meta") {
            self.meta.insert(text(0), text(1));
        }
    }

    fn pages(&self) -> [Page; 2] {
        let mut items: Vec<_> = self.items.values().cloned().collect();
        items.sort_by(|left, right| (left.0, &left.1, left.2).cmp(&(right.0, &right.1, right.2)));
        let items = items
            .into_iter()
            .map(|(bucket, day, _, data)| vec![Value::Integer(bucket), Value::Text(day), Value::Text(data)])
            .collect();
        let meta = self.meta.iter().map(|(key, value)| vec![Value::Text(key.clone()), Value::Text(value.clone())]).collect();
        [Page { columns: Vec::new(), rows: items }, Page { columns: Vec::new(), rows: meta }]
    }
}

struct World {
    kept: Kept,
    db: Arc<FakeDb>,
    fs: Arc<FakeFs>,
    notes: Arc<FakeNotes>,
    holidays: Arc<FakeHolidays>,
    settings: Vec<(&'static str, serde_json::Value)>,
}

impl World {
    fn new() -> Self {
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs { home: Some("C:/Users/test".into()), ..KnownDirs::default() });
        let notes = Arc::new(FakeNotes::default());
        notes.set_today(TODAY);
        Self {
            kept: Kept::default(),
            db: Arc::default(),
            fs,
            notes,
            holidays: Arc::default(),
            settings: vec![("carryOverIncompleteTodos", true.into())],
        }
    }

    fn absorb(&mut self) {
        for statement in self.db.ran() {
            self.kept.apply(&statement);
        }
        self.db = Arc::default();
    }

    fn fake(&mut self, at: u64) -> Fake<Todos> {
        self.absorb();
        for page in self.kept.pages() {
            self.db.answer(page);
        }
        let mut fake = Fake::<Todos>::new()
            .manifest(CARGO)
            .at(at)
            .serve::<DbV1>(self.db.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<NotesV1>(self.notes.clone())
            .serve::<HolidaysV1>(self.holidays.clone());
        for (key, value) in &self.settings {
            fake = fake.setting(key, value.clone());
        }
        fake
    }

    fn start(&mut self, at: u64) -> Fake<Todos> {
        self.fake(at).start()
    }
}

fn type_in(fake: &mut Fake<Todos>, text: &str) {
    fake.submit(&page(), "new", text);
}

fn timers(fake: &Fake<Todos>, method: &str) -> Vec<serde_json::Value> {
    fake.calls()
        .iter()
        .filter(|call| call.service == "timer/v1" && call.method == method)
        .map(|call| call.body.clone())
        .collect()
}

fn tab(fake: &mut Fake<Todos>, id: &str) {
    let act = UserAct { action: Action::of(&Act::Tab), list: None, row: None, value: Some(id.into()) };
    fake.act(&page(), act);
}

fn text_tone(row: &Row, want: &str) -> Option<Tone> {
    row.meta.iter().find_map(|node| match node {
        Node::Text(text) if text.plain() == want => Some(text.tone),
        _ => None,
    })
}

fn badge_tone(row: &Row, want: &str) -> Option<Tone> {
    row.meta.iter().find_map(|node| match node {
        Node::Badge(badge) => match &badge.kind {
            BadgeKind::Text(label) if label == want => Some(badge.tone),
            _ => None,
        },
        _ => None,
    })
}

#[test]
fn weak_alerts_only_change_island_colors_without_ringing() {
    let mut world = World::new();
    world.settings.extend([
        ("approachingAlertLevel", "weak".into()),
        ("dueAlertLevel", "weak".into()),
        ("overdueAlertLevel", "weak".into()),
        ("timedApproachingMinutes", "15".into()),
        ("timedOverdueMinutes", "15".into()),
        ("deadlineApproachingDays", "3".into()),
    ]);
    let mut fake = world.start(NOW);
    type_in(&mut fake, "17:00 评审");
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(text_tone(&row, "17:00"), Some(Tone::Dim));

    fake.pass(45 * MINUTE);
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(text_tone(&row, "17:00"), Some(Tone::Accent));

    fake.pass(15 * MINUTE);
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(text_tone(&row, "17:00"), Some(Tone::Warn));

    fake.pass(15 * MINUTE);
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(text_tone(&row, "17:00"), Some(Tone::Danger));

    let armed: Vec<String> = timers(&fake, "at").iter().filter_map(|body| body["id"].as_str().map(str::to_owned)).collect();
    assert!(!armed.iter().any(|id| id.starts_with("timed:")), "{armed:?}");

    fake.change_settings(BTreeMap::from([("overdueAlertLevel".to_owned(), "off".into())]));
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(text_tone(&row, "17:00"), Some(Tone::Dim));

    let mut world = World::new();
    world.settings.extend([
        ("approachingAlertLevel", "weak".into()),
        ("dueAlertLevel", "off".into()),
        ("overdueAlertLevel", "weak".into()),
    ]);
    let mut fake = world.start(NOW + HOUR);
    type_in(&mut fake, "17:00 评审");
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(text_tone(&row, "17:00"), Some(Tone::Dim));

    let mut world = World::new();
    world.settings.extend([
        ("approachingAlertLevel", "weak".into()),
        ("dueAlertLevel", "weak".into()),
        ("overdueAlertLevel", "weak".into()),
        ("deadlineApproachingDays", "3".into()),
    ]);
    let mut fake = world.start(NOW);
    type_in(&mut fake, "交报告");
    let id = fake.rows(&page(), "todos", 0, 5)[0].id.clone();
    fake.tap(&page(), &id);
    fake.fill(&page(), "deadline", "2027-01-17");
    fake.click(&page(), "返回");
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(badge_tone(&row, "截止 周日"), Some(Tone::Accent));

    fake.tap(&page(), &id);
    fake.fill(&page(), "deadline", TODAY);
    fake.click(&page(), "返回");
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(badge_tone(&row, "今天截止"), Some(Tone::Warn));

    fake.tap(&page(), &id);
    fake.fill(&page(), "deadline", "2027-01-14");
    fake.click(&page(), "返回");
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(badge_tone(&row, "已逾期 1 天"), Some(Tone::Danger));

    let armed: Vec<String> = timers(&fake, "at").iter().filter_map(|body| body["id"].as_str().map(str::to_owned)).collect();
    assert!(!armed.iter().any(|id| id.starts_with("deadline:")), "{armed:?}");

    fake.change_settings(BTreeMap::from([("deadlineReminderEnabled".to_owned(), false.into())]));
    let row = fake.rows(&page(), "todos", 0, 5).remove(0);
    assert_eq!(badge_tone(&row, "已逾期 1 天"), Some(Tone::Dim));
}

#[test]
fn timed_reminder_arms_once_within_five_minute_window_and_skips_when_past() {
    let mut world = World::new();
    let mut fake = world.start(NOW + 4 * MINUTE);
    type_in(&mut fake, "16:00 站会");
    let due_calls = |fake: &Fake<Todos>| {
        timers(fake, "at")
            .into_iter()
            .filter(|body| body["id"].as_str().is_some_and(|id| id.ends_with("#due")))
            .collect::<Vec<_>>()
    };
    let armed = due_calls(&fake);
    assert_eq!(armed.len(), 1, "{armed:?}");
    assert_eq!(armed[0]["atMs"].as_i64(), Some(i64::try_from(NOW).expect("time")));
    assert_eq!(armed[0]["notice"]["expiresAfterMs"].as_u64(), Some(5 * MINUTE));

    let timer_id = armed[0]["id"].as_str().expect("id").to_owned();
    fake.emit(TimerV1::due(), &Due { id: timer_id, seq: 1, due_ms: 0, fired_ms: 0, missed: false });
    type_in(&mut fake, "顺手记一件");
    assert_eq!(due_calls(&fake).len(), 1);

    let mut world = World::new();
    let mut fake = world.start(NOW + 5 * MINUTE);
    type_in(&mut fake, "16:00 已经过了");
    assert!(due_calls(&fake).is_empty());
}

#[test]
fn collapsed_bar_rotates_open_todos_and_pauses_while_working() {
    let mut world = World::new();
    world.settings.extend([("rotateTodos", true.into()), ("todoRotationSeconds", 7.into())]);
    let mut fake = world.start(NOW);
    type_in(&mut fake, "第一件事");
    type_in(&mut fake, "第二件事");
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("第一件事".to_owned()));
    let every = timers(&fake, "every");
    assert!(every.iter().any(|body| body["id"] == "spin" && body["millis"] == 7_000), "{every:?}");

    let spin = Due { id: "spin".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &spin);
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("第二件事".to_owned()));
    fake.emit(TimerV1::due(), &spin);
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("第一件事".to_owned()));

    fake.click(&page(), "开始 第二件事");
    let trail = fake.trail("todo").expect("active trail");
    assert_eq!(trail.text, "第二件事");
    assert!(matches!(trail.time, Some(Clock::Elapsed(_))));
    assert!(timers(&fake, "cancel").iter().any(|body| body["id"] == "spin"));

    let every_before = timers(&fake, "every").len();
    fake.click(&page(), "停下 第二件事");
    assert_eq!(timers(&fake, "every").len(), every_before + 1);

    let cancels_before = timers(&fake, "cancel").len();
    fake.click(&page(), "完成 第二件事");
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("第一件事".to_owned()));
    assert!(timers(&fake, "cancel").len() > cancels_before);

    fake.click(&page(), "完成 第一件事");
    assert!(fake.trail("todo").is_none());
}

#[test]
fn empty_archive_day_shows_no_record_message() {
    let review = || UserAct { action: Action::of(&Act::Review("2027-01-14".into())), list: None, row: None, value: None };
    let mut world = World::new();
    let mut fake = world.start(NOW);
    fake.act(&page(), review());
    assert!(fake.texts(&page()).iter().any(|text| text == "这一天没有记录"));

    let mut world = World::new();
    let mut fake = world.fake(NOW).locale("en").start();
    fake.act(&page(), review());
    assert!(fake.texts(&page()).iter().any(|text| text == "Nothing was recorded this day"));
}

struct OpenBehaviorDb {
    fail_open: AtomicBool,
    set_aside: Mutex<Option<String>>,
    inner: FakeDb,
}

impl OpenBehaviorDb {
    fn failing() -> Self {
        Self { fail_open: AtomicBool::new(true), set_aside: Mutex::new(None), inner: FakeDb::default() }
    }

    fn damaged(path: &str) -> Self {
        Self { fail_open: AtomicBool::new(false), set_aside: Mutex::new(Some(path.to_owned())), inner: FakeDb::default() }
    }
}

impl Db for OpenBehaviorDb {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        if self.fail_open.load(Ordering::SeqCst) {
            return Box::pin(std::future::ready(Err(Failure::new("io", "locked"))));
        }
        let aside = self.set_aside.lock().expect("aside").clone();
        Box::pin(async move {
            let mut opened = self.inner.open(caller, request).await?;
            opened.set_aside = aside;
            Ok(opened)
        })
    }
    fn execute(&self, c: Caller, r: Execute) -> BoxFuture<'_, Result<Changes, Failure>> { self.inner.execute(c, r) }
    fn transaction(&self, c: Caller, r: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> { self.inner.transaction(c, r) }
    fn close(&self, c: Caller, r: Close) -> BoxFuture<'_, Result<(), Failure>> { self.inner.close(c, r) }
    fn query(&self, c: Caller, r: Query, out: Out<Page>) -> BoxFuture<'_, Result<(), Failure>> { self.inner.query(c, r, out) }
}

struct CountingFs {
    inner: FakeFs,
    writes: AtomicUsize,
    fail_write: AtomicBool,
}

impl CountingFs {
    fn new() -> Self {
        let inner = FakeFs::default();
        inner.set_known(KnownDirs { home: Some("C:/Users/test".into()), ..KnownDirs::default() });
        Self { inner, writes: AtomicUsize::new(0), fail_write: AtomicBool::new(false) }
    }

    fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }
}

impl Fs for CountingFs {
    fn read(&self, c: Caller, r: Read) -> BoxFuture<'_, Result<Contents, Failure>> { self.inner.read(c, r) }
    fn write(&self, c: Caller, r: Put) -> BoxFuture<'_, Result<(), Failure>> {
        if self.fail_write.load(Ordering::SeqCst) {
            return Box::pin(std::future::ready(Err(Failure::new("io", "read only"))));
        }
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.write(c, r)
    }
    fn edit(&self, c: Caller, r: Edit) -> BoxFuture<'_, Result<(), Failure>> { self.inner.edit(c, r) }
    fn undo(&self, c: Caller, r: At) -> BoxFuture<'_, Result<bool, Failure>> { self.inner.undo(c, r) }
    fn append(&self, c: Caller, r: Put) -> BoxFuture<'_, Result<(), Failure>> { self.inner.append(c, r) }
    fn list(&self, c: Caller, r: At) -> BoxFuture<'_, Result<Listing, Failure>> { self.inner.list(c, r) }
    fn stat(&self, c: Caller, r: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> { self.inner.stat(c, r) }
    fn create_dir(&self, c: Caller, r: At) -> BoxFuture<'_, Result<(), Failure>> { self.inner.create_dir(c, r) }
    fn rename(&self, c: Caller, r: Rename) -> BoxFuture<'_, Result<(), Failure>> { self.inner.rename(c, r) }
    fn remove(&self, c: Caller, r: Remove) -> BoxFuture<'_, Result<(), Failure>> { self.inner.remove(c, r) }
    fn trash(&self, c: Caller, r: At) -> BoxFuture<'_, Result<(), Failure>> { self.inner.trash(c, r) }
    fn known_dirs(&self, c: Caller, r: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> { self.inner.known_dirs(c, r) }
}

#[test]
fn error_notices_cover_unreadable_damaged_and_export_failures() {
    let db = Arc::new(OpenBehaviorDb::failing());
    let mut fake = Fake::<Todos>::new().manifest(CARGO).at(NOW).serve::<DbV1>(db.clone()).start();
    assert!(fake.texts(&page()).iter().any(|text| text == "待办读不出来，暂时不会写入任何内容"));
    assert!(db.inner.ran().is_empty());
    db.fail_open.store(false, Ordering::SeqCst);
    fake.click(&page(), "再试一次");
    assert!(fake.texts(&page()).iter().any(|text| text == "今天还很轻"));

    let damaged = Arc::new(OpenBehaviorDb::damaged("todos.db.bad-1"));
    let mut fake = Fake::<Todos>::new().manifest(CARGO).at(NOW).serve::<DbV1>(damaged).start();
    assert!(fake.texts(&page()).iter().any(|text| text == "待办文件损坏，已挪到一边并新建了一份"));
    type_in(&mut fake, "重建后的一件");
    assert!(fake.row_texts(&page(), "todos", 0, 5).join(" ").contains("重建后的一件"));

    let fs = Arc::new(CountingFs::new());
    let notes = Arc::new(FakeNotes::default());
    notes.set_today(TODAY);
    let mut fake = Fake::<Todos>::new()
        .manifest(CARGO)
        .at(NOW)
        .setting("saveDirectory", "")
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<FsV1>(fs.clone())
        .serve::<NotesV1>(notes)
        .start();
    type_in(&mut fake, "要导出的");
    fake.pick(&page(), "更多", "保存为 Markdown");
    assert!(fake.texts(&page()).iter().any(|text| text == "还没有设置保存目录"));

    fake.change_settings(BTreeMap::from([("saveDirectory".to_owned(), "todo".into())]));
    fs.fail_write.store(true, Ordering::SeqCst);
    fake.pick(&page(), "更多", "保存为 Markdown");
    assert!(fake.texts(&page()).iter().any(|text| text == "Markdown 没保存成功"));

    fs.fail_write.store(false, Ordering::SeqCst);
    fake.pick(&page(), "更多", "保存为 Markdown");
    let shown = fake.texts(&page());
    assert!(!shown.iter().any(|text| text == "Markdown 没保存成功"));
    assert!(shown.iter().any(|text| text.contains("2027-01-15.md")));
}

#[test]
fn subtasks_cap_at_fifty_and_external_id_caps_at_128() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "大任务");
    let id = fake.rows(&page(), "todos", 0, 5)[0].id.clone();
    fake.tap(&page(), &id);
    for index in 0..55 {
        fake.submit(&page(), "subtask", &format!("子任务 {index}"));
    }
    assert_eq!(fake.rows(&page(), "subtasks", 0, 60).len(), 50);

    let mut core = Core {
        book: Book { today: TODAY.into(), ..Book::default() },
        rules: Rules::default(),
        marks: Marks::new(),
        ready: true,
        reading: false,
    };
    let ok = Add {
        title: "合法外部项".into(),
        source: Some("calendar".into()),
        external_id: Some("x".repeat(128)),
        ..Add::default()
    };
    assert!(add(&mut core, ok, 1).is_ok());
    let too_long = Add {
        title: "超长外部项".into(),
        source: Some("calendar".into()),
        external_id: Some("x".repeat(129)),
        ..Add::default()
    };
    assert!(add(&mut core, too_long, 2).is_err());
    let no_source = Add { title: "无来源".into(), external_id: Some("id-1".into()), ..Add::default() };
    assert!(add(&mut core, no_source, 3).is_err());
}

#[test]
fn export_skips_rewriting_when_markdown_content_is_unchanged() {
    let fs = Arc::new(CountingFs::new());
    let notes = Arc::new(FakeNotes::default());
    notes.set_today(TODAY);
    notes.put(TODAY, "今日笔记");
    let mut fake = Fake::<Todos>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<FsV1>(fs.clone())
        .serve::<NotesV1>(notes)
        .start();
    type_in(&mut fake, "买菜");
    fake.pick(&page(), "更多", "保存为 Markdown");
    assert_eq!(fs.writes(), 1);
    fake.pick(&page(), "更多", "保存为 Markdown");
    assert_eq!(fs.writes(), 1);
    type_in(&mut fake, "做饭");
    fake.pick(&page(), "更多", "保存为 Markdown");
    assert_eq!(fs.writes(), 2);
    let saved = String::from_utf8(fs.inner.file("C:/Users/test/todo/2027-01-15.md").expect("file")).expect("utf8");
    assert_eq!(saved, "- [ ] 买菜\n- [ ] 做饭\n\n今日笔记");
}

struct FailingNotes {
    fail: AtomicBool,
    inner: FakeNotes,
}

impl FailingNotes {
    fn new() -> Self {
        let inner = FakeNotes::default();
        inner.set_today(TODAY);
        Self { fail: AtomicBool::new(true), inner }
    }

    fn text(&self) -> String {
        let mut future = self.inner.get(Default::default(), Ask::default());
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(Ok(daily)) => daily.note,
            _ => String::new(),
        }
    }
}

impl Notes for FailingNotes {
    fn get(&self, caller: Caller, request: Ask) -> BoxFuture<'_, Result<Daily, Failure>> {
        if self.fail.load(Ordering::SeqCst) {
            return Box::pin(std::future::ready(Err(Failure::new("not-ready", "notes busy"))));
        }
        self.inner.get(caller, request)
    }
    fn set(&self, caller: Caller, request: Write) -> BoxFuture<'_, Result<Daily, Failure>> {
        if self.fail.load(Ordering::SeqCst) {
            return Box::pin(std::future::ready(Err(Failure::new("io", "cannot write"))));
        }
        self.inner.set(caller, request)
    }
    fn attach(&self, c: Caller, r: Attach) -> BoxFuture<'_, Result<Daily, Failure>> { self.inner.attach(c, r) }
    fn days(&self, c: Caller, r: NoteRange) -> BoxFuture<'_, Result<Days, Failure>> { self.inner.days(c, r) }
}

#[test]
fn failed_auto_digest_schedules_ten_minute_retry_and_recovers() {
    let notes = Arc::new(FailingNotes::new());
    let mut fake = Fake::<Todos>::new()
        .manifest(CARGO)
        .at(NOW)
        .setting("digestAuto", true)
        .setting("digestTime", "16:00")
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<NotesV1>(notes.clone())
        .start();
    assert!(fake.texts(&page()).iter().any(|text| text == "摘要没写进今日笔记"));
    let retry = timers(&fake, "after");
    assert!(retry.iter().any(|body| body["id"] == "digest" && body["millis"] == 600_000), "{retry:?}");

    type_in(&mut fake, "整理文档");
    notes.fail.store(false, Ordering::SeqCst);
    fake.emit(TimerV1::due(), &Due { id: "digest".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false });
    assert!(!fake.texts(&page()).iter().any(|text| text == "摘要没写进今日笔记"));
    assert!(fake.banner("digest").is_some_and(|banner| banner.title == "待办摘要已写入"));
    assert!(notes.text().contains("- 整理文档"));
}

#[test]
fn projects_can_pin_reorder_and_todos_drag_across_projects() {
    let mut world = World::new();
    world.settings.push(("enableTodoReorder", true.into()));
    let mut fake = world.start(NOW);
    type_in(&mut fake, "甲");
    type_in(&mut fake, "乙");
    type_in(&mut fake, "丙");
    let ids: Vec<String> = fake.rows(&page(), "todos", 0, 10).into_iter().map(|row| row.id).collect();
    fake.move_row(&page(), "todos", &ids[2], "", Some(&ids[0]));
    assert_eq!(fake.row_texts(&page(), "todos", 0, 10), ["丙", "甲", "乙"]);
    fake.move_row(&page(), "todos", &ids[2], "", None);
    assert_eq!(fake.row_texts(&page(), "todos", 0, 10), ["甲", "乙", "丙"]);

    fake.submit(&page(), "project", "工作");
    fake.submit(&page(), "project", "生活");
    fake.submit(&page(), "project", "学习");
    fake.click(&page(), "置顶项目 学习");
    let names: Vec<String> = fake.rows(&page(), "projects", 0, 10).into_iter().map(|row| row.id).collect();
    assert_eq!(names, ["学习", "工作", "生活"]);

    fake.move_row(&page(), "projects", "生活", "", Some("工作"));
    let names: Vec<String> = fake.rows(&page(), "projects", 0, 10).into_iter().map(|row| row.id).collect();
    assert_eq!(names, ["学习", "生活", "工作"]);

    fake.move_row(&page(), "todos", &ids[0], "#工作", None);
    fake.move_row(&page(), "todos", &ids[1], "#学习", None);
    drop(fake);

    let mut fake = world.start(NOW + HOUR);
    let names: Vec<String> = fake.rows(&page(), "projects", 0, 10).into_iter().map(|row| row.id).collect();
    assert_eq!(names, ["学习", "生活", "工作"]);
    let rows = fake.rows(&page(), "todos", 0, 10);
    assert_eq!(rows[0].id, ids[1]);
    assert_eq!(badge_tone(&rows[0], "学习"), Some(Tone::Plain));
    assert_eq!(rows[1].id, ids[0]);
    assert_eq!(badge_tone(&rows[1], "工作"), Some(Tone::Plain));
    assert_eq!(rows[2].id, ids[2]);

    fake.move_row(&page(), "todos", &ids[1], "inbox", Some(&ids[2]));
    let rows = fake.rows(&page(), "todos", 0, 10);
    assert_eq!(rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), [ids[0].as_str(), ids[1].as_str(), ids[2].as_str()]);
    assert_eq!(badge_tone(&rows[1], "学习"), None);

    fake.click(&page(), "取消置顶项目 学习");
    let names: Vec<String> = fake.rows(&page(), "projects", 0, 10).into_iter().map(|row| row.id).collect();
    assert_eq!(names, ["学习", "生活", "工作"]);
    fake.move_row(&page(), "projects", "学习", "", None);
    let names: Vec<String> = fake.rows(&page(), "projects", 0, 10).into_iter().map(|row| row.id).collect();
    assert_eq!(names, ["生活", "工作", "学习"]);
}

#[test]
fn composer_calendar_schedules_new_todo_for_picked_date() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    fake.pick_day(&page(), "选择日期", "2027-01-20");
    type_in(&mut fake, "准备汇报");
    type_in(&mut fake, "喝水");
    assert_eq!(fake.row_texts(&page(), "todos", 0, 10), ["喝水"]);
    tab(&mut fake, "upcoming");
    let upcoming = fake.row_texts(&page(), "upcoming", 0, 10).join(" ");
    assert!(upcoming.contains("准备汇报"), "{upcoming}");

    tab(&mut fake, "today");
    fake.pick_day(&page(), "选择日期", "2027-01-20");
    fake.click(&page(), "回到今天");
    type_in(&mut fake, "今天做");
    assert!(fake.row_texts(&page(), "todos", 0, 10).join(" ").contains("今天做"));

    fake.pick_day(&page(), "选择日期", "2027-01-20");
    type_in(&mut fake, "明确日期 @明天");
    tab(&mut fake, "upcoming");
    let rows = fake.rows(&page(), "upcoming", 0, 10);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].title[0].text, "明确日期");
    assert_eq!(rows[1].title[0].text, "准备汇报");
}

#[test]
fn clear_all_history_and_reset_projects_require_confirm_and_persist() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "第一天 #工作");
    fake.submit(&page(), "project", "家里");
    drop(fake);
    world.notes.set_today("2027-01-16");
    let mut fake = world.start(NOW + DAY);
    type_in(&mut fake, "第二天");
    drop(fake);
    world.notes.set_today("2027-01-17");
    let mut fake = world.start(NOW + 2 * DAY);

    assert!(world.fs.file("C:/Users/test/todo/2027-01-15.md").is_some());
    tab(&mut fake, "history");
    assert_eq!(fake.rows(&page(), "days", 0, 10).len(), 2);
    fake.click(&page(), "清空全部归档");
    assert_eq!(fake.asking(&page()), ["确定清空全部归档？"]);
    assert_eq!(fake.rows(&page(), "days", 0, 10).len(), 2);
    fake.click(&page(), "确定清空全部归档？");
    assert!(fake.texts(&page()).iter().any(|text| text == "还没有记录"));
    assert!(world.fs.file("C:/Users/test/todo/2027-01-15.md").is_some());

    tab(&mut fake, "today");
    fake.click(&page(), "重置项目");
    assert_eq!(fake.asking(&page()), ["确定重置项目？"]);
    assert_eq!(fake.rows(&page(), "projects", 0, 10).len(), 2);
    fake.click(&page(), "确定重置项目？");
    drop(fake);

    let mut fake = world.start(NOW + 2 * DAY + HOUR);
    let rows = fake.rows(&page(), "todos", 0, 10);
    assert_eq!(rows.len(), 2);
    assert_eq!(badge_tone(&rows[0], "工作"), None);
    tab(&mut fake, "history");
    assert!(fake.texts(&page()).iter().any(|text| text == "还没有记录"));
}

fn check_accessible(node: &Node) {
    match node {
        Node::Button(button) => {
            assert!(!button.label.is_empty() || !button.name.is_empty(), "unnamed button: {button:?}");
            if button.label.is_empty() {
                assert!(!button.name.is_empty(), "icon-only button missing name: {button:?}");
            }
        }
        Node::Icon(icon) => assert!(!icon.name.is_empty(), "icon missing accessible name: {icon:?}"),
        Node::Stack(stack) => stack.children.iter().for_each(check_accessible),
        Node::Popover(popover) => {
            check_accessible(&popover.trigger);
            check_accessible(&popover.content);
        }
        Node::List(list) => {
            for row in &list.rows {
                check_row_accessible(row);
            }
            if let Some(empty) = &list.empty {
                check_accessible(empty);
            }
        }
        Node::Empty(empty) => {
            if let Some(action) = &empty.action {
                assert!(!action.label.is_empty() || !action.name.is_empty());
            }
        }
        Node::Input(input) => {
            if let Some(before) = &input.before {
                check_accessible(before);
            }
            if let Some(after) = &input.after {
                check_accessible(after);
            }
        }
        _ => {}
    }
}

fn check_row_accessible(row: &Row) {
    if let Some(lead) = &row.lead {
        check_accessible(lead);
    }
    row.meta.iter().for_each(check_accessible);
    if let Some(extra) = &row.extra {
        check_accessible(extra);
    }
    row.trail.iter().for_each(check_accessible);
    for button in &row.buttons {
        assert!(!button.label.is_empty() || !button.name.is_empty());
    }
    row.children.iter().for_each(check_accessible);
}

#[test]
fn all_clickable_icons_and_buttons_have_accessible_names() {
    for locale in ["zh-CN", "en"] {
        let mut world = World::new();
        let mut fake = world.fake(NOW).locale(locale).start();
        type_in(&mut fake, "带备注 #工作 !1 @每天");
        type_in(&mut fake, "明天做 @明天");
        let id = fake.rows(&page(), "todos", 0, 5)[0].id.clone();
        fake.tap(&page(), &id);
        fake.fill(&page(), "note", "一点备注");
        fake.fill(&page(), "color", "red");
        fake.submit(&page(), "subtask", "第一步");
        check_accessible(&fake.render(&page()));
        fake.click(&page(), if locale == "en" { "Back" } else { "返回" });
        check_accessible(&fake.render(&page()));
        tab(&mut fake, "upcoming");
        check_accessible(&fake.render(&page()));
        tab(&mut fake, "history");
        check_accessible(&fake.render(&page()));
        let review = UserAct { action: Action::of(&Act::Review("2027-01-14".into())), list: None, row: None, value: None };
        fake.act(&page(), review);
        check_accessible(&fake.render(&page()));
    }
}
