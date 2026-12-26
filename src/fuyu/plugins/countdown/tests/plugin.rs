use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use countdown::model::{Calendar, MAX_ITEMS, RepeatRule};
use countdown::remind;
use countdown::{Act, BAR, Countdown, ISLAND_LIST, MANAGE, MANAGE_LIST, PAGE, WIDGET};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{Caller, Failure, Frame, Inbound, Out, Point, Surface, UserAct};
use fuyu_plugin::fake::{Fake, LOCALES};
use fuyu_plugin::view::Action;
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1};
use fuyu_system_data::db::{Changes, Close, Db, DbV1, Execute, Open, Opened, Page, Query, Statement, Transaction, Value};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, Format, ImageV1, Info};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");
const NOW_BEFORE_9: u64 = 1_800_000_000_000 - 8 * 3_600_000;
const NOW_AFTER_9: u64 = 1_800_000_000_000;

fn page() -> Surface {
    Surface::page(PAGE)
}

fn manage() -> Surface {
    Surface::new(Point::Settings, MANAGE)
}

fn widget() -> Surface {
    Surface::new(Point::Widget, WIDGET)
}

#[derive(Default)]
struct MemDbInner {
    items: BTreeMap<String, (i64, String)>,
    meta: BTreeMap<String, String>,
    fail_open: bool,
    fail_write: bool,
    set_aside: Option<String>,
    extra_corrupt_rows: usize,
}

#[derive(Default)]
struct MemDb(Mutex<MemDbInner>);

impl MemDb {
    fn fail_open(&self, on: bool) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).fail_open = on;
    }

    fn fail_write(&self, on: bool) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).fail_write = on;
    }

    fn set_aside(&self, path: Option<&str>) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).set_aside = path.map(str::to_owned);
    }

    fn add_corrupt(&self, count: usize) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).extra_corrupt_rows = count;
    }

    fn apply_stmt(inner: &mut MemDbInner, stmt: &Statement) {
        let text = |idx: usize| match stmt.params.get(idx) {
            Some(Value::Text(s)) => s.clone(),
            _ => String::new(),
        };
        let int = |idx: usize| match stmt.params.get(idx) {
            Some(Value::Integer(n)) => *n,
            _ => 0,
        };
        if stmt.sql.starts_with("INSERT INTO item") {
            inner.items.insert(text(0), (int(1), text(2)));
        } else if stmt.sql.starts_with("DELETE FROM item") {
            inner.items.remove(&text(0));
        } else if stmt.sql.starts_with("INSERT INTO meta") {
            inner.meta.insert(text(0), text(1));
        }
    }
}

impl Db for MemDb {
    fn open(&self, _caller: Caller, _req: Open) -> fuyu_plugin::api::BoxFuture<'_, Result<Opened, Failure>> {
        Box::pin(async move {
            let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.fail_open {
                return Err(Failure::new("io", "db locked"));
            }
            Ok(Opened { db: 1, set_aside: inner.set_aside.clone() })
        })
    }

    fn execute(&self, _caller: Caller, req: Execute) -> fuyu_plugin::api::BoxFuture<'_, Result<Changes, Failure>> {
        Box::pin(async move {
            let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if inner.fail_write && !req.statement.sql.starts_with("CREATE TABLE") {
                return Err(Failure::new("io", "disk full"));
            }
            Self::apply_stmt(&mut inner, &req.statement);
            Ok(Changes { changes: 1, last_insert_rowid: 1 })
        })
    }

    fn transaction(&self, _caller: Caller, req: Transaction) -> fuyu_plugin::api::BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        Box::pin(async move {
            let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let is_schema = req.statements.iter().all(|s| s.sql.starts_with("CREATE TABLE"));
            if inner.fail_write && !is_schema {
                return Err(Failure::new("io", "disk full"));
            }
            let mut out = Vec::new();
            for stmt in &req.statements {
                Self::apply_stmt(&mut inner, stmt);
                out.push(Changes { changes: 1, last_insert_rowid: 1 });
            }
            Ok(out)
        })
    }

    fn close(&self, _caller: Caller, _req: Close) -> fuyu_plugin::api::BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { Ok(()) })
    }

    fn query(&self, _caller: Caller, req: Query, out: Out<Page>) -> fuyu_plugin::api::BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let rows = if req.statement.sql.contains("FROM item") {
                let mut entries: Vec<(String, i64, String)> =
                    inner.items.iter().map(|(id, (ord, data))| (id.clone(), *ord, data.clone())).collect();
                entries.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
                let mut rows: Vec<Vec<Value>> = entries
                    .into_iter()
                    .map(|(id, ord, data)| vec![Value::Text(id), Value::Integer(ord), Value::Text(data)])
                    .collect();
                for idx in 0..inner.extra_corrupt_rows {
                    rows.push(vec![Value::Text(format!("bad-{idx}")), Value::Integer(999), Value::Text("{bad".into())]);
                }
                rows
            } else {
                inner.meta.iter().map(|(k, v)| vec![Value::Text(k.clone()), Value::Text(v.clone())]).collect()
            };
            out.send(&Page { columns: Vec::new(), rows })
        })
    }
}

