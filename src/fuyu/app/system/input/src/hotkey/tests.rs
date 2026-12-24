use std::thread;

use app_system_base::events::Recorder as Seen;
use serde_json::{Value, json};

use super::*;

#[derive(Default)]
struct State {
    claimed: Vec<(Accelerator, bool, OnPress)>,
    foreign: Vec<Accelerator>,
    recording: Option<OnRecorded>,
    cannot_record: bool,
}

#[derive(Default, Clone)]
struct Fake(Arc<Mutex<State>>);

impl Keyboard for Fake {
    fn claim(&self, accelerator: Accelerator, force: bool, on: OnPress) -> Result<Subscription> {
        let mut state = lock(&self.0);
        let taken = state.foreign.contains(&accelerator)
            || state.claimed.iter().any(|claim| claim.0 == accelerator);
        if taken {
            return Err(Error::busy("taken"));
        }
        state.claimed.push((accelerator, force, on));
        let fake = self.clone();
        Ok(Subscription::new(move || {
            lock(&fake.0).claimed.retain(|claim| claim.0 != accelerator);
        }))
    }

    fn record(&self, done: OnRecorded) -> Result<Subscription> {
        let mut state = lock(&self.0);
        if state.cannot_record {
            return Err(Error::unsupported("cannot record"));
        }
        state.recording = Some(done);
        let fake = self.clone();
        Ok(Subscription::new(move || {
            let done = lock(&fake.0).recording.take();
            drop(done);
        }))
    }
}

impl Fake {
    fn held(&self) -> Vec<String> {
        let mut held: Vec<String> = lock(&self.0)
            .claimed
            .iter()
            .map(|claim| claim.0.label())
            .collect();
        held.sort();
        held
    }

    fn press(&self, text: &str, press: Press) {
        let on = lock(&self.0)
            .claimed
            .iter()
            .find(|claim| claim.0.label() == text)
            .map(|claim| Arc::clone(&claim.2))
            .expect(text);
        on(press);
    }
}

fn hotkeys() -> (Hotkeys, Fake, Arc<Seen>) {
    let fake = Fake::default();
    let seen = Arc::new(Seen::default());
    let hotkeys = Hotkeys::new(Arc::new(fake.clone()), seen.clone(), Poller::default());
    (hotkeys, fake, seen)
}

fn register(hotkeys: &Hotkeys, owner: &str, id: &str, accelerator: &str) -> Option<Code> {
    let request = Register {
        id: id.into(),
        accelerator: accelerator.into(),
        force: true,
    };
    hotkeys
        .register(owner, request)
        .err()
        .map(|error| error.code)
}

fn events(seen: &Seen) -> Vec<(String, String, Value)> {
    seen.take()
        .into_iter()
        .map(|seen| (seen.owner, seen.event, seen.body))
        .collect()
}

fn event(owner: &str, name: &str, body: Value) -> (String, String, Value) {
    (owner.into(), name.into(), body)
}

#[test]
fn a_registered_shortcut_reports_both_edges_to_its_owner() {
    let (hotkeys, fake, seen) = hotkeys();
    assert_eq!(register(&hotkeys, "a", "open", "Ctrl+Alt+T"), None);
    fake.press("Ctrl+Alt+T", Press::Down);
    fake.press("Ctrl+Alt+T", Press::Up);
    assert_eq!(
        events(&seen),
        [
            event("a", "pressed", json!({"id": "open"})),
            event("a", "released", json!({"id": "open"})),
        ]
    );
}

#[test]
fn bad_requests_and_taken_shortcuts_are_refused() {
    let (hotkeys, fake, _) = hotkeys();
    lock(&fake.0)
        .foreign
        .push(Accelerator::parse("Alt+F4").unwrap());
    assert_eq!(register(&hotkeys, "a", "", "Ctrl+A"), Some(Code::Invalid));
    let long = "x".repeat(MAX_ID + 1);
    assert_eq!(
        register(&hotkeys, "a", &long, "Ctrl+A"),
        Some(Code::Invalid)
    );
    assert_eq!(register(&hotkeys, "a", "1", "A"), Some(Code::Invalid));
    assert_eq!(register(&hotkeys, "a", "1", "Alt+F4"), Some(Code::Busy));
    assert_eq!(register(&hotkeys, "a", "1", "Ctrl+A"), None);
    assert_eq!(register(&hotkeys, "a", "2", "Ctrl+A"), Some(Code::Busy));
    assert_eq!(register(&hotkeys, "b", "1", "Ctrl+A"), Some(Code::Busy));
    assert_eq!(fake.held(), ["Ctrl+A"]);
}

#[test]
fn registering_an_id_again_replaces_it_and_keeps_the_old_one_on_failure() {
    let (hotkeys, fake, _) = hotkeys();
    lock(&fake.0)
        .foreign
        .push(Accelerator::parse("Alt+F4").unwrap());
    assert_eq!(register(&hotkeys, "a", "1", "Ctrl+A"), None);
    assert_eq!(register(&hotkeys, "a", "1", "Ctrl+A"), None);
    assert_eq!(register(&hotkeys, "a", "1", "Alt+F4"), Some(Code::Busy));
    assert_eq!(fake.held(), ["Ctrl+A"]);
    assert_eq!(register(&hotkeys, "a", "1", "Ctrl+B"), None);
    assert_eq!(fake.held(), ["Ctrl+B"]);
}

#[test]
fn force_is_passed_on_only_where_it_means_something() {
    let (hotkeys, fake, _) = hotkeys();
    assert_eq!(register(&hotkeys, "a", "1", "Win+V"), None);
    assert_eq!(register(&hotkeys, "a", "2", "Ctrl+V"), None);
    let forced: Vec<bool> = lock(&fake.0).claimed.iter().map(|claim| claim.1).collect();
    assert_eq!(forced, [true, false]);
}

