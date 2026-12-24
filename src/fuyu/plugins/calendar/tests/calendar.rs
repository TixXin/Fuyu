use std::sync::Arc;

use calendar::{Act, Calendar};
use fuyu_plugin::{Point, Surface};
use fuyu_contracts_planner::calendar_source::Feed;
use fuyu_contracts_planner::todos::{Changed, Listing, Todo, TodosV1};
use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands, Plugin as Installed};
use fuyu_plugin::api::{Caller, Inbound, UserAct, raw};
use fuyu_plugin::view::Action;
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_machine::secrets::{FakeSecrets, Get, Secrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const PLUGIN: &str = "test-plugin";
const NOW: u64 = 1_800_000_000_000;
const MINUTE: u64 = 60_000;
const LINK: &str = "https://example.com/private/work.ics";
const MEET: &str = "https://meet.google.com/abc-defg-hij";

struct World {
    net: Arc<FakeNet>,
    timer: Arc<FakeTimer>,
    secrets: Arc<FakeSecrets>,
    shell: Arc<FakeShellIntegration>,
}

impl World {
    fn new() -> Self {
        Self { net: Arc::default(), timer: Arc::default(), secrets: Arc::default(), shell: Arc::default() }
    }

    fn holding(self) -> Self {
        self.secrets.put(PLUGIN, "cal-1", LINK);
        self
    }

    fn fake(&self) -> Fake<Calendar> {
        Fake::<Calendar>::new()
            .manifest(CARGO)
            .serve::<NetV1>(self.net.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
    }

    fn answer(&self, body: &str) {
        self.net.answer(vec![
            Chunk::Head { status: 200, url: LINK.to_owned(), headers: Vec::new(), not_modified: false, validators: Default::default() },
            Chunk::Text { text: body.to_owned() },
            Chunk::End { bytes: body.len() as u64 },
        ]);
    }

    fn secret(&self, name: &str) -> Option<String> {
        let caller = Caller { path: vec![PLUGIN.into()], ..Caller::default() };
        let get = Get { name: name.to_owned(), plugin: None };
        pollster(self.secrets.get(caller, get)).ok().map(|secret| secret.value)
    }
}

fn pollster<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

fn source() -> Value {
    json!({ "sources": [{ "id": "cal-1", "kind": "ics", "name": "工作", "url": "", "host": "example.com" }] })
}

fn stamp(ms: u64) -> String {
    let day = calendar::civil::date_string(calendar::civil::day_of(ms as i64)).replace('-', "");
    format!("{day}T{}00Z", calendar::civil::clock(ms as i64).replace(':', ""))
}

fn event(uid: &str, title: &str, start: u64, extra: &str) -> String {
    let end = start + 30 * MINUTE;
    format!("BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{title}\r\nDTSTART:{}\r\nDTEND:{}\r\n{extra}END:VEVENT\r\n", stamp(start), stamp(end))
}

fn feed(events: &[String]) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}END:VCALENDAR\r\n", events.concat())
}

fn standup(start: u64) -> String {
    feed(&[event("standup", "站会", start, &format!("LOCATION:{MEET}\r\n"))])
}

fn page() -> Surface {
    Surface::page("main")
}

fn due(id: &str, at: u64) -> Due {
    Due { id: id.to_owned(), seq: 1, due_ms: at as i64, fired_ms: at as i64, missed: false }
}

fn shows(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|text| text.contains(wanted))
}

#[test]
fn nothing_added_reads_nothing_and_sets_no_timer() {
    let world = World::new();
    let mut fake = world.fake().start();
    let texts = fake.texts(&page());
    assert!(shows(&texts, "还没有日历"), "{texts:?}");
    assert!(world.net.asked().is_empty());
    assert!(!world.timer.set_ids().iter().any(|id| id == "refresh"));
}

#[test]
fn a_meeting_goes_to_the_bar_then_the_banner_and_joins() {
    let world = World::new().holding();
    let start = NOW + 20 * MINUTE;
    world.answer(&standup(start));
    let mut fake = world.fake().state(source()).start();
    assert!(shows(&fake.texts(&page()), "站会"));
    assert!(fake.trail("meeting").is_none());
    assert!(world.timer.set_ids().iter().any(|id| id == "next"));

    fake.pass(10 * MINUTE);
    fake.emit(TimerV1::due(), &due("next", fake.now()));
    let trail = fake.trail("meeting").expect("on the bar");
    assert_eq!(trail.text, "站会");
    assert!(fake.banner("meeting").is_none());

    fake.pass(9 * MINUTE);
    fake.emit(TimerV1::due(), &due("next", fake.now()));
    let banner = fake.banner("meeting").expect("banner");
    assert_eq!((banner.title.as_str(), banner.body.as_str()), ("站会", "1 分钟后"));
    fake.click(&Surface::new(Point::Banner, "meeting"), "立即加入");
    assert_eq!(world.shell.opened(), [MEET]);
}

