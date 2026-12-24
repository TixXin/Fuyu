use std::sync::{Arc, Mutex};

use fuyu_contracts_planner::holidays::{FakeHolidays, HolidaysV1};
use fuyu_contracts_planner::notes::{FakeNotes, NotesV1};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_data::db::{
    Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Statement, Transaction, Value,
};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use todos::book::{Book, New};
use todos::item::{Color, Todo};
use todos::old::{Keys, parse, take};
use todos::repeat::Marks;
use todos::settings::Rules;
use todos::{Todos, lock};

const CARGO: &str = include_str!("../Cargo.toml");
const OLD: &str = include_str!("samples/old-todos.json");
const NOW: u64 = 1_800_000_000_000;
const TODAY: &str = "2027-01-15";
const HOME: &str = "C:\\old-home\\";
const FILE: &str = "C:/old-home/todos.json";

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

#[derive(Default)]
struct Counting {
    inner: FakeDb,
    batches: Mutex<Vec<usize>>,
}

impl Db for Counting {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        self.inner.open(caller, request)
    }

    fn execute(&self, caller: Caller, request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        self.inner.execute(caller, request)
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        let bytes = serde_json::to_string(&request).map_or(0, |body| body.len());
        self.batches.lock().expect("sizes").push(bytes);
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
fn a_long_history_is_read_and_written_in_pieces() {
    let filed: Vec<String> = (0..6_000)
        .map(|at| format!(r#"{{"id":"h{at}","title":"示例{at}","completed":true,"createdAt":1,"note":"{}"}}"#, "字".repeat(100)))
        .collect();
    let file = format!(
        r#"{{"version":2,"date":"2027-01-15","todos":[],"scheduled":[],"archives":[{{"date":"2027-01-13","todos":[{}]}}]}}"#,
        filed.join(",")
    );
    assert!(file.len() > 2 << 20);
    let db = Arc::new(Counting::default());
    let fs = Arc::new(FakeFs::default());
    fs.put(FILE, file.into_bytes());
    Fake::<Todos>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<DbV1>(db.clone())
        .serve::<FsV1>(fs)
        .serve::<LegacyV1>(old_home())
        .start();
    let batches = db.batches.lock().expect("sizes").clone();
    assert!(batches.len() >= 4 && batches.iter().all(|bytes| *bytes < 3 << 20), "{batches:?}");
    let written = db.inner.ran().into_iter().filter(|one| one.sql.starts_with("INSERT INTO"));
    let written: Vec<Statement> = written.collect();
    assert_eq!(written.iter().filter(|one| one.sql.starts_with("INSERT INTO item")).count(), 6_000);
    assert_eq!(written.last().and_then(|one| one.params.first()), Some(&Value::Text("upgraded".into())));
}

#[test]
fn an_old_file_with_nothing_in_it_is_no_reason_to_start_afresh() {
    let world = World::new();
    world.fs.put(FILE, r#"{"version":2,"date":"2027-01-15","todos":[],"scheduled":[],"archives":[]}"#);
    let fake = world.start();
    assert!(marked(&world.written()) && !fake.wants_afresh());
}

fn long_file() -> String {
    let filed: Vec<String> = (0..6_000)
        .map(|at| format!(r#"{{"id":"h{at}","title":"示例{at}","completed":true,"createdAt":1,"note":"{}"}}"#, "字".repeat(100)))
        .collect();
    let archive = format!(r#"[{{"date":"2027-01-13","todos":[{}]}}]"#, filed.join(","));
    format!(r#"{{"version":2,"date":"2027-01-15","todos":[],"scheduled":[],"archives":{archive}}}"#)
}

fn start_with(db: &Arc<Counting>) -> Fake<Todos> {
    let fs = Arc::new(FakeFs::default());
    fs.put(FILE, long_file().into_bytes());
    Fake::<Todos>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<DbV1>(db.clone())
        .serve::<FsV1>(fs)
        .serve::<LegacyV1>(old_home())
        .start()
}

#[test]
fn an_import_cut_short_is_finished_next_time_with_nothing_lost_or_doubled() {
    let db = Arc::new(Counting::default());
    start_with(&db);
    let mut first = db.inner.ran();
    let cut = first.iter().position(|one| one.sql.starts_with("INSERT INTO item")).expect("items") + 2_500;
    first.truncate(cut);
    assert!(!marked(&first));
    let held: Vec<Vec<Value>> = first
        .iter()
        .filter(|one| one.sql.starts_with("INSERT INTO item"))
        .map(|one| vec![one.params[1].clone(), one.params[2].clone(), one.params[4].clone()])
        .collect();
    assert_eq!(held.len(), 2_500);
    let db = Arc::new(Counting::default());
    let had = held.len();
    db.inner.answer(Page { columns: Vec::new(), rows: held });
    let fake = start_with(&db);
    let second = db.inner.ran();
    assert!(marked(&second) && fake.wants_afresh());
    assert_eq!(lock(&fake.plugin().core).book.past["2027-01-13"].len(), 6_000);
    let slots = |ran: &[Statement]| -> std::collections::BTreeSet<String> {
        ran.iter().filter(|one| one.sql.starts_with("INSERT INTO item")).map(|one| format!("{:?}", one.params[0])).collect()
    };
    let (first, second) = (slots(&first), slots(&second));
    assert_eq!((first.len(), first.union(&second).count()), (had, 6_000));
}
