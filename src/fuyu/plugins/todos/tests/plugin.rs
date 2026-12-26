use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_planner::holidays::{FakeHolidays, HolidaysV1};
use fuyu_contracts_planner::notes::{FakeNotes, NotesV1};
use fuyu_contracts_search::source::{FakeSources, Held, Run, SearchSourceV1};
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::Action;
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::timer::{Acted, Due, Now, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb, Page, Statement, Value};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use todos::{Act, Todos};

const CARGO: &str = include_str!("../Cargo.toml");
const HOUR: u64 = 3_600_000;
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

    fn start(&mut self, at: u64) -> Fake<Todos> {
        self.fake(at).start()
    }

    fn searched(&mut self, at: u64, search: &Arc<FakeSources>) -> Fake<Todos> {
        self.fake(at).serve::<SearchSourceV1>(search.clone()).start()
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
}

fn type_in(fake: &mut Fake<Todos>, text: &str) {
    fake.submit(&page(), "new", text);
}

fn rows(fake: &mut Fake<Todos>) -> String {
    fake.row_texts(&page(), "todos", 0, 100).join(" | ")
}

fn timers(fake: &Fake<Todos>, method: &str) -> Vec<serde_json::Value> {
    fake.calls().iter().filter(|call| call.service == "timer/v1" && call.method == method).map(|call| call.body.clone()).collect()
}

fn latest(fake: &Fake<Todos>, part: &str) -> serde_json::Value {
    let found = timers(fake, "at").into_iter().rev().find(|body| body["id"].as_str().is_some_and(|id| id.contains(part)));
    found.unwrap_or_else(|| panic!("no timer {part}"))
}

fn tab(fake: &mut Fake<Todos>, id: &str) {
    let act = UserAct { action: Action::of(&Act::Tab), list: None, row: None, value: Some(id.into()) };
    fake.act(&page(), act);
}

#[test]
fn texts_match_in_both_languages() {
    assert_texts(Todos::TEXT);
}

#[test]
fn a_todo_is_added_ticked_and_counted_on_the_bar() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    assert!(fake.texts(&page()).iter().any(|text| text == "今天还很轻"));
    type_in(&mut fake, "买牛奶");
    type_in(&mut fake, "写周报");
    assert!(rows(&mut fake).contains("买牛奶"));
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("2".to_owned()));
    fake.click(&page(), "完成 买牛奶");
    assert!(!rows(&mut fake).contains("买牛奶"));
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("1".to_owned()));
}

#[test]
fn what_was_written_is_read_back_after_a_restart() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "第一件 #家里 !1");
    type_in(&mut fake, "第二件 @明天");
    drop(fake);
    let mut fake = world.start(NOW + HOUR);
    let listed = rows(&mut fake);
    assert!(listed.contains("第一件") && listed.contains("家里") && listed.contains("高"), "{listed}");
    tab(&mut fake, "upcoming");
    assert!(fake.row_texts(&page(), "upcoming", 0, 10).join(" ").contains("第二件"));
}

#[test]
fn nothing_is_written_before_the_file_is_read() {
    let mut fake = Fake::<Todos>::new().manifest(CARGO).at(NOW).start();
    fake.command("add");
    assert!(fake.texts(&page()).iter().any(|text| text == "正在读待办"));
    let asked: Vec<&str> = fake.calls().iter().filter(|call| call.service == "db/v1").map(|call| call.method.as_str()).collect();
    assert_eq!(asked, ["open"]);
}

#[test]
fn a_new_day_saves_the_old_one_as_markdown_with_the_note() {
    let mut world = World::new();
    world.notes.put(TODAY, "今天的笔记");
    let mut fake = world.start(NOW);
    type_in(&mut fake, "交房租 !1");
    fake.pass(DAY);
    world.notes.set_today("2027-01-16");
    fake.emit(TimerV1::due(), &Due { id: "day".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false });
    let file = world.fs.file("C:/Users/test/todo/2027-01-15.md").expect("saved");
    let text = String::from_utf8(file).expect("utf-8");
    assert_eq!(text, "- [ ] [!高] 交房租\n\n今天的笔记");
    assert!(rows(&mut fake).contains("交房租"));
}

#[test]
fn a_clock_set_back_returns_to_today_with_everything() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "拨钟前");
    drop(fake);
    let mut fake = world.start(NOW + 3 * DAY);
    type_in(&mut fake, "拨快时记的");
    drop(fake);
    let mut fake = world.start(NOW + HOUR);
    let listed = rows(&mut fake);
    assert!(listed.contains("拨钟前") && listed.contains("拨快时记的"), "{listed}");
    tab(&mut fake, "history");
    assert!(fake.rows(&page(), "days", 0, 10).is_empty());
    let next = latest(&fake, "day");
    assert_eq!(next["atMs"].as_i64(), Some(todos::day::wall("2027-01-16", 0, 0, 480).expect("instant")));
}