#[test]
fn one_meeting_is_reminded_once_even_after_the_plugin_stops() {
    let world = World::new().holding();
    let start = NOW + MINUTE;
    world.answer(&standup(start));
    let mut fake = world.fake().state(source()).start();
    assert!(fake.banner("meeting").is_some());
    let saved = fake.stop();

    world.answer(&standup(start));
    let again = world.fake().state(saved).start();
    assert!(again.banner("meeting").is_none());
}

#[test]
fn a_failed_round_keeps_what_was_read_and_says_so_after_three() {
    let world = World::new().holding();
    world.answer(&standup(NOW + 120 * MINUTE));
    let mut fake = world.fake().state(source()).start();
    for round in 1..=3u64 {
        fake.pass(15 * MINUTE);
        fake.emit(TimerV1::due(), &due("refresh", fake.now()));
        assert_eq!(fake.banner("health").is_some(), round >= 3, "round {round}");
    }
    let texts = fake.texts(&page());
    assert!(shows(&texts, "站会"), "{texts:?}");
    assert!(shows(&texts, "连不上服务器"), "{texts:?}");
    let banner = fake.banner("health").unwrap();
    assert!(banner.title.contains("工作"));
    assert!(!banner.body.contains("example.com"));
}

#[test]
fn a_clock_turned_forward_and_back_reads_again_and_is_not_stuck() {
    let world = World::new().holding();
    let start = NOW + 120 * MINUTE;
    world.answer(&standup(start));
    let mut ahead = world.fake().state(source()).at(NOW + 3 * 86_400_000).start();
    let saved = ahead.stop();
    assert_eq!(world.net.asked().len(), 1);

    world.answer(&standup(start));
    let mut back = world.fake().state(saved).start();
    assert_eq!(world.net.asked().len(), 2);
    assert!(shows(&back.texts(&page()), "站会"));
    assert!(back.plugin().fetched_ms <= NOW as i64);
}

#[test]
fn a_new_time_zone_reads_again_and_moves_the_shown_time() {
    let world = World::new().holding();
    let start = NOW + 60 * MINUTE;
    world.answer(&standup(start));
    let mut fake = world.fake().state(source()).start();
    assert!(shows(&fake.texts(&page()), "17:00"));

    world.answer(&standup(start));
    fake.emit(TimerV1::clock(), &Now { unix_ms: NOW as i64, utc_offset_minutes: 540 });
    assert_eq!(world.net.asked().len(), 2);
    assert!(shows(&fake.texts(&page()), "18:00"), "{:?}", fake.texts(&page()));
}

#[test]
fn adding_reads_first_and_keeps_the_link_out_of_the_saved_state() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.click(&page(), "添加工作日历");
    fake.fill(&page(), "service", "google");
    fake.fill(&page(), "url", LINK);
    world.answer(&standup(NOW + 60 * MINUTE));
    fake.click(&page(), "测试并添加");

    let id = fake.plugin().sources[0].id.clone();
    assert_eq!(world.secret(&id).as_deref(), Some(LINK));
    assert!(shows(&fake.texts(&page()), "站会"));
    let saved = fake.stop().to_string();
    assert!(!saved.contains("private/work"), "{saved}");
}

#[test]
fn a_link_that_cannot_be_read_is_not_added() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.click(&page(), "添加工作日历");
    fake.fill(&page(), "service", "google");
    fake.fill(&page(), "url", LINK);
    fake.click(&page(), "测试并添加");
    assert!(fake.plugin().sources.is_empty());
    let texts = fake.texts(&page());
    assert!(shows(&texts, "连不上服务器"), "{texts:?}");
}

#[test]
fn public_holidays_subscribe_from_the_empty_page_and_removing_forgets_the_link() {
    let world = World::new();
    let mut fake = world.fake().start();
    world.answer(&feed(&[]));
    fake.click(&page(), "订阅中国大陆节假日");
    assert_eq!(world.net.asked()[0].url, "https://calendars.icloud.com/holidays/cn_zh.ics");
    let id = fake.plugin().sources[0].id.clone();
    assert!(world.secret(&id).is_some());

    fake.click(&page(), "管理日历");
    let name = "删除日历：中国大陆";
    fake.click(&page(), name);
    fake.click(&page(), "确认删除");
    assert!(fake.plugin().sources.is_empty());
    assert!(world.secret(&id).is_none());
    assert!(!world.timer.set_ids().iter().any(|id| id == "refresh"));
}

