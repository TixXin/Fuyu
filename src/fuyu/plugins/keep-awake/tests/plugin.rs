use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_contracts_agents::keep_awake::{PHONE_LEASE_MS, Phone};
use fuyu_contracts_agents::{Session, Status};
use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands, Plugin as Installed};
use fuyu_plugin::api::{Inbound, UserAct};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::Action;
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_machine::power::{Awake, PowerV1, Source};
use keep_awake::{Act, BANNER, HEADER, KeepAwake, PAGE};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const MINUTE: u64 = 60_000;
const BRIDGE: &str = "@fuyu/mobile-bridge";

fn new() -> Fake<KeepAwake> {
    Fake::new().manifest(CARGO).serve::<TimerV1>(Arc::new(FakeTimer::default()))
}

fn always() -> Fake<KeepAwake> {
    new().setting("agentKeepAwakeScope", "always").start()
}

fn header() -> Surface {
    Surface::new(Point::Header, HEADER)
}

fn grant(fake: &mut Fake<KeepAwake>, since_ms: u64) -> usize {
    fake.emit(PowerV1::awake(), &Awake { held: true, since_ms, problem: None })
}

fn pick(fake: &mut Fake<KeepAwake>, preset: &str) {
    let act = UserAct { action: Action::of(&Act::Pick), value: Some(json!([preset])), ..UserAct::default() };
    fake.act(&header(), act);
}

fn phone(fake: &mut Fake<KeepAwake>, connected: bool, keep_awake: bool) {
    let body = serde_json::value::to_raw_value(&Phone { connected, keep_awake }).unwrap();
    let (service, method) = ("keep-awake/v1".to_owned(), "phone".to_owned());
    fake.send(Inbound::Call { id: 900_000, service, method, body, caller: vec![BRIDGE.to_owned()] });
}

fn session(status: Status, updated_ms: u64) -> Session {
    Session { id: "s".into(), status, updated_ms, ..Session::default() }
}

fn asked(fake: &Fake<KeepAwake>) -> Vec<u64> {
    fake.calls().iter().filter(|call| call.method == "sessions").map(|call| call.id).collect()
}

fn answer(fake: &mut Fake<KeepAwake>, status: Status) -> usize {
    let asked = asked(fake);
    let now = fake.now();
    for id in &asked {
        fake.reply(*id, &[session(status, now)]);
    }
    asked.len()
}

fn no_agents(fake: &mut Fake<KeepAwake>) {
    while let Some(id) = asked(fake).first() {
        fake.fail(*id, "not-ready", "nobody provides agents/v1");
    }
}

fn ring(fake: &mut Fake<KeepAwake>, id: &str) {
    let now = i64::try_from(fake.now()).unwrap();
    fake.emit(TimerV1::due(), &Due { id: id.into(), seq: 1, due_ms: now, fired_ms: now, missed: false });
}

fn line(fake: &mut Fake<KeepAwake>) -> String {
    fake.texts(&Surface::new(Point::Settings, PAGE)).first().cloned().unwrap_or_default()
}

#[test]
fn a_timer_holds_until_it_ends_and_counts_down() {
    assert_texts(KeepAwake::TEXT);
    let mut fake = new().start();
    assert_eq!(line(&mut fake), "未开启防休眠");
    pick(&mut fake, "half");
    assert_eq!(line(&mut fake), "正在请系统保持唤醒");
    assert_eq!(grant(&mut fake, 1), 1);
    assert_eq!(line(&mut fake), "手动防休眠 · 剩余 30 分钟");
    fake.pass(29 * MINUTE + 1);
    assert_eq!(line(&mut fake), "手动防休眠 · 剩余 不足 1 分钟");
    ring(&mut fake, "tick");
    assert_eq!(grant(&mut fake, 1), 1);
    fake.pass(MINUTE);
    ring(&mut fake, "manual");
    assert_eq!(grant(&mut fake, 1), 0);
    assert_eq!(line(&mut fake), "未开启防休眠");
}

