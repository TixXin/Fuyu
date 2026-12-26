use std::{
    fs,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use fuyu_system_base::timer::{Action, After, At, Cancel, Due, Every, Notice, event};

use super::*;
use crate::{
    Code,
    clock::ManualClock,
    events::{Recorder, Streams},
    flow::{Heard, begin},
    test_dir::TestDir,
};
use fuyu_system_base::Caller;

const START: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;

#[derive(Default)]
struct Shown {
    log: Mutex<Vec<String>>,
}

impl Shown {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}

impl DueSink for Shown {
    fn due(&self, owner: &str, due: &Due, notice: &Notice) {
        self.log
            .lock()
            .unwrap()
            .push(format!("show {owner} {} {}", due.id, notice.title));
    }

    fn dismiss(&self, owner: &str, id: &str) {
        self.log
            .lock()
            .unwrap()
            .push(format!("dismiss {owner} {id}"));
    }
}

struct Rig {
    dir: TestDir,
    clock: Arc<ManualClock>,
    events: Arc<Recorder>,
    shown: Arc<Shown>,
    timer: Timer,
}

impl Rig {
    fn new(name: &str) -> Self {
        let dir = TestDir::new(name);
        let clock = Arc::new(ManualClock::starting_at(START));
        let events = Arc::new(Recorder::default());
        let shown = Arc::new(Shown::default());
        let timer = open(&dir, &clock, &events, &shown, false);
        Self {
            dir,
            clock,
            events,
            shown,
            timer,
        }
    }

    fn restart(&mut self) {
        self.timer = open(&self.dir, &self.clock, &self.events, &self.shown, false);
    }

    fn pass(&self, ms: i64) -> Vec<String> {
        self.clock.pass(ms);
        self.timer.step();
        self.rang()
    }

    fn rang(&self) -> Vec<String> {
        self.events
            .take()
            .into_iter()
            .filter(|emitted| emitted.event == event::DUE)
            .map(|emitted| format!("{} {}", emitted.owner, emitted.body["id"].as_str().unwrap()))
            .collect()
    }
}

fn open(
    dir: &TestDir,
    clock: &Arc<ManualClock>,
    events: &Arc<Recorder>,
    shown: &Arc<Shown>,
    threaded: bool,
) -> Timer {
    Timer::new(Setup {
        file: Some(dir.join("timer.json")),
        clock: clock.clone(),
        events: events.clone(),
        due: shown.clone(),
        threaded,
        #[cfg(windows)]
        messages: None,
    })
}

fn notice(title: &str) -> Option<Notice> {
    Some(Notice {
        title: title.into(),
        actions: vec![Action {
            id: "open".into(),
            label: "Open".into(),
        }],
        snooze: true,
        ..Notice::default()
    })
}

fn at(id: &str, at_ms: i64) -> At {
    At {
        id: id.into(),
        at_ms,
        notice: None,
    }
}

fn after(id: &str, millis: i64) -> After {
    After {
        id: id.into(),
        millis: millis.unsigned_abs(),
        notice: None,
    }
}

#[test]
fn at_rings_once_at_the_wall_time_and_in_order() {
    let rig = Rig::new("timer-at");
    rig.timer.at("a", at("late", START + 2 * MINUTE)).unwrap();
    rig.timer.at("a", at("soon", START + MINUTE)).unwrap();
    assert_eq!(rig.timer.step(), Some(Duration::from_secs(60)));
    assert!(rig.pass(MINUTE - 1).is_empty());
    assert_eq!(rig.pass(1), ["a soon"]);
    assert_eq!(rig.pass(5 * MINUTE), ["a late"]);
    assert!(rig.pass(5 * MINUTE).is_empty());
    assert_eq!(rig.timer.step(), None);
}

#[test]
fn setting_the_clock_back_does_not_delay_a_countdown_but_setting_it_forward_counts() {
    let rig = Rig::new("timer-clock");
    rig.timer.after("a", after("count", 25 * MINUTE)).unwrap();
    rig.timer.at("a", at("alarm", START + 25 * MINUTE)).unwrap();
    rig.pass(10 * MINUTE);
    rig.clock.set_wall(START - 60 * MINUTE);
    rig.timer.step();
    assert_eq!(rig.pass(15 * MINUTE), ["a count"]);

    rig.timer.after("a", after("count", 25 * MINUTE)).unwrap();
    let now = rig.timer.now().unix_ms;
    rig.clock.set_wall(now + 30 * MINUTE);
    rig.timer.step();
    let rung = rig.rang();
    assert!(rung.contains(&"a count".to_string()), "{rung:?}");
}

#[test]
fn a_jumped_clock_or_a_new_time_zone_is_told_to_plugins_that_wait() {
    let rig = Rig::new("timer-zone");
    rig.timer
        .at("a", at("alarm", START + 600 * MINUTE))
        .unwrap();
    rig.timer.step();
    rig.clock.pass(MINUTE);
    rig.timer.step();
    assert!(rig.events.take().is_empty());
    rig.clock.set_offset(480);
    rig.timer.step();
    let told = rig.events.take();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].event, event::CLOCK);
    assert_eq!(told[0].body["utcOffsetMinutes"], 480);
    rig.clock.set_wall(START + 100 * MINUTE);
    rig.timer.step();
    assert_eq!(rig.events.take().len(), 1);
}