#[test]
fn a_locked_keychain_is_said_and_refresh_tries_again() {
    let world = World::new().holding();
    world.secrets.set_unreadable(true);
    let mut fake = world.fake().state(source()).start();
    assert!(world.net.asked().is_empty());
    assert!(shows(&fake.texts(&page()), "钥匙串"));

    world.secrets.set_unreadable(false);
    world.answer(&standup(NOW + 60 * MINUTE));
    fake.click(&page(), "刷新");
    assert!(shows(&fake.texts(&page()), "站会"));
}

#[test]
fn without_any_calendar_the_month_and_timed_todos_still_work() {
    let world = World::new();
    let mut fake = world.fake().start();
    let asked = fake.calls().iter().find(|call| call.service == "todos/v1" && call.method == "list").expect("asks for todos").id;
    let todo = |id: &str, title: &str, date: &str| Todo { id: id.into(), title: title.into(), date: date.into(), ..Todo::default() };
    let listing = Listing {
        date: "2027-01-15".into(),
        todos: vec![todo("a", &format!("16:05 评审 {MEET}"), "2027-01-15")],
        scheduled: vec![todo("b", "交报告", "2027-01-16")],
        active: None,
    };
    fake.reply(asked, &listing);
    let texts = fake.texts(&page());
    for wanted in ["还没有日历", "评审", "交报告"] {
        assert!(shows(&texts, wanted), "{wanted}: {texts:?}");
    }
    assert!(!shows(&texts, "meet.google.com"), "{texts:?}");
    let trail = fake.trail("meeting").expect("a timed todo counts down");
    assert_eq!(trail.text, "评审");
    assert!(world.net.asked().is_empty());
}

#[test]
fn long_day_names_reach_the_grid_whole_and_the_grid_shortens_them() {
    let world = World::new().holding();
    let mut fake = world.fake().state(source()).start();
    let drawn = format!("{:?}", fake.render(&page()));
    for name in ["世界艾滋病日", "国际残疾人日", "澳门回归纪念日"] {
        assert!(drawn.contains(&format!("text: \"{name}\"")), "{name}: {drawn}");
    }
}

#[test]
fn a_very_full_week_still_draws() {
    let world = World::new().holding();
    let events: Vec<String> = (0..300u64)
        .map(|n| event(&format!("e{n}"), &format!("日程 {n}"), NOW + (n % 140) * 60 * MINUTE, &format!("LOCATION:{MEET}\r\n")))
        .collect();
    world.answer(&feed(&events));
    let mut fake = world.fake().state(source()).start();
    for range in ["sevenDays", "week", "twoDays"] {
        fake.act(&page(), UserAct { action: Action::of(&Act::Range), value: Some(range.into()), ..UserAct::default() });
        assert!(shows(&fake.texts(&page()), "日程"), "{range}");
    }
}

#[test]
fn the_old_list_of_sources_reads_as_it_is() {
    let old: Value = serde_json::from_str(include_str!("samples/calendar-sources.json")).expect("sample");
    let world = World::new();
    let mut fake = world.fake().state(json!({ "sources": old })).start();
    let kinds: Vec<&str> = fake.plugin().sources.iter().map(|source| source.kind.as_str()).collect();
    assert_eq!(kinds, ["ics", "caldav", "microsoftGraph"]);
    assert_eq!(fake.plugin().sources[1].calendars[0].color.as_deref(), Some("#3366ff"));
    let texts = fake.texts(&page());
    assert!(shows(&texts, "找不到保存的密码或链接"), "{texts:?}");
}

#[test]
fn the_evening_before_a_holiday_is_said_once() {
    let world = World::new().holding();
    let holiday = "BEGIN:VEVENT\r\nUID:h\r\nSUMMARY:春节（休）\r\nDTSTART;VALUE=DATE:20270116\r\nDTEND;VALUE=DATE:20270119\r\nEND:VEVENT\r\n";
    world.answer(&feed(&[holiday.to_owned()]));
    let mut fake = world.fake().state(source()).at(NOW + 4 * 60 * MINUTE).start();
    let banner = fake.banner("eve").expect("eve");
    assert_eq!((banner.title.as_str(), banner.body.as_str()), ("明天起春节放假", "共 3 天"));
    let saved = fake.stop();
    world.answer(&feed(&[holiday.to_owned()]));
    let again = world.fake().state(saved).at(NOW + 5 * 60 * MINUTE).start();
    assert!(again.banner("eve").is_none());
}