#[test]
fn the_time_left_is_written_as_the_old_app_did() {
    let mut fake = new().start();
    pick(&mut fake, "two");
    grant(&mut fake, 1);
    assert_eq!(line(&mut fake), "手动防休眠 · 剩余 2 小时");
    fake.pass(30 * MINUTE);
    assert_eq!(line(&mut fake), "手动防休眠 · 剩余 1 小时 30 分");
    pick(&mut fake, "always");
    assert_eq!(grant(&mut fake, 1), 1);
    assert_eq!(line(&mut fake), "手动防休眠中（持续）");
    pick(&mut fake, "off");
    assert_eq!(grant(&mut fake, 1), 0);
}

#[test]
fn a_refusal_puts_the_switch_back_and_says_why() {
    let mut fake = new().start();
    pick(&mut fake, "hour");
    fake.emit(PowerV1::awake(), &Awake { held: false, since_ms: 1, problem: Some("no".into()) });
    let shown = fake.texts(&Surface::new(Point::Settings, PAGE));
    assert!(shown.iter().any(|text| text == "系统没让保持唤醒：no"), "{shown:?}");
    assert_eq!(line(&mut fake), "未开启防休眠");
    assert_eq!(grant(&mut fake, 1), 0);
}

#[test]
fn a_running_agent_counts_only_with_a_phone_by_default() {
    let mut fake = new().start();
    fake.emit(AgentsV1::sessions(), &vec![session(Status::Working, 0)]);
    assert_eq!(answer(&mut fake, Status::Working), 0);
    phone(&mut fake, true, false);
    assert_eq!(answer(&mut fake, Status::Waiting), 1);
    assert_eq!(grant(&mut fake, 1), 1);
    assert_eq!(line(&mut fake), "Agent 活跃自动防休眠中");
    phone(&mut fake, false, false);
    assert_eq!(grant(&mut fake, 1), 0);
}

#[test]
fn a_connected_phone_can_ask_alone_and_is_gone_when_it_stops_telling() {
    let mut fake = new().start();
    phone(&mut fake, true, true);
    no_agents(&mut fake);
    fake.emit(PowerV1::source(), &Source { battery: true });
    assert_eq!(grant(&mut fake, 1), 1);
    assert_eq!(line(&mut fake), "手机连着，防休眠中");
    fake.pass(MINUTE);
    phone(&mut fake, true, true);
    fake.pass(PHONE_LEASE_MS - 1);
    ring(&mut fake, "tick");
    assert_eq!(grant(&mut fake, 1), 1);
    fake.pass(1);
    ring(&mut fake, "phone");
    assert_eq!(grant(&mut fake, 1), 0);
}

fn bridge(commands: &FakeCommands, on: bool) {
    commands.set_plugins(vec![Installed { id: BRIDGE.into(), on, ..Installed::default() }]);
}

#[test]
fn a_phone_is_gone_with_the_plugin_that_told_of_it() {
    let commands = Arc::new(FakeCommands::default());
    bridge(&commands, true);
    let mut fake = new().serve::<CommandsV1>(commands.clone()).start();
    pick(&mut fake, "always");
    phone(&mut fake, true, true);
    answer(&mut fake, Status::Working);
    fake.emit(CommandsV1::changed(), &());
    answer(&mut fake, Status::Working);
    assert_eq!(grant(&mut fake, 1), 3);
    bridge(&commands, false);
    fake.emit(CommandsV1::changed(), &());
    answer(&mut fake, Status::Working);
    assert_eq!(grant(&mut fake, 1), 1);
    phone(&mut fake, true, true);
    answer(&mut fake, Status::Working);
    assert_eq!(grant(&mut fake, 1), 1);
    bridge(&commands, true);
    phone(&mut fake, true, true);
    assert_eq!(grant(&mut fake, 1), 2);
    commands.set_plugins(Vec::new());
    fake.emit(CommandsV1::changed(), &());
    no_agents(&mut fake);
    assert_eq!(grant(&mut fake, 1), 1);
}

#[test]
fn an_old_list_of_plugins_does_not_end_a_phone_told_of_later() {
    let mut fake = new().start();
    phone(&mut fake, true, true);
    let old = fake.calls().iter().find(|call| call.method == "plugins").unwrap().id;
    phone(&mut fake, true, true);
    fake.reply(old, &Vec::<Installed>::new());
    assert_eq!(grant(&mut fake, 1), 1);
    let last = fake.calls().iter().find(|call| call.method == "plugins").unwrap().id;
    fake.fail(last, "not-ready", "Fuyu is closing");
    assert_eq!(grant(&mut fake, 1), 1);
}