#[test]
fn a_slip_that_passed_while_closed_rings_at_start_and_a_stale_one_shows_nothing() {
    let mut rig = Rig::new("timer-restart");
    let fresh = At {
        notice: notice("fresh"),
        ..at("fresh", START + MINUTE)
    };
    let mut stale = At {
        notice: notice("stale"),
        ..at("stale", START + MINUTE)
    };
    stale.notice.as_mut().unwrap().expires_after_ms = Some(60_000);
    rig.timer.at("a", fresh).unwrap();
    rig.timer.at("a", stale).unwrap();
    rig.clock.pass(10 * MINUTE);
    rig.restart();
    rig.timer.step();
    assert_eq!(rig.shown.take(), ["show a fresh fresh"]);
    let told = rig.events.take();
    let missed: Vec<bool> = told
        .iter()
        .map(|one| one.body["missed"].as_bool().unwrap())
        .collect();
    assert_eq!(missed, [false, true]);
}

#[test]
fn a_countdown_survives_a_restart_even_when_the_clock_was_set_back_meanwhile() {
    let mut rig = Rig::new("timer-count-restart");
    rig.timer.after("a", after("count", 10 * MINUTE)).unwrap();
    rig.clock.set_wall(START - 60 * MINUTE);
    rig.restart();
    assert!(rig.pass(10 * MINUTE - 1).is_empty());
    assert_eq!(rig.pass(1), ["a count"]);
}

#[test]
fn what_a_plugin_could_not_hear_is_kept_and_told_once_when_it_is_back() {
    let mut rig = Rig::new("timer-waiting");
    rig.events.refuse(true);
    rig.timer.at("a", at("one", START + MINUTE)).unwrap();
    rig.timer.at("a", at("two", START + 2 * MINUTE)).unwrap();
    assert!(rig.pass(3 * MINUTE).is_empty());
    rig.restart();
    rig.events.refuse(false);
    rig.timer.resume();
    let told = rig.events.take();
    let seq: Vec<u64> = told
        .iter()
        .map(|one| one.body["seq"].as_u64().unwrap())
        .collect();
    assert_eq!(seq, [1, 2]);
    rig.timer.resume();
    rig.restart();
    rig.timer.resume();
    assert!(rig.events.take().is_empty());
}