#[test]
fn a_timed_todo_is_armed_and_the_notice_button_ticks_it() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "17:00 开会");
    let due = latest(&fake, "#due");
    assert_eq!(due["atMs"].as_i64(), Some(i64::try_from(NOW + HOUR).expect("time")));
    assert_eq!(due["notice"]["title"], "17:00 开会");
    assert_eq!(due["notice"]["body"], "时间到了");
    assert_eq!(due["notice"]["actions"][0]["label"], "完成");
    let id = due["id"].as_str().expect("id").to_owned();
    fake.emit(TimerV1::acted(), &Acted { id: id.clone(), action: "done".into() });
    assert!(!rows(&mut fake).contains("开会"));
    assert!(timers(&fake, "cancel").iter().any(|body| body["id"] == id.as_str()));
}

#[test]
fn a_new_time_zone_arms_the_reminders_again() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "23:00 睡觉");
    let before = latest(&fake, "#due")["atMs"].as_i64().expect("time");
    let clock = Now { unix_ms: i64::try_from(NOW).expect("time"), utc_offset_minutes: 420 };
    fake.emit(TimerV1::clock(), &clock);
    let after = latest(&fake, "#due")["atMs"].as_i64().expect("time");
    assert_eq!(after - before, 3_600_000);
}

#[test]
fn a_removed_todo_can_be_brought_back() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "会删掉的");
    let id = fake.rows(&page(), "todos", 0, 5)[0].id.clone();
    fake.tap(&page(), &id);
    fake.click(&page(), "删除");
    fake.click(&page(), "确定删除？");
    assert!(fake.texts(&page()).iter().any(|text| text == "今天还很轻"));
    let act = UserAct { action: Action::of(&Act::Undo), list: None, row: None, value: None };
    fake.act(&page(), act);
    assert!(rows(&mut fake).contains("会删掉的"));
}

#[test]
fn the_detail_form_sets_a_deadline_and_a_repeat() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "交材料");
    let id = fake.rows(&page(), "todos", 0, 5)[0].id.clone();
    fake.tap(&page(), &id);
    fake.fill(&page(), "deadline", TODAY);
    fake.fill(&page(), "repeat", "weekly");
    fake.fill(&page(), "weekdays", serde_json::json!([5]));
    fake.submit(&page(), "subtask", "打印");
    assert!(latest(&fake, "deadline:")["notice"]["title"] == "待办今天截止");
    fake.click(&page(), "返回");
    let listed = rows(&mut fake);
    assert!(listed.contains("今天截止") && listed.contains("0/1"), "{listed}");
}

#[test]
fn focus_time_runs_while_a_todo_is_in_progress() {
    let mut world = World::new();
    world.settings.push(("focusTimerEnabled", true.into()));
    let mut fake = world.start(NOW);
    type_in(&mut fake, "读书");
    fake.click(&page(), "开始 读书");
    assert_eq!(timers(&fake, "after").last().expect("armed")["millis"], 25 * 60_000);
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("读书".to_owned()));
    fake.pass(10 * 60_000);
    fake.click(&page(), "停下 读书");
    assert!(rows(&mut fake).contains("专注 10 分"));
}

#[test]
fn the_digest_is_written_once_and_replaced_after() {
    let mut world = World::new();
    world.notes.put(TODAY, "早上记的");
    let mut fake = world.start(NOW);
    type_in(&mut fake, "洗车");
    fake.command("digest");
    fake.command("digest");
    assert!(fake.banner("digest").is_some_and(|banner| banner.title == "待办摘要已写入"));
    assert_eq!(today_note(&world.notes), "早上记的\n\n[16:00] 待办摘要：未完成 1 条\n- 洗车");
}

fn today_note(notes: &FakeNotes) -> String {
    use std::task::{Context, Poll, Waker};

    use fuyu_contracts_planner::notes::{Ask, Notes};

    let mut future = notes.get(Default::default(), Ask::default());
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Ok(daily)) => daily.note,
        _ => String::new(),
    }
}

#[test]
fn the_history_shows_the_note_of_the_day() {
    let mut world = World::new();
    world.notes.put(TODAY, "那天记的");
    let mut fake = world.start(NOW);
    type_in(&mut fake, "那天的事");
    drop(fake);
    world.notes.set_today("2027-01-16");
    let mut fake = world.start(NOW + DAY);
    tab(&mut fake, "history");
    fake.tap(&page(), TODAY);
    let shown = fake.texts(&page()).join(" | ");
    assert!(shown.contains("那天记的"), "{shown}");
}

#[test]
fn an_overdue_todo_finished_later_is_not_counted_on_the_bar() {
    let mut world = World::new();
    world.settings = vec![("ringScope", "overdue".into())];
    let mut fake = world.start(NOW);
    type_in(&mut fake, "没做完的");
    drop(fake);
    let fake = world.start(NOW + DAY);
    assert_eq!(fake.trail("todo").map(|trail| trail.text), Some("1".to_owned()));
}

#[test]
fn a_record_that_cannot_be_read_is_left_alone() {
    let mut world = World::new();
    world.kept.items.insert("live:broken".into(), (0, String::new(), 0, "not json".into()));
    let mut fake = world.start(NOW);
    assert!(fake.texts(&page()).iter().any(|text| text.contains("读不懂")));
    type_in(&mut fake, "新的一件");
    drop(fake);
    world.absorb();
    assert!(world.kept.items.contains_key("live:broken"));
}