#[test]
fn the_battery_drops_only_the_agents_share() {
    let mut fake = always();
    answer(&mut fake, Status::Working);
    answer(&mut fake, Status::Working);
    pick(&mut fake, "hour");
    assert_eq!(grant(&mut fake, 1), 2);
    fake.emit(PowerV1::source(), &Source { battery: true });
    assert_eq!(grant(&mut fake, 1), 1);
    assert_eq!(line(&mut fake), "手动防休眠 · 剩余 1 小时");
    fake.emit(PowerV1::source(), &Source { battery: false });
    answer(&mut fake, Status::Working);
    assert_eq!(grant(&mut fake, 1), 2);
    assert_eq!(line(&mut fake), "Agent 活跃 + 手动剩余 1 小时");
}

#[test]
fn turning_the_agents_off_drops_their_share_and_late_news_cannot_bring_it_back() {
    let mut fake = always();
    pick(&mut fake, "always");
    assert_eq!(answer(&mut fake, Status::Working), 1);
    assert_eq!(grant(&mut fake, 1), 2);
    no_agents(&mut fake);
    assert_eq!(grant(&mut fake, 1), 1);
    fake.emit(AgentsV1::sessions(), &vec![session(Status::Working, u64::MAX)]);
    no_agents(&mut fake);
    assert_eq!(grant(&mut fake, 1), 1);
}

#[test]
fn switching_the_sessions_plugin_off_lets_the_computer_sleep_at_once() {
    let mut fake = always();
    answer(&mut fake, Status::Working);
    answer(&mut fake, Status::Working);
    pick(&mut fake, "always");
    assert_eq!(grant(&mut fake, 1), 2);
    fake.emit(CommandsV1::changed(), &());
    assert_eq!(asked(&fake).len(), 1);
    no_agents(&mut fake);
    assert_eq!(grant(&mut fake, 1), 1);
    assert_eq!(line(&mut fake), "手动防休眠中（持续）");
}

#[test]
fn an_agent_that_vanished_without_a_word_is_noticed() {
    let mut fake = always();
    answer(&mut fake, Status::Working);
    answer(&mut fake, Status::Working);
    assert_eq!(grant(&mut fake, 1), 1);
    fake.pass(30_000);
    ring(&mut fake, "tick");
    no_agents(&mut fake);
    assert_eq!(grant(&mut fake, 1), 0);
}

#[test]
fn finished_ended_and_silent_sessions_do_not_count() {
    let mut fake = always();
    answer(&mut fake, Status::Done);
    assert_eq!(grant(&mut fake, 1), 0);
    let now = fake.now();
    let ended = Session { ended: true, ..session(Status::Working, now) };
    let stale = Session { stale: true, ..session(Status::Waiting, now) };
    for quiet in [ended, stale, session(Status::Working, now - 121 * MINUTE)] {
        fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
        let id = asked(&fake)[0];
        fake.reply(id, &[quiet]);
        assert_eq!(grant(&mut fake, 1), 0);
    }
}

#[test]
fn a_session_on_another_computer_counts_as_before() {
    let mut fake = always();
    let id = asked(&fake)[0];
    let far = Session { remote: true, ..session(Status::Working, fake.now()) };
    fake.reply(id, &[far]);
    assert_eq!(grant(&mut fake, 1), 1);
}

#[test]
fn it_waits_quietly_until_somebody_provides_the_sessions() {
    let mut fake = always();
    no_agents(&mut fake);
    ring(&mut fake, "manual");
    fake.pass(10 * MINUTE);
    assert!(asked(&fake).is_empty());
    let shown = fake.texts(&Surface::new(Point::Settings, PAGE));
    assert!(!shown.iter().any(|text| text.contains("系统没让")), "{shown:?}");
    assert_eq!(line(&mut fake), "未开启防休眠");
    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    assert_eq!(answer(&mut fake, Status::Working), 1);
    assert_eq!(grant(&mut fake, 1), 1);
}

#[test]
fn a_refused_agents_share_is_not_asked_for_over_and_over() {
    let mut fake = always();
    answer(&mut fake, Status::Working);
    fake.emit(PowerV1::awake(), &Awake { held: false, since_ms: 1, problem: Some("no".into()) });
    answer(&mut fake, Status::Working);
    assert_eq!(grant(&mut fake, 1), 0);
    fake.pass(MINUTE);
    fake.emit(AgentsV1::sessions(), &Vec::<Session>::new());
    answer(&mut fake, Status::Working);
    assert_eq!(grant(&mut fake, 1), 1);
}