struct World {
    db: Arc<MemDb>,
    fs: Arc<FakeFs>,
    image: Arc<FakeImage>,
    timer: Arc<FakeTimer>,
    legacy: Arc<FakeLegacy>,
    island: Arc<FakeIsland>,
    locale: &'static str,
    now: u64,
    offset: i32,
    settings: Vec<(&'static str, serde_json::Value)>,
}

impl World {
    fn new() -> Self {
        Self {
            db: Arc::default(),
            fs: Arc::default(),
            image: Arc::default(),
            timer: Arc::default(),
            legacy: Arc::default(),
            island: Arc::default(),
            locale: "zh-CN",
            now: NOW_AFTER_9,
            offset: 480,
            settings: Vec::new(),
        }
    }

    fn start(&self) -> Fake<Countdown> {
        let mut fake = Fake::<Countdown>::new()
            .manifest(CARGO)
            .locale(self.locale)
            .at(self.now)
            .utc_offset(self.offset)
            .serve::<DbV1>(self.db.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<IslandV1>(self.island.clone());
        for (k, v) in &self.settings {
            fake = fake.setting(k, v.clone());
        }
        fake.start()
    }
}

fn act(fake: &mut Fake<Countdown>, surface: &Surface, action: Act) {
    fake.act(surface, UserAct { action: Action::of(&action), ..UserAct::default() });
}

fn clear_all(fake: &mut Fake<Countdown>) {
    let ids: Vec<String> = fake.plugin().book.items.iter().map(|i| i.id.clone()).collect();
    for id in ids {
        act(fake, &manage(), Act::Remove(id));
    }
}

#[test]
fn sample_empty_restore_and_restart_persistence() {
    let world = World::new();
    let mut fake = world.start();
    assert!(fake.plugin().book.sample);
    assert_eq!(fake.plugin().book.items.len(), 3);
    assert!(fake.texts(&page()).iter().any(|t| t == "当前为示例倒数日"));

    clear_all(&mut fake);
    assert!(fake.plugin().book.items.is_empty());
    assert!(!fake.plugin().book.sample);
    assert!(fake.texts(&page()).iter().any(|t| t == "还没有日期"));
    assert!(fake.trail(BAR).is_none());

    let saved = fake.stop();
    let mut restarted = world.start();
    assert!(restarted.plugin().book.items.is_empty());
    assert!(!restarted.plugin().book.sample);
    assert!(saved.is_object());

    restarted.click(&page(), "载入示例");
    assert!(restarted.plugin().book.sample);
    assert_eq!(restarted.plugin().book.items.len(), 3);
}

#[test]
fn add_edit_pin_reorder_delete_and_undo_flow() {
    let world = World::new();
    let mut fake = world.start();
    clear_all(&mut fake);

    fake.fill(&manage(), "title", "Trip");
    fake.fill(&manage(), "date", "2027-02-01");
    fake.click(&manage(), "添加");
    assert_eq!(fake.plugin().book.items.len(), 1);
    assert!(fake.plugin().book.items[0].pinned);

    fake.fill(&manage(), "title", "Birthday");
    fake.fill(&manage(), "date", "1995-03-10");
    fake.fill(&manage(), "kind", "anniversary");
    fake.fill(&manage(), "repeat", "year");
    fake.click(&manage(), "添加");
    assert_eq!(fake.plugin().book.items.len(), 2);

    let second_id = fake.plugin().book.items[1].id.clone();
    fake.pick_row(&manage(), MANAGE_LIST, &[second_id.as_str()], "置顶");
    assert!(fake.plugin().book.items[1].pinned);
    assert!(!fake.plugin().book.items[0].pinned);

    fake.pick_row(&manage(), MANAGE_LIST, &[second_id.as_str()], "上移");
    assert_eq!(fake.plugin().book.items[0].id, second_id);

    fake.pick_row(&manage(), MANAGE_LIST, &[second_id.as_str()], "编辑");
    fake.fill(&manage(), "title", "Mom Birthday");
    fake.click(&manage(), "保存");
    assert_eq!(fake.plugin().book.items[0].title, "Mom Birthday");

    fake.pick_row(&manage(), MANAGE_LIST, &[second_id.as_str()], "删除");
    assert_eq!(fake.plugin().book.items.len(), 1);
    let toast_id = format!("del-{}", fake.plugin().screen.removals);
    assert!(fake.toast(&manage(), &toast_id).is_some());
    fake.undo(&manage(), &toast_id);
    assert_eq!(fake.plugin().book.items.len(), 2);
    assert_eq!(fake.plugin().book.items[0].title, "Mom Birthday");

    fake.pick_row(&manage(), MANAGE_LIST, &[second_id.as_str()], "删除");
    let toast_id2 = format!("del-{}", fake.plugin().screen.removals);
    fake.expire(&manage(), &toast_id2);
    assert_eq!(fake.plugin().book.items.len(), 1);
}

#[test]
fn lunar_and_repeat_form_rules_and_bounds() {
    let world = World::new();
    let mut fake = world.start();
    clear_all(&mut fake);

    fake.fill(&manage(), "date", "1850-01-01");
    fake.fill(&manage(), "calendar", "lunar");
    assert!(fake.texts(&manage()).iter().any(|t| t.contains("1900–2100")));
    assert_eq!(fake.plugin().screen.draft.as_ref().map(|d| d.calendar), Some(Calendar::Solar));

    fake.fill(&manage(), "date", "2025-07-29");
    fake.fill(&manage(), "calendar", "lunar");
    let draft = fake.plugin().screen.draft.as_ref().expect("draft");
    assert_eq!(draft.calendar, Calendar::Lunar);
    assert!(draft.lunar.leap);
    assert_eq!(draft.lunar.month, 6);

    fake.fill(&manage(), "lunar_year", 2026.0);
    let draft = fake.plugin().screen.draft.as_ref().expect("draft");
    assert!(!draft.lunar.leap);

    fake.fill(&manage(), "repeat", "month");
    assert!(fake.texts(&manage()).iter().any(|t| t.contains("只支持公历")));

    fake.fill(&manage(), "title", "闰六月纪念");
    fake.fill(&manage(), "repeat", "year");
    fake.click(&manage(), "添加");
    assert_eq!(fake.plugin().book.items[0].calendar, Calendar::Lunar);

    fake.fill(&manage(), "calendar", "solar");
    fake.fill(&manage(), "repeat", "none");
    fake.fill(&manage(), "date", "2027-01-22");
    fake.fill(&manage(), "repeat", "week");
    let draft = fake.plugin().screen.draft.as_ref().expect("draft");
    assert_eq!(draft.date, "2027-01-15");
    assert!(!draft.weekdays.is_empty());

    fake.fill(&manage(), "weekdays", json!([]));
    assert!(fake.texts(&manage()).iter().any(|t| t.contains("至少选一天")));
    fake.fill(&manage(), "weekdays", json!([1, 5]));
    fake.fill(&manage(), "title", "Weekly Sync");
    fake.click(&manage(), "添加");
    assert_eq!(fake.plugin().book.items[1].repeat_rule, Some(RepeatRule::Week { weekdays: vec![1, 5] }));

    fake.fill(&manage(), "repeat", "month");
    fake.fill(&manage(), "date", "2027-01-31");
    assert!(fake.texts(&manage()).iter().any(|t| t.contains("当月最后一天")));
}

#[test]
fn collapsed_bar_styles_targets_and_past_hide() {
    let mut world = World::new();
    world.settings = vec![
        ("barStyle", json!("days")),
        ("barTarget", json!("pinned")),
        ("showInBar", json!(true)),
    ];
    let mut fake = world.start();
    clear_all(&mut fake);

    fake.fill(&manage(), "title", "Far Pin");
    fake.fill(&manage(), "date", "2027-02-15");
    fake.click(&manage(), "添加");
    fake.fill(&manage(), "title", "Near");
    fake.fill(&manage(), "date", "2027-01-20");
    fake.click(&manage(), "添加");

    let trail = fake.trail(BAR).expect("bar");
    assert_eq!(trail.text, "31天");
    assert!(trail.icon.is_none());
    assert!(trail.name.contains("Far Pin"));

    fake.change_settings(BTreeMap::from([("barStyle".into(), json!("icon"))]));
    let trail = fake.trail(BAR).expect("bar icon");
    assert!(trail.icon.is_some());
    assert_eq!(trail.text, "31天");

    fake.change_settings(BTreeMap::from([("barStyle".into(), json!("title")), ("barTarget".into(), json!("nearest"))]));
    let trail = fake.trail(BAR).expect("bar title");
    assert_eq!(trail.text, "Near 5天");

    fake.change_settings(BTreeMap::from([("showInBar".into(), json!(false))]));
    assert!(fake.trail(BAR).is_none());

    clear_all(&mut fake);
    fake.fill(&manage(), "title", "Old");
    fake.fill(&manage(), "date", "2027-01-01");
    fake.click(&manage(), "添加");
    fake.change_settings(BTreeMap::from([("showInBar".into(), json!(true)), ("pastMode".into(), json!("hide"))]));
    assert!(fake.trail(BAR).is_none());
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|t| t.contains("已按设置隐藏")));
    assert!(!texts.iter().any(|t| t == "还没有日期"));
}

