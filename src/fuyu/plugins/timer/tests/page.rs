use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::{Clock, Level};
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::{Acted, Due, Now, TimerV1};
use serde_json::{Value, json};
use timer::{NEW_INPUT, Timers};

const CARGO: &str = include_str!("../Cargo.toml");
const NOW: u64 = 1_800_000_000_000;

fn page() -> Surface {
    Surface::page("main")
}

fn start() -> Fake<Timers> {
    Fake::<Timers>::new().manifest(CARGO).at(NOW).start()
}

fn asked(fake: &Fake<Timers>, method: &str) -> Vec<Value> {
    fake.calls().iter().filter(|call| call.method == method).map(|call| call.body.clone()).collect()
}

fn answer_the_clock(fake: &mut Fake<Timers>) {
    let asked = fake.calls().iter().find(|call| call.method == "now").expect("the clock was asked").id;
    fake.reply(asked, &Now { unix_ms: 0, utc_offset_minutes: 0 });
}

fn due(id: &str) -> Due {
    Due { id: id.into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false }
}

#[test]
fn a_typed_length_starts_a_countdown_that_the_host_will_ring() {
    assert_texts(Timers::TEXT);
    let mut fake = start();
    fake.submit(&page(), NEW_INPUT, "1:30");
    let set = &asked(&fake, "after")[0];
    assert_eq!((&set["id"], &set["millis"]), (&json!("t1"), &json!(90_000)));
    assert_eq!(set["notice"]["title"], "01:30 的计时到了");
    assert_eq!(set["notice"]["sound"], "complete");
    assert_eq!(fake.take_edits().len(), 1);
    assert_eq!(fake.trail("timer").unwrap().time, Some(Clock::Countdown(NOW + 90_000)));
    assert!(fake.texts(&page()).contains(&"倒计时 · 01:30".to_owned()));

    fake.submit(&page(), NEW_INPUT, "soon");
    assert!(fake.texts(&page()).iter().any(|line| line.starts_with("看不懂")));
    assert!(fake.take_edits().is_empty());
}

#[test]
fn pausing_takes_the_alarm_back_and_resuming_sets_what_is_left() {
    let mut fake = start();
    fake.click(&page(), "1 分钟");
    fake.pass(10_000);
    fake.click(&page(), "暂停");
    assert_eq!(asked(&fake, "cancel"), [json!({"id": "t1"})]);
    assert_eq!(fake.trail("timer"), None);
    fake.pass(600_000);
    fake.click(&page(), "继续");
    assert_eq!(asked(&fake, "after").last().unwrap()["millis"], 50_000);
    fake.click(&page(), "删除");
    assert!(fake.plugin().timers.is_empty());
    assert_eq!(fake.trail("timer"), None);
}

#[test]
fn a_rung_timer_waits_for_an_answer_from_the_page_or_the_notice() {
    let mut fake = start();
    fake.click(&page(), "1 分钟");
    fake.click(&page(), "3 分钟");
    fake.pass(60_000);
    assert_eq!(fake.emit(TimerV1::due(), &due("t1")), 1);
    assert_eq!(fake.trail("timer").unwrap().level, Level::Urgent);
    fake.click(&page(), "再加 5 分钟");
    assert!(!fake.plugin().timers[0].ringing);
    assert_eq!(asked(&fake, "after").last().unwrap()["millis"], 300_000);

    fake.emit(TimerV1::due(), &due("t2"));
    fake.emit(TimerV1::acted(), &Acted { id: "t2".into(), action: "dismiss".into() });
    assert_eq!(fake.plugin().timers.len(), 1);
    fake.emit(TimerV1::due(), &due("t2"));
    assert_eq!(fake.plugin().timers.len(), 1);
}

#[test]
fn after_a_restart_the_running_ones_are_set_again_and_the_missed_ones_wait() {
    let mut first = start();
    first.click(&page(), "1 分钟");
    first.click(&page(), "10 分钟");
    first.click(&page(), "开秒表");
    let state = first.stop();

    let mut again = Fake::<Timers>::new().manifest(CARGO).state(state).at(NOW + 120_000).start();
    assert!(asked(&again, "ensure").is_empty());
    answer_the_clock(&mut again);
    assert!(asked(&again, "after").is_empty());
    let set = asked(&again, "ensure");
    assert_eq!(set.len(), 1);
    assert_eq!((&set[0]["id"], &set[0]["millis"]), (&json!("t2"), &json!(480_000)));
    assert!(again.plugin().timers[0].ringing);
    assert_eq!(again.plugin().recents, [10, 1]);
    assert!(again.texts(&page()).contains(&"再加 5 分钟".to_owned()));
}

#[test]
fn a_countdown_that_ends_before_the_host_answers_is_not_set_again() {
    let mut first = start();
    first.click(&page(), "1 分钟");
    let state = first.stop();

    let mut again = Fake::<Timers>::new().manifest(CARGO).state(state).at(NOW + 59_000).start();
    again.pass(2_000);
    answer_the_clock(&mut again);
    assert!(asked(&again, "ensure").is_empty() && asked(&again, "after").is_empty());
    assert!(again.plugin().timers[0].ringing);
    assert_eq!(again.trail("timer").unwrap().level, Level::Urgent);
}

#[test]
fn twelve_at_once_is_the_limit_and_sound_can_be_off() {
    let mut fake = Fake::<Timers>::new().manifest(CARGO).setting("sound", false).locale("en").start();
    for _ in 0..13 {
        fake.click(&page(), "1 min");
    }
    assert_eq!(fake.plugin().timers.len(), 12);
    assert_eq!(asked(&fake, "after")[0]["notice"]["sound"], Value::Null);
    assert!(fake.texts(&page()).iter().any(|line| line.starts_with("At most")));
}