#[test]
fn every_rings_once_after_a_sleep_and_is_not_saved() {
    let mut rig = Rig::new("timer-every");
    rig.timer
        .every(
            "a",
            Every {
                id: "tick".into(),
                millis: 5_000,
            },
        )
        .unwrap();
    assert_eq!(rig.pass(5_000), ["a tick"]);
    assert_eq!(rig.pass(60 * MINUTE), ["a tick"]);
    assert!(rig.pass(4_999).is_empty());
    assert_eq!(rig.pass(1), ["a tick"]);
    rig.restart();
    assert!(rig.pass(60 * MINUTE).is_empty());
}

#[test]
fn a_notice_can_be_snoozed_or_answered_only_while_it_rings() {
    let mut rig = Rig::new("timer-notice");
    let slip = At {
        notice: notice("tea"),
        ..at("tea", START + MINUTE)
    };
    rig.timer.at("a", slip).unwrap();
    assert_eq!(
        rig.timer.acted("a", "tea", "open").unwrap_err().code,
        Code::NotFound
    );
    rig.pass(MINUTE);
    rig.shown.take();
    assert_eq!(
        rig.timer.acted("a", "tea", "nope").unwrap_err().code,
        Code::Invalid
    );
    assert_eq!(
        rig.timer.acted("b", "tea", "open").unwrap_err().code,
        Code::NotFound
    );
    rig.restart();
    rig.timer.snooze("a", "tea", 300_000).unwrap();
    assert_eq!(rig.shown.take(), ["dismiss a tea"]);
    assert_eq!(rig.events.take()[0].body["action"], "snooze");
    assert_eq!(rig.pass(5 * MINUTE), ["a tea"]);
    assert_eq!(rig.shown.take(), ["show a tea tea"]);
    rig.timer.acted("a", "tea", "open").unwrap();
    assert_eq!(rig.events.take()[0].body["action"], "open");
    assert_eq!(
        rig.timer.snooze("a", "tea", 1).unwrap_err().code,
        Code::NotFound
    );
}

#[test]
fn cancel_replace_and_release_leave_nothing_behind() {
    let mut rig = Rig::new("timer-cancel");
    rig.timer.at("a", at("x", START + MINUTE)).unwrap();
    rig.timer.at("a", at("x", START + 2 * MINUTE)).unwrap();
    rig.timer.at("b", at("x", START + MINUTE)).unwrap();
    assert_eq!(rig.pass(MINUTE), ["b x"]);
    assert!(rig.timer.cancel("a", &Cancel { id: "x".into() }).unwrap());
    assert!(!rig.timer.cancel("a", &Cancel { id: "x".into() }).unwrap());
    rig.timer
        .at(
            "c",
            At {
                notice: notice("n"),
                ..at("y", START + 2 * MINUTE)
            },
        )
        .unwrap();
    rig.pass(MINUTE);
    rig.shown.take();
    rig.timer.release("c").unwrap();
    assert_eq!(rig.shown.take(), ["dismiss c y"]);
    rig.restart();
    assert!(rig.pass(60 * MINUTE).is_empty());
}

#[test]
fn bad_requests_are_refused() {
    let rig = Rig::new("timer-bad");
    let invalid = |result: Result<()>| assert_eq!(result.unwrap_err().code, Code::Invalid);
    invalid(rig.timer.at("a", at("", START)));
    invalid(rig.timer.at("a", at(&"x".repeat(129), START)));
    invalid(rig.timer.after("a", after("long", i64::MAX)));
    invalid(rig.timer.every(
        "a",
        Every {
            id: "fast".into(),
            millis: 10,
        },
    ));
    invalid(rig.timer.at(
        "a",
        At {
            notice: notice(""),
            ..at("untitled", START)
        },
    ));
    invalid(
        rig.timer
            .cancel("a", &Cancel { id: String::new() })
            .map(drop),
    );
    for n in 0..fuyu_system_base::timer::MAX_TIMERS {
        rig.timer
            .every(
                "a",
                Every {
                    id: n.to_string(),
                    millis: 5_000,
                },
            )
            .unwrap();
    }
    let full = rig.timer.after("a", after("one-more", 1_000)).unwrap_err();
    assert_eq!(full.code, Code::Busy);
    rig.timer
        .every(
            "a",
            Every {
                id: "0".into(),
                millis: 6_000,
            },
        )
        .unwrap();
    rig.timer.after("b", after("other", 1_000)).unwrap();
}