#[test]
fn background_image_validation_apply_and_clear() {
    let world = World::new();
    let mut fake = world.start();
    clear_all(&mut fake);

    fake.fill(&manage(), "title", "Beach");
    fake.fill(&manage(), "date", "2027-03-01");
    fake.click(&manage(), "添加");
    let id = fake.plugin().book.items[0].id.clone();

    fake.pick_row(&manage(), MANAGE_LIST, &[id.as_str()], "编辑");
    world.image.set_info(Info { width: 2000, height: 1000, format: Format::Png, size: 600_000 });
    fake.fill(&manage(), "bg_path", "C:/pics/huge.png");
    assert!(fake.plugin().book.items[0].bg_path.is_none());
    assert!(fake.texts(&manage()).iter().any(|t| t.contains("500 KB")));

    world.image.set_info(Info { width: 1200, height: 800, format: Format::Png, size: 100_000 });
    fake.fill(&manage(), "bg_path", "C:/pics/beach.png");
    assert!(fake.plugin().book.items[0].bg_path.is_some());
    assert_eq!(world.image.runs().len(), 1);
    let tree = fake.render(&page());
    let json = serde_json::to_string(&tree).expect("json");
    assert!(json.contains("data:backgrounds/"));

    fake.fill(&manage(), "bg_clear", json!(null));
    assert!(fake.plugin().book.items[0].bg_path.is_none());
}

