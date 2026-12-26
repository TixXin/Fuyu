use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use fuyu_contracts_planner::holidays::{FakeHolidays, HolidaysV1};
use fuyu_contracts_planner::notes::{FakeNotes, NotesV1};
use fuyu_contracts_search::source::{FakeSources, SearchSourceV1};
use fuyu_contracts_sync::data::{Asked, Entry, FakeSyncData, SyncDataV1, TODOS, Write};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, LONGEST_RETRY_MS, TURN_BYTES, TimerV1, retry_after};
use fuyu_system_data::db::{
    Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Statement, Transaction, Value,
};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use todos::book::{Book, New};
use todos::item::{Color, Todo};
use todos::old::{self, Keys, take};
use todos::repeat::Marks;
use todos::settings::Rules;
use todos::synced;
use todos::Todos;

const CARGO: &str = include_str!("../Cargo.toml");
const OLD: &str = include_str!("samples/old-todos.json");
const NOW: u64 = 1_800_000_000_000;
const TODAY: &str = "2027-01-15";
const HOME: &str = "C:\\old-home\\";
const FILE: &str = "C:/old-home/todos.json";

fn parse(text: &str) -> Option<Book> {
    let mut work = Box::pin(old::parse(text, Arc::new(FakeTimer::default())));
    match work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(book) => book,
        Poll::Pending => panic!("the made-up timer answers at once"),
    }
}

fn keys(pairs: &[(&str, &str)]) -> Keys {
    serde_json::Value::Object(pairs.iter().map(|(key, value)| ((*key).to_owned(), (*value).into())).collect())
}

fn today() -> Book {
    Book { today: TODAY.into(), ..Book::default() }
}

fn titles(list: &[Todo]) -> Vec<&str> {
    list.iter().map(|todo| todo.id.as_str()).collect()
}

fn stored() -> Keys {
    serde_json::json!({ "fuyu-settings": "{}" })
}

fn taken(keys: &Keys) -> Book {
    let mut book = today();
    take(&mut book, parse(OLD).expect("sample"), keys, &Marks::default());
    book
}

#[test]
fn yesterday_is_filed_and_what_was_left_comes_to_today() {
    let book = taken(&stored());
    assert!(book.imported);
    assert_eq!(titles(&book.live), ["due-today", "next-flower", "open-one"]);
    assert_eq!(titles(&book.later), ["later-one"]);
    let open = &book.live[2];
    assert_eq!((open.project.as_deref(), open.color), (Some("家里"), Some(Color::Blue)));
    assert_eq!((open.note.as_str(), open.subtasks_done(), open.started_at, open.focus_minutes), ("先擦灰", 1, None, 0));
    assert_eq!(open.carried_from.as_deref(), Some("2027-01-14"));
    assert_eq!(open.extra["somethingNewer"]["kept"], true);
    assert_eq!(open.extra["deviceId"], "sample-device");
    assert_eq!(titles(&book.past["2027-01-13"]), ["open-one", "past-done"]);
    assert_eq!(titles(&book.past["2027-01-14"]), ["open-one", "done-repeat"]);
    let done = &book.past["2027-01-14"][1];
    assert_eq!((done.priority, done.color, done.created_at), (None, None, 1_799_800_000_000));
    assert!(!book.past.contains_key("2027-01-12"));
    assert_eq!(book.later[0].time.as_deref(), Some("09:30"));
    assert_eq!(book.projects, ["家里"]);
}

#[test]
fn what_was_deleted_before_the_move_does_not_come_back_from_a_sync() {
    let old = r#"{"version":2,"date":"2026-11-01","todos":[{"id":"here","title":"还在","createdAt":1}],"scheduled":[],"archives":[],"tombstones":[{"id":"removed","deletedAt":"1-0-a","deviceId":"a"},{"id":"here"},{"deletedAt":"2-0-a"},7]}"#;
    let mut book = today();
    take(&mut book, parse(old).expect("old file"), &stored(), &Marks::default());
    assert_eq!(book.gone.keys().map(String::as_str).collect::<Vec<_>>(), ["removed"]);
    assert_eq!(book.gone["removed"], TODAY);
    let remote = |id: &str| Entry { id: id.into(), at_ms: NOW, deleted: false, value: serde_json::json!({ "title": "别的电脑上的" }) };
    synced::write(&mut book, &[remote("removed"), remote("fresh")], &Rules::default(), &Marks::default(), NOW as i64);
    let titles: Vec<&str> = book.live.iter().map(|todo| todo.title.as_str()).collect();
    assert_eq!(titles, ["还在", "别的电脑上的"]);
}