#[test]
fn a_damaged_file_is_reported_and_the_last_good_copy_is_used() {
    let mut rig = Rig::new("timer-damaged");
    rig.timer.at("a", at("kept", START + MINUTE)).unwrap();
    rig.timer.at("a", at("newer", START + MINUTE)).unwrap();
    fs::write(rig.dir.join("timer.json"), b"{").unwrap();
    rig.restart();
    assert_eq!(rig.timer.problem(), Some(Problem::Restored));
    assert_eq!(rig.pass(MINUTE), ["a kept"]);
}

#[test]
fn an_unreadable_file_is_never_overwritten_and_is_merged_once_it_reads_again() {
    let mut rig = Rig::new("timer-unreadable");
    rig.timer.at("a", at("old", START + MINUTE)).unwrap();
    let file = rig.dir.join("timer.json");
    let aside = rig.dir.join("aside");
    fs::rename(&file, &aside).unwrap();
    fs::create_dir(&file).unwrap();
    rig.restart();
    assert_eq!(rig.timer.problem(), Some(Problem::Unreadable));
    let error = rig.timer.at("a", at("new", START + MINUTE)).unwrap_err();
    assert_eq!(error.code, Code::Failed);
    fs::remove_dir(&file).unwrap();
    fs::rename(&aside, &file).unwrap();
    rig.timer.at("a", at("new", START + MINUTE)).unwrap();
    assert_eq!(rig.timer.problem(), None);
    let mut rung = rig.pass(MINUTE);
    rung.sort();
    assert_eq!(rung, ["a new", "a old"]);
}

#[test]
fn a_failed_save_leaves_nothing_in_memory() {
    let rig = Rig::new("timer-readonly");
    rig.timer.at("a", at("first", START + MINUTE)).unwrap();
    fs::create_dir(rig.dir.join("timer.json.tmp")).unwrap();
    assert_eq!(
        rig.timer
            .at("a", at("second", START + MINUTE))
            .unwrap_err()
            .code,
        Code::Failed
    );
    fs::remove_dir(rig.dir.join("timer.json.tmp")).unwrap();
    assert_eq!(rig.pass(MINUTE), ["a first"]);
}

#[test]
fn the_thread_runs_only_while_there_is_something_to_wait_for() {
    let dir = TestDir::new("timer-thread");
    let events = Arc::new(Recorder::default());
    let timer = Timer::new(Setup {
        file: None,
        clock: Arc::new(crate::clock::SystemClock),
        events: events.clone(),
        due: Arc::new(Shown::default()),
        threaded: true,
        #[cfg(windows)]
        messages: Some(Arc::default()),
    });
    assert!(!timer.is_running());
    let soon = timer.now().unix_ms + 150;
    let started = Instant::now();
    timer.at("a", at("real", soon)).unwrap();
    assert!(timer.is_running());
    let mut rung = Vec::new();
    while rung.is_empty() && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
        rung = events.take();
    }
    assert_eq!(rung.len(), 1);
    assert!(started.elapsed() >= Duration::from_millis(100));
    while timer.is_running() && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!timer.is_running());
    drop(dir);
}