#[test]
fn reminders_clock_jump_and_midnight_rollover() {
    let mut world = World::new();
    world.now = NOW_BEFORE_9;
    world.settings = vec![
        ("remindOnDay", json!(true)),
        ("remindAhead", json!(true)),
        ("aheadDays", json!(1)),
        ("remindTime", json!("09:30")),
    ];
    let mut fake = world.start();
    clear_all(&mut fake);

    fake.fill(&manage(), "title", "Today Event");
    fake.fill(&manage(), "date", "2027-01-15");
    fake.click(&manage(), "添加");
    let today_id = fake.plugin().book.items[0].id.clone();

    let expected_timer = remind::timer_id("2027-01-15", &today_id);
    assert!(world.timer.set_ids().contains(&remind::MIDNIGHT.to_owned()));
    assert!(world.timer.set_ids().contains(&expected_timer));
    assert!(!fake.plugin().book.reminded.has("2027-01-15", &today_id));

    let due = Due { id: expected_timer.clone(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &due);
    assert!(fake.plugin().book.reminded.has("2027-01-15", &today_id));

    let restarted = world.start();
    assert!(restarted.plugin().book.reminded.has("2027-01-15", &today_id));

    let clock = Now { unix_ms: NOW_AFTER_9 as i64, utc_offset_minutes: -600 };
    assert_eq!(fake.emit(TimerV1::clock(), &clock), 1);
    assert_eq!(fake.trail(BAR).map(|t| t.text), Some("1天".to_owned()));
}

#[test]
fn db_open_failure_damaged_warning_and_write_failure_keeps_form() {
    let world = World::new();
    world.db.fail_open(true);
    let mut fake = world.start();
    assert!(!fake.plugin().ready);
    assert!(fake.texts(&page()).iter().any(|t| t.contains("暂时打不开")));

    world.db.fail_open(false);
    world.db.set_aside(Some("countdown.db.bad"));
    world.db.add_corrupt(2);
    fake.click(&page(), "重试");
    assert!(fake.plugin().ready);
    assert!(fake.plugin().book.items.is_empty());
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|t| t.contains("已损坏")));
    assert!(texts.iter().any(|t| t.contains("2 条损坏")));

    world.db.fail_write(true);
    fake.fill(&manage(), "title", "Keep Me");
    fake.fill(&manage(), "date", "2027-04-01");
    fake.click(&manage(), "添加");
    assert!(fake.plugin().book.items.is_empty());
    assert_eq!(fake.plugin().screen.draft.as_ref().map(|d| d.title.as_str()), Some("Keep Me"));
    assert!(fake.texts(&manage()).iter().any(|t| t.contains("保存失败")));

    world.db.fail_write(false);
    fake.click(&manage(), "添加");
    assert_eq!(fake.plugin().book.items.len(), 1);
    assert_eq!(fake.plugin().book.items[0].title, "Keep Me");
}