#[test]
fn a_file_of_the_same_day_keeps_what_was_in_progress() {
    let mut book = Book { today: "2027-01-14".into(), ..Book::default() };
    take(&mut book, parse(OLD).expect("sample"), &Keys::default(), &Marks::default());
    assert_eq!(titles(&book.live), ["open-one", "done-repeat"]);
    assert_eq!(titles(&book.later), ["due-today", "next-flower", "later-one"]);
    assert_eq!((book.live[0].started_at, book.live[0].focus_minutes), (Some(1_799_850_000_000), 25));
    assert!(!book.past.contains_key("2027-01-14"));
}

#[test]
fn old_settings_decide_carrying_over_and_project_order() {
    let settings = r#"{"carryOverIncompleteTodos":false,"todoProjects":[{"id":"a","name":"工作"},{"id":"b","name":"学习","pinned":true}]}"#;
    let book = taken(&keys(&[("fuyu-settings", settings)]));
    assert_eq!(titles(&book.live), ["due-today", "next-flower"]);
    assert_eq!(book.projects, ["学习", "工作"]);
    assert!(titles(&book.past["2027-01-14"]).contains(&"open-one"));
}

#[test]
fn old_history_is_kept_only_as_long_as_the_old_setting_said() {
    let prefs = keys(&[("fuyu-todo-prefs", r#"{"archiveRetentionDays":90}"#)]);
    let old = OLD.replace("2027-01-13", "2026-10-01");
    let mut book = today();
    take(&mut book, parse(&old).expect("sample"), &prefs, &Marks::default());
    assert_eq!(book.past.keys().collect::<Vec<_>>(), ["2027-01-14"]);
    let mut book = today();
    take(&mut book, parse(&old).expect("sample"), &Keys::default(), &Marks::default());
    assert_eq!(book.past.keys().collect::<Vec<_>>(), ["2026-10-01", "2027-01-14"]);
}

#[test]
fn what_is_already_here_is_neither_doubled_nor_replaced_nor_brought_back() {
    let mut book = today();
    book.projects = vec!["新项目".into()];
    let mine = book.add(New { title: "新版里写的".into(), ..New::default() }, &Rules::default(), &Marks::default(), 1).expect("added");
    book.live.push(Todo { id: "due-today".into(), title: "改过的标题".into(), ..Todo::default() });
    book.gone.insert("later-one".into(), TODAY.into());
    for _ in 0..2 {
        take(&mut book, parse(OLD).expect("sample"), &stored(), &Marks::default());
    }
    assert_eq!(titles(&book.live), [mine.as_str(), "due-today", "next-flower", "open-one"]);
    assert_eq!(book.live[1].title, "改过的标题");
    assert!(book.later.is_empty());
    assert_eq!(book.projects, ["新项目", "家里"]);
    assert_eq!(book.past["2027-01-14"].len(), 2);
}

#[test]
fn a_damaged_or_unknown_file_is_refused_whole() {
    for bad in [
        "not json".to_owned(),
        OLD[..OLD.len() / 2].to_owned(),
        OLD.replace("\"version\": 2", "\"version\": 3"),
        OLD.replace("\"version\": 2,", ""),
        OLD.replace("\"id\": \"later-one\"", "\"id\": \"\""),
        OLD.replace("\"date\": \"2027-01-20\"", "\"date\": \"soon\""),
        OLD.replace("\"archives\"", "\"filed\""),
    ] {
        assert!(parse(&bad).is_none(), "{bad}");
    }
    assert!(parse(&OLD.replace("\"version\": 2", "\"version\": 1")).is_some());
}

fn old_home() -> Arc<FakeLegacy> {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    legacy
}

struct World {
    db: Arc<FakeDb>,
    fs: Arc<FakeFs>,
    legacy: Arc<FakeLegacy>,
}

impl World {
    fn new() -> Self {
        Self { db: Arc::default(), fs: Arc::default(), legacy: old_home() }
    }

    fn start(&self) -> Fake<Todos> {
        Fake::<Todos>::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<DbV1>(self.db.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<NotesV1>(Arc::new(FakeNotes::default()))
            .serve::<HolidaysV1>(Arc::new(FakeHolidays::default()))
            .start()
    }

    fn written(&self) -> Vec<Statement> {
        self.db.ran().into_iter().filter(|one| one.sql.starts_with("INSERT INTO")).collect()
    }
}

fn marked(written: &[Statement]) -> bool {
    written.iter().any(|one| one.params.first() == Some(&Value::Text("upgraded".into())))
}

fn page() -> Surface {
    Surface::new(Point::IslandPage, "main")
}

fn rows(fake: &mut Fake<Todos>) -> String {
    fake.row_texts(&page(), "todos", 0, 100).join(" | ")
}

fn shows(fake: &mut Fake<Todos>, part: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text.contains(part))
}

#[test]
fn the_old_file_is_read_shown_saved_and_left_alone() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    world.legacy.put("fuyu-settings", "{}");
    world.legacy.put("fuyu-todo-prefs", r#"{"sortBy":"priority","doneDisplay":"hide","expandSubtasksByDefault":true}"#);
    let mut fake = world.start();
    let listed = rows(&mut fake);
    assert!(listed.contains("示例：整理书架") && listed.contains("示例：交材料"), "{listed}");
    let plugin = fake.plugin();
    assert_eq!((plugin.sort, plugin.done, plugin.expand), (todos::Sort::Priority, todos::DoneShown::Hide, true));
    let written = world.written();
    assert_eq!(written.last().and_then(|one| one.params.first()), Some(&Value::Text("upgraded".into())));
    assert_eq!(world.fs.file(FILE).as_deref(), Some(OLD.as_bytes()));
    assert!(fake.wants_afresh());
}

#[test]
fn once_marked_nothing_is_imported_again() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    world.db.answer(Page { columns: Vec::new(), rows: Vec::new() });
    world.db.answer(Page { columns: Vec::new(), rows: vec![vec![Value::Text("upgraded".into()), Value::Text("1".into())]] });
    let mut fake = world.start();
    assert!(!shows(&mut fake, "示例"));
    assert!(!world.written().iter().any(|one| one.sql.starts_with("INSERT INTO item")));
    assert!(!fake.wants_afresh());
}

#[test]
fn a_damaged_file_marks_nothing_says_so_and_is_not_touched() {
    let world = World::new();
    world.fs.put(FILE, "{\"version\": 2,");
    world.fs.put("C:/old-home/todos.json.bak", OLD);
    let mut fake = world.start();
    assert!(!marked(&world.written()) && !shows(&mut fake, "示例"));
    assert!(shows(&mut fake, "旧版的待办没读进来，旧文件没有动"));
    assert_eq!(world.fs.file(FILE).as_deref(), Some(&b"{\"version\": 2,"[..]));
}

#[test]
fn without_the_main_file_the_backup_is_read() {
    let world = World::new();
    world.fs.put("C:/old-home/todos.json.bak", OLD);
    let mut fake = world.start();
    assert!(marked(&world.written()) && rows(&mut fake).contains("示例：交材料"));
}

#[test]
fn with_no_old_data_or_half_read_settings_nothing_is_marked() {
    let world = World::new();
    let mut fake = world.start();
    assert!(!marked(&world.written()) && !shows(&mut fake, "旧版"));
    world.fs.put(FILE, OLD);
    world.legacy.set_incomplete(true);
    let mut fake = world.start();
    assert!(!marked(&world.written()) && !shows(&mut fake, "示例") && !shows(&mut fake, "旧版"));
    world.legacy.set_incomplete(false);
    let mut fake = world.start();
    assert!(marked(&world.written()) && rows(&mut fake).contains("示例：交材料"));
}

#[test]
fn old_choices_become_the_new_settings_in_the_new_shape() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    let prefs = r#"{"dayStartHour":4,"archiveRetentionDays":90,"timedOverdueMinutes":7,"focusTimerMinutes":500,"showElapsed":false,"inlineSyntax":true,"insertPosition":"top","wrapUpReminderTime":"25:00","defaultProject":" 家里 ","timedReminderLeadMinutes":10,"deadlineReminder":"off","completionSound":false}"#;
    world.legacy.put("fuyu-todo-prefs", prefs);
    world.legacy.put("fuyu-settings", r#"{"enableTodoReorder":true,"todoRotationSeconds":8.0}"#);
    world.legacy.put("fuyu-save-directory", "D:\\notes\\todo");
    world.fs.put("C:/old-home/plugins-v3/data/@fuyu/todo-ring/todo-ring.json", r#"{"settings":{"barStyle":"ring-count","scope":"overdue","showInBar":true}}"#);
    world.fs.put("C:/old-home/plugins-v3/data/@fuyu/todo-digest/todo-digest.json", r#"{"settings":{"autoWrite":true,"autoTime":"21:30","scope":"all","format":"table"}}"#);
    let _fake = world.start();
    let told: Vec<(String, String)> = world.legacy.carried().into_iter().map(|(key, value)| (key, value.to_string())).collect();
    let expected = [
        ("approachingAlertLevel", r#""strong""#),
        ("archiveRetentionDays", r#""90""#),
        ("barStyle", r#""ring""#),
        ("carryOverIncompleteTodos", "true"),
        ("dayStartHour", r#""4""#),
        ("deadlineReminderEnabled", "false"),
        ("defaultProject", r#""家里""#),
        ("digestAuto", "true"),
        ("digestScope", r#""all""#),
        ("digestTime", r#""21:30""#),
        ("dueAlertLevel", r#""weak""#),
        ("enableTodoReorder", "true"),
        ("focusTimerMinutes", "120"),
        ("inlineSyntax", "true"),
        ("insertPosition", r#""top""#),
        ("ringScope", r#""overdue""#),
        ("saveDirectory", r#""D:\\notes\\todo""#),
        ("showElapsed", "false"),
        ("timedApproachingMinutes", r#""10""#),
        ("todoRotationSeconds", "8"),
    ];
    assert_eq!(told, expected.map(|(key, value)| (key.to_owned(), value.to_owned())));
}

#[test]
fn a_computer_without_stored_choices_keeps_carrying_over_off_as_a_fresh_install_did() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    let _fake = world.start();
    let told = world.legacy.carried();
    assert_eq!(told.keys().collect::<Vec<_>>(), ["carryOverIncompleteTodos"]);
    assert_eq!(told["carryOverIncompleteTodos"], false);
    assert!(marked(&world.written()));
}

#[test]
fn stored_choices_that_never_named_carrying_over_keep_it_on() {
    let world = World::new();
    world.fs.put(FILE, OLD);
    world.legacy.put("fuyu-settings", r#"{"todoEnabled":true}"#);
    let _fake = world.start();
    assert_eq!(world.legacy.carried()["carryOverIncompleteTodos"], true);
}

#[test]
fn an_old_file_with_nothing_in_it_is_no_reason_to_start_afresh() {
    let world = World::new();
    world.fs.put(FILE, r#"{"version":2,"date":"2027-01-15","todos":[],"scheduled":[],"archives":[]}"#);
    let fake = world.start();
    assert!(marked(&world.written()) && !fake.wants_afresh());
}

type Kept = BTreeMap<String, Vec<Value>>;

#[derive(Default)]
struct Keeping {
    items: Mutex<Kept>,
    meta: Mutex<Kept>,
    batches: Mutex<Vec<usize>>,
    works_for: Mutex<Option<usize>>,
}

impl Keeping {
    fn stop_after(&self, batches: Option<usize>) {
        *self.works_for.lock().expect("limit") = batches;
    }

    fn keep(&self, one: &Statement) {
        let Some(Value::Text(first)) = one.params.first() else {
            return;
        };
        let mut items = self.items.lock().expect("items");
        if one.sql.starts_with("INSERT INTO item") {
            items.insert(first.clone(), one.params.clone());
        } else if one.sql.starts_with("INSERT INTO meta") {
            self.meta.lock().expect("meta").insert(first.clone(), one.params.clone());
        } else if one.sql.contains("day = ?1") {
            items.retain(|_, item| item[2] != one.params[0]);
        } else {
            items.remove(first);
        }
    }

    fn items(&self) -> Kept {
        self.items.lock().expect("items").clone()
    }

    fn marked(&self) -> bool {
        self.meta.lock().expect("meta").contains_key("upgraded")
    }
}

impl Db for Keeping {
    fn open(&self, _caller: Caller, _request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        Box::pin(std::future::ready(Ok(Opened { db: 1, set_aside: None })))
    }

    fn execute(&self, _caller: Caller, _request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        Box::pin(std::future::ready(Ok(Changes { changes: 0, last_insert_rowid: 0 })))
    }

    fn transaction(&self, _caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        let mut works_for = self.works_for.lock().expect("limit");
        let works = *works_for != Some(0);
        *works_for = works_for.map(|left| left.saturating_sub(1));
        if works {
            self.batches.lock().expect("sizes").push(serde_json::to_string(&request).map_or(0, |body| body.len()));
            request.statements.iter().for_each(|one| self.keep(one));
        }
        Box::pin(std::future::ready(if works { Ok(Vec::new()) } else { Err(Failure::new("io", "the disk is full")) }))
    }

    fn close(&self, _caller: Caller, _request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn query(&self, _caller: Caller, request: Query, out: Out<Page>) -> BoxFuture<'_, Result<(), Failure>> {
        let rows: Vec<Vec<Value>> = if request.statement.sql.contains("FROM meta") {
            self.meta.lock().expect("meta").values().cloned().collect()
        } else {
            let mut rows: Vec<Vec<Value>> = self.items().into_values().collect();
            rows.sort_by_key(|row| format!("{:?}{:?}{:0>30}", row[1], row[2], format!("{:?}", row[3])));
            rows.into_iter().map(|row| vec![row[1].clone(), row[2].clone(), row[4].clone()]).collect()
        };
        for rows in rows.chunks(200) {
            out.send(&Page { columns: Vec::new(), rows: rows.to_vec() }).expect("sent");
        }
        Box::pin(std::future::ready(Ok(())))
    }
}

fn filed(at: usize) -> String {
    let note = "字".repeat(at % 7 * 40);
    format!(r#"{{"id":"h{at}","title":"示例{at}","completed":true,"createdAt":{at},"project":"家里","note":"{note}"}}"#)
}

fn old_file(days: usize, each: usize) -> String {
    let archives: Vec<String> = (0..days)
        .map(|day| {
            let todos: Vec<String> = (0..each).map(|at| filed(day * each + at)).collect();
            format!(r#"{{"date":"{}","todos":[{}]}}"#, todos::day::add("2027-01-14", -i32::try_from(day).expect("days")), todos.join(","))
        })
        .collect();
    let open = r#"{"id":"open","title":"还没做","createdAt":1}"#;
    format!(r#"{{"version":2,"date":"2027-01-15","todos":[{open}],"scheduled":[],"archives":[{}]}}"#, archives.join(","))
}

struct Long {
    db: Arc<Keeping>,
    fs: Arc<FakeFs>,
    timer: Arc<FakeTimer>,
}

impl Long {
    fn new(file: String) -> Self {
        let fs = Arc::new(FakeFs::default());
        fs.put(FILE, file.into_bytes());
        Self { db: Arc::default(), fs, timer: Arc::default() }
    }

    fn start(&self) -> Fake<Todos> {
        self.builder().serve::<DbV1>(self.db.clone()).start()
    }

    fn builder(&self) -> Fake<Todos> {
        Fake::<Todos>::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(old_home())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<SyncDataV1>(Arc::new(FakeSyncData::default()))
            .serve::<SearchSourceV1>(Arc::new(FakeSources::default()))
    }

    fn ring(&self, fake: &mut Fake<Todos>) {
        let due = Due { id: "save".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
        fake.emit(TimerV1::due(), &due);
    }
}

#[test]
fn a_long_old_list_comes_over_whole_a_little_in_each_turn() {
    for (days, each) in [(300, 8), (360, 8), (1_250, 8), (1, 10_000)] {
        let file = old_file(days, each);
        let turns = file.len() / TURN_BYTES;
        let world = Long::new(file);
        let fake = world.start();
        assert_eq!(world.db.items().len(), days * each + 1);
        assert!(world.db.marked() && fake.wants_afresh());
        assert!(world.timer.waits().len() >= turns, "{} pauses for {turns} turns", world.timer.waits().len());
        let batches = world.db.batches.lock().expect("sizes").clone();
        assert!(batches.len() >= turns && batches.iter().all(|bytes| *bytes < 2 * TURN_BYTES), "{batches:?}");
        let again = world.start();
        assert_eq!(again.plugin().core.lock().expect("core").book, fake.plugin().core.lock().expect("core").book);
        assert!(!again.wants_afresh());
    }
}

#[test]
fn a_power_cut_at_any_point_of_the_import_loses_and_doubles_nothing() {
    for (days, each) in [(360, 8), (2, 1_440)] {
        let whole = Long::new(old_file(days, each));
        whole.start();
        let batches = whole.db.batches.lock().expect("sizes").len();
        assert!(batches > 5);
        for cut in (2..batches).step_by(3) {
            let world = Long::new(old_file(days, each));
            world.db.stop_after(Some(cut));
            world.start();
            assert!(!world.db.marked(), "marked after {cut} of {batches}");
            world.db.stop_after(None);
            let fake = world.start();
            assert!(world.db.marked() && fake.wants_afresh());
            assert_eq!(world.db.items(), whole.db.items(), "cut after {cut} of {batches}");
        }
    }
}

#[test]
fn a_save_that_fails_is_tried_again_later_and_later_and_then_completed() {
    let world = Long::new(r#"{"version":2,"date":"2027-01-15","todos":[],"scheduled":[],"archives":[]}"#.into());
    let mut fake = world.start();
    world.db.stop_after(Some(0));
    fake.submit(&page(), "new", "存不进的");
    let mut waits = vec![world.timer.set_for("save")];
    for _ in 0..8 {
        world.ring(&mut fake);
        waits.push(world.timer.set_for("save"));
    }
    assert_eq!(waits[..3], [Some(5_000), Some(10_000), Some(20_000)]);
    assert_eq!(waits[8], Some(LONGEST_RETRY_MS));
    fake.submit(&page(), "new", "等着的");
    assert_eq!(world.timer.set_for("save"), Some(LONGEST_RETRY_MS));
    assert!(shows(&mut fake, "改动还没存进去") && world.db.items().is_empty());
    world.db.stop_after(None);
    world.ring(&mut fake);
    assert!(!shows(&mut fake, "改动还没存进去"));
    assert_eq!(world.db.items().len(), 2);
    world.db.stop_after(Some(0));
    fake.submit(&page(), "new", "再来一条");
    assert_eq!(world.timer.set_for("save"), Some(retry_after(1)));
    world.db.stop_after(None);
    fake.click(&page(), "再试一次");
    assert!(!shows(&mut fake, "改动还没存进去") && world.db.items().len() == 3);
}

fn saves(fake: &mut Fake<Todos>) -> Vec<String> {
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
    let world = Long::new(old_file(20, 8));
    let mut fake = world.builder().start();
    assert_eq!(saves(&mut fake).len(), 1);
    let stop = fake.begin_stop();
    let asked = saves(&mut fake);
    assert_eq!(asked.len(), 2, "{:?}", asked.iter().map(String::len).collect::<Vec<_>>());
    assert!(!asked.iter().any(|one| one.contains("upgraded")));
    assert!(fake.take_stopped(stop).is_none());
    let write = fake.calls().iter().find(|call| call.during == Some(stop) && call.method == "transaction").unwrap().id;
    fake.reply(write, &Vec::<Changes>::new());
    assert!(fake.take_stopped(stop).is_some());
}

#[test]
fn what_could_not_be_saved_yet_is_saved_when_the_plugin_stops() {
    let world = Long::new(r#"{"version":2,"date":"2027-01-15","todos":[],"scheduled":[],"archives":[]}"#.into());
    let mut fake = world.start();
    world.db.stop_after(Some(0));
    fake.submit(&page(), "new", "存不进的");
    world.db.stop_after(None);
    assert!(world.db.items().is_empty());
    fake.stop();
    assert_eq!(world.db.items().len(), 1);
}

#[test]
fn a_deletion_brought_over_by_the_upgrade_outlasts_what_another_computer_sends() {
    let world = World::new();
    world.fs.put(FILE, r#"{"version":2,"date":"2026-11-01","todos":[{"id":"here","title":"还在","createdAt":1}],"scheduled":[],"archives":[],"tombstones":[{"id":"removed","deletedAt":"1-0-a","deviceId":"a"}]}"#);
    world.legacy.put("fuyu-settings", "{}");
    let mut fake = world.start();
    let remote = |id: &str, title: &str| Entry { id: id.into(), at_ms: NOW, deleted: false, value: serde_json::json!({ "title": title }) };
    let entries = vec![remote("removed", "删掉过的"), remote("fresh", "别处新加的")];
    let heard = fake.emit(SyncDataV1::asked(), &Asked::Write(Write { ask: 1, store: TODOS.into(), entries }));
    assert_eq!(heard, 1);
    let listed = rows(&mut fake);
    assert!(listed.contains("还在") && listed.contains("别处新加的"), "{listed}");
    assert!(!listed.contains("删掉过的"), "{listed}");
}