#[cfg(windows)]
#[test]
fn waking_up_and_a_set_clock_are_heard_at_once() {
    use windows::Win32::{
        Foundation::WPARAM,
        UI::WindowsAndMessaging::{
            PBT_APMRESUMEAUTOMATIC, SendMessageW, WM_POWERBROADCAST, WM_TIMECHANGE,
        },
    };

    let clock = Arc::new(ManualClock::starting_at(START));
    let events = Arc::new(Recorder::default());
    let messages = Arc::new(crate::window::Messages::default());
    let timer = Timer::new(Setup {
        file: None,
        clock: clock.clone(),
        events: events.clone(),
        due: Arc::new(Shown::default()),
        threaded: true,
        messages: Some(messages.clone()),
    });
    let hears = |id: &str, message: u32, kind: u32, change: &dyn Fn()| {
        std::thread::sleep(Duration::from_millis(300));
        change();
        let window = messages.open().unwrap();
        unsafe { SendMessageW(window.handle(), message, Some(WPARAM(kind as usize)), None) };
        let sent = Instant::now();
        while sent.elapsed() < PATIENT_CAP / 2 {
            let rung = events.take();
            if rung
                .iter()
                .any(|one| one.event == event::DUE && one.body["id"] == id)
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    };
    timer.at("a", at("far", START + 600 * MINUTE)).unwrap();
    timer.after("a", after("slept", 60 * MINUTE)).unwrap();
    assert!(hears(
        "slept",
        WM_POWERBROADCAST,
        PBT_APMRESUMEAUTOMATIC,
        &|| clock.pass(61 * MINUTE)
    ));
    timer.at("a", at("set", START + 300 * MINUTE)).unwrap();
    assert!(hears("set", WM_TIMECHANGE, 0, &|| clock
        .set_wall(START + 301 * MINUTE)));
}

#[test]
fn the_contract_reaches_the_timer_under_the_callers_name() {
    use fuyu_system_base::timer::TimerV1;
    use fuyu_system_base::{Contract, Failure, Parts};
    use std::task::{Context, Poll, Waker};

    let rig = Rig::new("timer-wire");
    let dir = TestDir::new("timer-wire-service");
    let timer = Arc::new(open(&dir, &rig.clock, &rig.events, &rig.shown, false));
    let wire = TimerV1::serve(Arc::new(TimerService {
        timer: timer.clone(),
        streams: Streams::default(),
        sleep: Arc::new(|_| Box::pin(std::future::ready(()))),
    }));
    let call = |method: &str, body: &str| {
        let caller = Caller::of(&Arc::from("plugin-a"));
        let mut future = wire.call(caller, method, body.as_bytes().to_vec(), Parts::default());
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(answer) => answer,
            Poll::Pending => panic!("still pending"),
        }
    };
    call("after", r#"{"id":"x","millis":1000}"#).unwrap();
    assert!(call("now", "null").unwrap().starts_with(br#"{"unixMs":"#));
    rig.clock.pass(1000);
    timer.step();
    assert_eq!(rig.rang(), ["plugin-a x"]);
    assert_eq!(call("cancel", r#"{"id":"x"}"#).unwrap(), b"false");
    let bad = call("every", r#"{"id":"x","millis":1}"#).unwrap_err();
    assert!(bad.is(Failure::BAD_PARAMS));
}

#[test]
fn a_ring_waits_for_its_plugin_to_listen_and_then_reaches_only_it() {
    let dir = TestDir::new("timer-streams");
    let clock = Arc::new(ManualClock::starting_at(START));
    let streams = Streams::default();
    let timer = Arc::new(Timer::new(Setup {
        file: Some(dir.path().join("timers.json")),
        clock: clock.clone(),
        events: Arc::new(streams.clone()),
        due: Arc::new(Shown::default()),
        threaded: false,
        #[cfg(windows)]
        messages: None,
    }));
    let service = TimerService {
        timer: timer.clone(),
        streams,
        sleep: Arc::new(|_| Box::pin(std::future::ready(()))),
    };
    timer.after("a", after("one", 1000)).unwrap();
    clock.pass(1000);
    timer.step();

    let (mine, theirs) = (Heard::default(), Heard::default());
    let mut other = service.due(Caller::of(&Arc::from("b")), theirs.out());
    assert!(begin(&mut other).is_pending());
    let mut flow = service.due(Caller::of(&Arc::from("a")), mine.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(mine.take()[0]["id"], "one");
    assert!(theirs.take().is_empty());

    drop(flow);
    timer.after("a", after("two", 1000)).unwrap();
    clock.pass(1000);
    timer.step();
    assert!(mine.take().is_empty());
}

#[test]
fn a_queued_ring_stays_on_disk_until_the_reader_confirms_it() {
    use fuyu_system_base::{Out, Parts};

    let dir = TestDir::new("timer-confirm");
    let clock = Arc::new(ManualClock::starting_at(START));
    let streams = Streams::default();
    let open_timer = || Arc::new(Timer::new(Setup {
        file: Some(dir.join("timer.json")),
        clock: clock.clone(),
        events: Arc::new(streams.clone()),
        due: Arc::new(Shown::default()),
        threaded: false,
        #[cfg(windows)]
        messages: None,
    }));
    let timer = open_timer();
    timer.after("a", after("tea", 1_000)).unwrap();
    let service = |timer| TimerService {
        timer,
        streams: streams.clone(),
        sleep: Arc::new(|_| Box::pin(std::future::ready(()))),
    };
    let caller = Caller::of(&Arc::from("a"));
    let waiting = Arc::new(Mutex::new(Vec::new()));
    let pending = Arc::clone(&waiting);
    let out = Out::new(Parts::confirming(move |_, done| {
        pending.lock().unwrap().push(done.unwrap());
    }));
    let mut flow = service(timer.clone()).due(caller.clone(), out);
    assert!(begin(&mut flow).is_pending());
    clock.pass(1_000);
    timer.step();
    timer.resume();
    assert_eq!(waiting.lock().unwrap().len(), 1);
    drop((flow, timer));
    let heard = Heard::default();
    for expected in [1, 0] {
        let mut flow = service(open_timer()).due(caller.clone(), heard.out());
        assert!(begin(&mut flow).is_pending());
        assert_eq!(heard.take().len(), expected);
    }
}

#[test]
fn a_missed_ring_survives_the_same_id_being_set_again_at_start() {
    for stepped in [false, true] {
        let mut rig = Rig::new(&format!("timer-again-{stepped}"));
        let slip = At {
            notice: notice("tea"),
            ..at("tea", START + MINUTE)
        };
        rig.timer.at("a", slip.clone()).unwrap();
        rig.restart();
        rig.events.refuse(true);
        rig.clock.pass(5 * MINUTE);
        if stepped {
            rig.timer.step();
        }
        let again = At {
            at_ms: START + 60 * MINUTE,
            ..slip
        };
        rig.timer.at("a", again).unwrap();
        assert_eq!(rig.shown.take(), ["show a tea tea"], "stepped {stepped}");
        rig.events.refuse(false);
        rig.timer.resume();
        assert_eq!(rig.rang(), ["a tea"], "stepped {stepped}");
        rig.timer.snooze("a", "tea", 1_000).unwrap();
        assert!(rig.pass(2_000).is_empty(), "the newer time wins");
        assert_eq!(rig.pass(60 * MINUTE), ["a tea"]);
    }
}

#[test]
fn cancel_still_drops_what_was_not_heard() {
    let rig = Rig::new("timer-cancel-unheard");
    rig.events.refuse(true);
    rig.timer.at("a", at("one", START + MINUTE)).unwrap();
    rig.pass(2 * MINUTE);
    assert!(rig.timer.cancel("a", &Cancel { id: "one".into() }).unwrap());
    rig.events.refuse(false);
    rig.timer.resume();
    assert!(rig.events.take().is_empty());
}

#[test]
fn ensure_sets_only_what_is_not_there_any_more() {
    let rig = Rig::new("timer-ensure");
    assert!(rig.timer.ensure("a", after("tea", MINUTE)).unwrap());
    assert!(!rig.timer.ensure("a", after("tea", 10 * MINUTE)).unwrap());
    assert_eq!(rig.pass(MINUTE), ["a tea"]);
    assert!(rig.timer.ensure("a", after("tea", MINUTE)).unwrap());

    let slip = At {
        notice: notice("egg"),
        ..at("egg", START + 3 * MINUTE)
    };
    rig.timer.at("a", slip).unwrap();
    rig.events.refuse(true);
    rig.clock.pass(10 * MINUTE);
    rig.shown.take();
    assert!(!rig.timer.ensure("a", after("egg", 20)).unwrap());
    assert_eq!(rig.shown.take(), ["show a egg egg"]);
    rig.events.refuse(false);
    rig.timer.resume();
    assert!(!rig.timer.ensure("a", after("egg", 20)).unwrap());
    assert!(rig.shown.take().is_empty());
}

#[test]
fn a_failed_release_stops_ringing_and_retries_without_reviving_old_timers() {
    let mut rig = Rig::new("timer-release-retry");
    rig.events.refuse(true);
    let bell = |id, at_ms| At { notice: notice(id), ..at(id, at_ms) };
    rig.timer.at("a", bell("shown", START)).unwrap();
    rig.timer.at("a", bell("soon", START + MINUTE)).unwrap();
    rig.timer.at("a", bell("later", START + 3 * MINUTE)).unwrap();
    rig.timer.at("b", at("saved", START)).unwrap();
    rig.timer.at("b", at("other", START + MINUTE)).unwrap();
    assert_eq!(rig.shown.take(), ["show a shown shown"]);
    let blocked = rig.dir.join("timer.json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert_eq!(rig.timer.release("a").unwrap_err().code, Code::Failed);
    assert_eq!(rig.shown.take(), ["dismiss a shown"]);
    rig.events.refuse(false);
    rig.timer.resume();
    assert_eq!(rig.rang(), ["b saved"]);
    assert!(rig.pass(MINUTE).is_empty());
    assert!(rig.shown.take().is_empty());
    fs::remove_dir(blocked).unwrap();
    assert_eq!(rig.pass(0), ["b other"]);
    rig.restart();
    assert!(rig.pass(3 * MINUTE).is_empty());
    assert!(rig.shown.take().is_empty());
}

#[test]
fn a_release_while_unreadable_also_discards_the_saved_timers_when_the_file_returns() {
    let mut rig = Rig::new("timer-release-unreadable");
    rig.timer.at("a", at("silenced", START + MINUTE)).unwrap();
    rig.timer.at("b", at("other", START + MINUTE)).unwrap();
    let file = rig.dir.join("timer.json");
    let aside = rig.dir.join("aside");
    fs::rename(&file, &aside).unwrap();
    fs::create_dir(&file).unwrap();
    rig.restart();
    assert!(rig.timer.release("a").is_err());
    fs::remove_dir(&file).unwrap();
    fs::rename(&aside, &file).unwrap();
    assert_eq!(rig.pass(MINUTE), ["b other"]);
}

#[test]
fn disabled_plugins_cannot_fire_overdue_timers_on_startup() {
    let rig = Rig::new("timer-disabled");
    rig.timer.at("a", at("silenced", START + MINUTE)).unwrap();
    rig.timer.at("b", at("other", START + MINUTE)).unwrap();
    rig.clock.pass(2 * MINUTE);
    let timer = Timer::excluding(Setup {
        file: Some(rig.dir.join("timer.json")),
        clock: rig.clock.clone(),
        events: rig.events.clone(),
        due: rig.shown.clone(),
        threaded: false,
        #[cfg(windows)]
        messages: None,
    }, BTreeSet::from(["a".to_owned()]));
    timer.step();
    assert_eq!(rig.rang(), ["b other"]);
}

mod reliability;