#[test]
fn calendar_widget_settings_link_full_list_and_english_ui() {
    let mut world = World::new();
    world.locale = "en";
    world.settings = vec![("showDate", json!(true))];
    let mut fake = world.start();

    assert!(fake.texts(&page()).iter().any(|t| t == "Sample dates"));
    assert!(fake.trail(BAR).is_some_and(|t| t.text.ends_with('d')));

    fake.click(&page(), "Calendar");
    let cal_tree = fake.render(&page());
    assert!(serde_json::to_string(&cal_tree).expect("json").contains("Day counter calendar"));
    fake.act(&page(), UserAct { action: Action::of(&Act::CalendarTurn), value: Some(json!("2027-07")), ..UserAct::default() });
    assert_eq!(fake.plugin().screen.calendar_month.as_deref(), Some("2027-07"));
    fake.act(&page(), UserAct { action: Action::of(&Act::CalendarPick), value: Some(json!("2027-07-04")), ..UserAct::default() });
    assert_eq!(fake.plugin().screen.draft.as_ref().map(|d| d.date.as_str()), Some("2027-07-04"));

    fake.click(&page(), "More settings");
    assert_eq!(world.island.settings_asked(), [""]);

    fake.click(&page(), "Back");
    assert!(fake.rows(&page(), ISLAND_LIST, 0, 10).len() == 2);

    let first_widget = fake.texts(&widget());
    assert!(first_widget.iter().any(|t| t == "New Year's Day"));
    act(&mut fake, &widget(), Act::WidgetNext);
    let second_widget = fake.texts(&widget());
    assert!(second_widget.iter().any(|t| t != "New Year's Day"));

    fake.send(Inbound::Render { id: 9999, surface: widget(), frame: Frame { width: 96, height: 98, dark: true } });

    clear_all(&mut fake);
    for i in 0..MAX_ITEMS {
        fake.fill(&manage(), "title", format!("Item {i}"));
        fake.fill(&manage(), "date", "2027-08-01");
        fake.click(&manage(), "Add");
    }
    assert_eq!(fake.plugin().book.items.len(), MAX_ITEMS);
    assert!(fake.texts(&manage()).iter().any(|t| t.contains("up to 200 dates")));
    let first_page = fake.rows(&manage(), MANAGE_LIST, 0, 60);
    assert_eq!(first_page.len(), 60);
    let _ = fake.render(&manage());
    fake.send(Inbound::Render { id: 9998, surface: page(), frame: Frame { width: 280, height: 320, dark: true } });
}