#[test]
fn the_screen_setting_changes_a_running_hold_without_a_gap() {
    let mut fake = new().start();
    pick(&mut fake, "always");
    grant(&mut fake, 1);
    fake.change_settings(BTreeMap::from([("agentKeepAwakeDisplay".into(), json!(true))]));
    assert_eq!(line(&mut fake), "手动防休眠中（持续）");
    assert_eq!(grant(&mut fake, 2), 2);
    assert_eq!(grant(&mut fake, 2), 1);
    let shown = fake.texts(&Surface::new(Point::Settings, PAGE));
    assert!(shown.iter().any(|text| text == "屏幕也保持常亮"), "{shown:?}");
}

#[test]
fn a_timer_survives_the_plugin_starting_again_but_not_fuyu() {
    let mut fake = new().start();
    pick(&mut fake, "hour");
    grant(&mut fake, 7);
    let saved: Value = fake.stop();
    let mut same = new().state(saved.clone()).start();
    assert_eq!(grant(&mut same, 7), 1);
    assert_eq!(line(&mut same), "手动防休眠 · 剩余 1 小时");
    let mut other = new().state(saved.clone()).start();
    assert_eq!(grant(&mut other, 8), 1);
    assert_eq!(grant(&mut other, 8), 0);
    assert_eq!(line(&mut other), "未开启防休眠");
    let late = fake.now() + 61 * MINUTE;
    assert_eq!(grant(&mut new().state(saved).at(late).start(), 7), 0);
}

#[test]
fn the_command_turns_an_hour_on_and_off_and_tells() {
    let mut fake = new().start();
    assert_eq!(fake.serves(), ["keep-awake/v1"]);
    fake.command("hour");
    assert!(fake.banner(BANNER).is_none());
    grant(&mut fake, 1);
    assert_eq!(fake.banner(BANNER).unwrap().title, "手动防休眠 · 剩余 1 小时");
    fake.command("hour");
    assert_eq!(fake.banner(BANNER).unwrap().title, "防休眠已关闭");
    assert_eq!(grant(&mut fake, 1), 0);
}

#[test]
fn the_header_button_is_named_after_the_state() {
    let mut fake = new().start();
    pick(&mut fake, "hour");
    grant(&mut fake, 1);
    let tree = serde_json::to_string(&fake.render(&header())).unwrap();
    assert!(tree.contains("防休眠 · 手动防休眠 · 剩余 1 小时"), "{tree}");
}

#[test]
fn every_surface_passes_the_ui_checks_in_both_languages() {
    for locale in LOCALES {
        let mut fake = new().setting("agentKeepAwakeScope", "always").locale(locale).start();
        let surfaces = [header(), Surface::new(Point::Settings, PAGE)];
        for surface in &surfaces {
            fake.audit(surface);
        }
        pick(&mut fake, "two");
        grant(&mut fake, 1);
        fake.emit(AgentsV1::sessions(), &vec![session(Status::Working, 0)]);
        answer(&mut fake, Status::Working);
        grant(&mut fake, 1);
        for surface in &surfaces {
            fake.audit(surface);
        }
        fake.emit(PowerV1::awake(), &Awake { held: false, since_ms: 2, problem: Some("x".repeat(400)) });
        for surface in &surfaces {
            fake.audit(surface);
        }
    }
}

#[test]
fn closing_the_lid_is_said_to_be_stronger() {
    for (locale, word) in [("zh", "盖子"), ("en", "lid")] {
        let mut fake = new().locale(locale).start();
        for surface in [header(), Surface::new(Point::Settings, PAGE)] {
            let tree = serde_json::to_string(&fake.render(&surface)).unwrap();
            assert!(tree.contains(word), "{tree}");
            fake.audit(&surface);
        }
        for key in ["agentKeepAwake", "agentKeepAwakeOnBattery"] {
            let line = CARGO.lines().find(|line| line.contains(&format!("key = \"{key}\""))).expect("the setting");
            assert!(line.contains(word), "{line}");
        }
    }
}