#[test]
fn a_restart_does_not_start_a_second_focus_countdown() {
    let mut world = World::new();
    world.settings.push(("focusTimerEnabled", true.into()));
    let mut fake = world.start(NOW);
    type_in(&mut fake, "读书");
    fake.click(&page(), "开始 读书");
    let kept = fake.stop();
    drop(fake);
    world.absorb();
    let [items, meta] = world.kept.pages();
    world.db.answer(items);
    world.db.answer(meta);
    let fake = Fake::<Todos>::new()
        .manifest(CARGO)
        .at(NOW + HOUR)
        .state(kept)
        .setting("focusTimerEnabled", true)
        .serve::<DbV1>(world.db.clone())
        .start();
    assert!(timers(&fake, "after").is_empty());
}

#[test]
fn a_time_zone_change_takes_back_reminders_whose_time_has_passed() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "17:00 开会");
    let id = latest(&fake, "#due")["id"].as_str().expect("id").to_owned();
    let clock = Now { unix_ms: i64::try_from(NOW).expect("time"), utc_offset_minutes: 600 };
    fake.emit(TimerV1::clock(), &clock);
    assert!(timers(&fake, "cancel").iter().any(|body| body["id"] == id.as_str()));
}

#[test]
fn more_subtasks_than_one_screen_are_still_listed() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "大事");
    let id = fake.rows(&page(), "todos", 0, 5)[0].id.clone();
    fake.tap(&page(), &id);
    for number in 0..25 {
        fake.submit(&page(), "subtask", &format!("第 {number} 步"));
    }
    assert_eq!(fake.rows(&page(), "subtasks", 0, 30).len(), 25);
}

#[test]
fn only_strong_stages_ring() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "17:00 开会");
    let armed: Vec<String> = timers(&fake, "at").iter().filter_map(|body| body["id"].as_str().map(str::to_owned)).collect();
    assert!(armed.iter().any(|id| id.ends_with("#due")), "{armed:?}");
    assert!(!armed.iter().any(|id| id.ends_with("#approaching") || id.ends_with("#overdue")), "{armed:?}");
}

fn listed(search: &FakeSources) -> Vec<(String, String)> {
    search.items("todos").into_iter().map(|item| (item.title, item.subtitle)).collect()
}

#[test]
fn the_search_gets_the_open_todos_and_then_only_what_changed() {
    let mut world = World::new();
    let search = Arc::new(FakeSources::default());
    let mut fake = world.searched(NOW, &search);
    assert!(search.sources()[0].asks.is_none());
    type_in(&mut fake, "交房租 #家里");
    type_in(&mut fake, "体检 @明天");
    let expected = [("交房租".to_owned(), "家里".to_owned()), ("体检".to_owned(), "计划于 2027-01-16".to_owned())];
    assert_eq!(listed(&search), expected);
    fake.click(&page(), "完成 交房租");
    assert_eq!(listed(&search), expected[1..]);
}

#[test]
fn a_search_that_lost_its_lists_gets_them_again() {
    let mut world = World::new();
    let search = Arc::new(FakeSources::default());
    let mut fake = world.searched(NOW, &search);
    type_in(&mut fake, "洗车");
    search.forget();
    fake.emit(SearchSourceV1::wanted(), &());
    assert_eq!(listed(&search), [("洗车".to_owned(), String::new())]);
    search.forget();
    type_in(&mut fake, "买菜");
    type_in(&mut fake, "浇花");
    assert_eq!(listed(&search).len(), 3);
}

#[test]
fn picking_a_search_result_shows_its_page() {
    let mut world = World::new();
    let search = Arc::new(FakeSources::default());
    let mut fake = world.searched(NOW, &search);
    type_in(&mut fake, "体检 @明天");
    let id = search.items("todos")[0].id.clone();
    let run =
        |item: &str| Run { run: 7, plugin: "@fuyu/todos".into(), source: "todos".into(), item: item.into(), ..Run::default() };
    fake.emit(SearchSourceV1::run(), &run(&id));
    let ran = search.ran().pop().expect("a report");
    assert_eq!((ran.run, ran.page.as_str(), ran.problem), (7, "main", None));
    assert!(fake.row_texts(&page(), "upcoming", 0, 10).join(" ").contains("体检"));
    fake.emit(SearchSourceV1::run(), &run("gone"));
    assert_eq!(search.ran().pop().and_then(|ran| ran.problem), Some("这条待办已经不在了".to_owned()));
}

#[test]
fn a_restart_with_the_same_list_does_not_hand_it_over_again() {
    let mut world = World::new();
    let mut fake = world.start(NOW);
    type_in(&mut fake, "洗车");
    let change = fake.calls().iter().rfind(|call| call.method == "change").expect("a change");
    let mark = change.body["mark"].as_str().expect("mark").to_owned();
    drop(fake);
    let mut fake = world.start(NOW + HOUR);
    let register = fake.calls().iter().find(|call| call.method == "register").expect("registered").id;
    fake.reply(register, &Held { mark, count: 1 });
    assert!(!fake.calls().iter().any(|call| call.method == "put"));
}