#[test]
fn one_plugin_cannot_hold_more_than_the_limit() {
    let (hotkeys, _, _) = hotkeys();
    let keys: Vec<String> = (1..=24)
        .flat_map(|key| ["Ctrl", "Alt", "Shift"].map(|with| format!("{with}+F{key}")))
        .collect();
    for (number, key) in keys.iter().take(MAX_HOTKEYS).enumerate() {
        assert_eq!(register(&hotkeys, "a", &number.to_string(), key), None);
    }
    let one_more = &keys[MAX_HOTKEYS];
    assert_eq!(register(&hotkeys, "a", "more", one_more), Some(Code::Busy));
    assert_eq!(register(&hotkeys, "b", "more", one_more), None);
}

#[test]
fn giving_back_and_releasing_free_the_keys() {
    let (hotkeys, fake, _) = hotkeys();
    let unregister = |owner: &str, id: &str| {
        let request = Unregister { id: id.into() };
        hotkeys
            .unregister(owner, request)
            .err()
            .map(|error| error.code)
    };
    assert_eq!(register(&hotkeys, "a", "1", "Ctrl+A"), None);
    assert_eq!(register(&hotkeys, "a", "2", "Ctrl+B"), None);
    assert_eq!(register(&hotkeys, "b", "1", "Ctrl+C"), None);
    assert_eq!(unregister("a", ""), Some(Code::Invalid));
    assert_eq!(unregister("b", "2"), None);
    assert_eq!(unregister("a", "1"), None);
    assert_eq!(fake.held(), ["Ctrl+B", "Ctrl+C"]);
    hotkeys.release("a");
    assert_eq!(fake.held(), ["Ctrl+C"]);
}

#[test]
fn escape_can_be_grabbed_by_one_at_a_time() {
    let (hotkeys, fake, seen) = hotkeys();
    let grab = |owner: &str, id: &str| {
        let request = Grab { id: id.into() };
        hotkeys.grab(owner, request).err().map(|error| error.code)
    };
    assert_eq!(grab("a", ""), Some(Code::Invalid));
    assert_eq!(grab("a", "esc"), None);
    assert_eq!(grab("b", "esc"), Some(Code::Busy));
    fake.press("Esc", Press::Down);
    assert_eq!(events(&seen), [event("a", "pressed", json!({"id": "esc"}))]);
    hotkeys.release("a");
    assert_eq!(grab("b", "esc"), None);
}

#[test]
fn conflicts_name_only_what_cannot_be_claimed() {
    let (hotkeys, fake, _) = hotkeys();
    lock(&fake.0)
        .foreign
        .push(Accelerator::parse("Alt+F4").unwrap());
    assert_eq!(register(&hotkeys, "a", "1", "Ctrl+A"), None);
    assert_eq!(register(&hotkeys, "b", "1", "Ctrl+B"), None);
    let check = |accelerators: Vec<String>| {
        hotkeys
            .conflicts("a", Check { accelerators })
            .map(|answer| {
                answer
                    .conflicts
                    .into_iter()
                    .map(|conflict| (conflict.accelerator, conflict.reason))
                    .collect::<Vec<_>>()
            })
            .map_err(|error| error.code)
    };
    let asked = ["Ctrl+A", "Ctrl+B", "Alt+F4", "Q", "Ctrl+C"];
    assert_eq!(
        check(asked.map(String::from).to_vec()),
        Ok(vec![
            ("Ctrl+B".into(), Reason::Taken),
            ("Alt+F4".into(), Reason::Taken),
            ("Q".into(), Reason::Invalid),
        ])
    );
    assert_eq!(fake.held(), ["Ctrl+A", "Ctrl+B"]);
    let too_many = vec!["Ctrl+C".to_owned(); MAX_HOTKEYS + 1];
    assert_eq!(check(too_many), Err(Code::Invalid));
}

#[test]
fn recording_ends_with_exactly_one_answer() {
    let (hotkeys, fake, seen) = hotkeys();
    let recorded = |owner: &str, accelerator: Value| {
        event(owner, "recorded", json!({ "accelerator": accelerator }))
    };
    hotkeys.record("a").unwrap();
    hotkeys.record("a").unwrap();
    let done = lock(&fake.0).recording.clone().expect("recording");
    done(Accelerator::parse("Ctrl+K"));
    done(Accelerator::parse("Ctrl+L"));
    assert_eq!(events(&seen), [recorded("a", json!("Ctrl+K"))]);
    assert!(lock(&fake.0).recording.is_none());

    hotkeys.record("a").unwrap();
    hotkeys.record("b").unwrap();
    assert_eq!(events(&seen), [recorded("a", Value::Null)]);
    hotkeys.stop_recording("a").unwrap();
    assert!(events(&seen).is_empty());
    hotkeys.stop_recording("b").unwrap();
    assert_eq!(events(&seen), [recorded("b", Value::Null)]);

    hotkeys.record("a").unwrap();
    hotkeys.release("a");
    assert!(events(&seen).is_empty());
    assert!(lock(&fake.0).recording.is_none());

    lock(&fake.0).cannot_record = true;
    let refused = hotkeys.record("a").unwrap_err();
    assert_eq!(refused.code, Code::Unsupported);
    assert!(events(&seen).is_empty());
}

#[test]
fn recording_gives_up_after_its_limit() {
    let (mut hotkeys, fake, seen) = hotkeys();
    hotkeys.record_limit = Duration::from_millis(20);
    hotkeys.record("a").unwrap();
    for _ in 0..500 {
        if lock(&fake.0).recording.is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        events(&seen),
        [event("a", "recorded", json!({"accelerator": null}))]
    );
}