#[test]
fn changed_todos_are_read_again() {
    let world = World::new();
    let mut fake = world.fake().start();
    let asked = |fake: &Fake<Calendar>| fake.calls().iter().filter(|call| call.method == "list").count();
    let before = asked(&fake);
    fake.emit(TodosV1::changed(), &Changed::default());
    assert_eq!(asked(&fake), before + 1);
}

#[test]
fn a_chosen_number_of_minutes_is_used() {
    let world = World::new().holding();
    world.answer(&standup(NOW + 20 * MINUTE));
    let fake = world.fake().state(source()).setting("remindMinutes", 30).start();
    assert!(fake.trail("meeting").is_some());
}

fn from_a_plugin() -> Value {
    let event = json!({ "uid": "s1", "title": "值班交接", "startMs": NOW + 20 * MINUTE, "endMs": NOW + 50 * MINUTE, "meetingLink": MEET, "calendar": "排班" });
    json!({ "held": { "plugin:@a/shifts/shifts": { "events": [event], "owner": "@a/shifts", "name": "排班" } } })
}

fn installed(on: bool) -> Vec<Installed> {
    let plugin = |id: &str, on: bool| Installed { id: id.into(), title: id.into(), on };
    vec![plugin("@fuyu/calendar", true), plugin("@a/shifts", on)]
}

#[test]
fn a_calendar_leaves_with_the_plugin_that_added_it() {
    let world = World::new();
    let commands = Arc::new(FakeCommands::default());
    commands.set_plugins(installed(true));
    let mut fake = world.fake().serve::<CommandsV1>(commands.clone()).state(from_a_plugin()).setting("remindMinutes", 30).start();
    assert!(shows(&fake.texts(&page()), "值班交接"));
    assert!(fake.trail("meeting").is_some());

    commands.set_plugins(installed(false));
    fake.emit(CommandsV1::changed(), &());
    assert!(fake.trail("meeting").is_none());
    assert!(!shows(&fake.texts(&page()), "值班交接"));
    assert!(!fake.stop().to_string().contains("值班交接"));
}

#[test]
fn a_plugin_removed_while_the_calendar_slept_is_noticed_at_start() {
    let world = World::new();
    let commands = Arc::new(FakeCommands::default());
    commands.set_plugins(installed(true)[..1].to_vec());
    let fake = world.fake().serve::<CommandsV1>(commands).state(from_a_plugin()).setting("remindMinutes", 30).start();
    assert!(fake.plugin().held.is_empty());
    assert!(fake.trail("meeting").is_none());
}

#[test]
fn an_empty_answer_about_plugins_takes_nothing_away() {
    let world = World::new();
    let commands = Arc::new(FakeCommands::default());
    let fake = world.fake().serve::<CommandsV1>(commands).state(from_a_plugin()).start();
    assert_eq!(fake.plugin().held.len(), 1);
}

#[test]
fn with_only_plugin_calendars_the_quarter_hour_round_still_runs() {
    let world = World::new();
    let mut fake = world.fake().start();
    let refresh = |world: &World| world.timer.set_ids().iter().any(|id| id == "refresh");
    assert!(!refresh(&world));
    let feed = Feed { id: "shifts".into(), name: "排班".into(), ..Feed::default() };
    let call = Inbound::Call { id: 900, service: "calendar.source/v1".into(), method: "put".into(), body: raw(&feed).expect("feed"), caller: vec!["@a/shifts".into()] };
    fake.send(call);
    fake.emit(TimerV1::due(), &due("inbox", fake.now()));
    assert!(refresh(&world));
    assert_eq!(fake.plugin().fetched_ms, NOW as i64);

    fake.pass(15 * MINUTE);
    fake.emit(TimerV1::due(), &due("refresh", fake.now()));
    assert_eq!(fake.plugin().fetched_ms, fake.now() as i64);
    let saved = fake.stop();

    let later = World::new();
    let again = later.fake().state(saved).at(NOW + 60 * MINUTE).start();
    assert_eq!(again.plugin().fetched_ms, again.now() as i64);
    assert!(refresh(&later));
    assert!(later.net.asked().is_empty());
}

#[test]
fn every_text_is_there_in_both_languages() {
    fuyu_plugin::fake::assert_texts(<Calendar as fuyu_plugin::Plugin>::TEXT);
}