#[test]
fn labels_midnight_rollover_post_remind_edit_and_background_retry() {
    let mut world = World::new();
    world.now = NOW_AFTER_9;
    world.settings = vec![("remindOnDay", json!(true)), ("remindTime", json!("09:00")), ("showDate", json!(true))];
    let mut fake = world.start();
    clear_all(&mut fake);

    fake.fill(&manage(), "title", "Added Late");
    fake.fill(&manage(), "date", "2027-01-15");
    fake.click(&manage(), "添加");
    let late_id = fake.plugin().book.items[0].id.clone();
    assert!(fake.plugin().book.reminded.has("2027-01-15", &late_id));

    fake.fill(&manage(), "title", "Every Day");
    fake.fill(&manage(), "date", "2027-01-15");
    fake.fill(&manage(), "repeat", "week");
    fake.fill(&manage(), "weekdays", json!([1, 2, 3, 4, 5, 6, 7]));
    fake.click(&manage(), "添加");
    assert!(fake.row_texts(&manage(), MANAGE_LIST, 0, 10).iter().any(|t| t.contains("每天")));

    fake.fill(&manage(), "title", "Payday");
    fake.fill(&manage(), "date", "2027-01-05");
    fake.fill(&manage(), "repeat", "month");
    fake.click(&manage(), "添加");
    assert!(fake.row_texts(&manage(), MANAGE_LIST, 0, 10).iter().any(|t| t.contains("每月 5 日")));

    fake.pass(24 * 3_600_000);
    let midnight = Due { id: remind::MIDNIGHT.to_owned(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &midnight);
    assert!(fake.trail(BAR).is_some_and(|t| t.text == "已过1天"));

    world.db.fail_write(true);
    act(&mut fake, &manage(), Act::Pin(late_id.clone()));
    assert!(fake.plugin().screen.write_failed);
    assert!(world.timer.set_for(remind::SAVE_RETRY).is_some());

    world.db.fail_write(false);
    fake.click(&manage(), "重试");
    assert!(!fake.plugin().screen.write_failed);
}

#[test]
fn every_surface_passes_the_shared_checks_from_samples_to_full_and_empty() {
    let bar = Surface::new(Point::Collapsed, BAR);
    let surfaces = [page(), manage(), widget()];
    for locale in LOCALES {
        let mut world = World::new();
        world.locale = locale;
        let mut fake = world.start();
        let audit = |fake: &mut Fake<Countdown>| {
            for surface in &surfaces {
                fake.audit(surface);
            }
            if fake.trail(BAR).is_some() {
                fake.audit(&bar);
            }
        };
        assert!(fake.trail(BAR).is_some());
        audit(&mut fake);
        act(&mut fake, &page(), Act::ShowCalendar);
        audit(&mut fake);
        act(&mut fake, &page(), Act::ShowList);
        clear_all(&mut fake);
        audit(&mut fake);
        for n in 0..MAX_ITEMS {
            let title = format!("{n} {}", (if locale.starts_with("zh") { "长" } else { "w" }).repeat(80));
            fake.fill(&manage(), "title", title);
            act(&mut fake, &manage(), Act::FormSubmit);
        }
        audit(&mut fake);
        world.db.fail_write(true);
        let first = fake.plugin().book.items[0].id.clone();
        act(&mut fake, &manage(), Act::StartEdit(first));
        act(&mut fake, &manage(), Act::FormSubmit);
        audit(&mut fake);

        let mut broken = World::new();
        broken.locale = locale;
        broken.db.fail_open(true);
        let mut closed = broken.start();
        audit(&mut closed);
    }
}
