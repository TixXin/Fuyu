use std::thread;

use app_system_base::flow::{Heard, begin};
use fuyu_system_desktop::apps::App;
use fuyu_system_input::selection::Selection;
use serde_json::{Value, json};

use super::*;

#[derive(Default)]
struct State {
    claimed: Vec<(Accelerator, bool, OnPress)>,
    foreign: Vec<Accelerator>,
    not_here: Vec<Accelerator>,
    recording: Option<OnRecorded>,
    cannot_record: bool,
}

#[derive(Default, Clone)]
struct Fake(Arc<Mutex<State>>);

impl Keyboard for Fake {
    fn claim(&self, accelerator: Accelerator, force: bool, on: OnPress) -> Result<Subscription> {
        let mut state = lock(&self.0);
        let taken = state.foreign.contains(&accelerator)
            || state.claimed.iter().any(|claim| claim.0 == accelerator && claim.1 == force);
        if taken {
            return Err(Error::busy("taken"));
        }
        if state.not_here.contains(&accelerator) {
            return Err(Error::unsupported("no such key here"));
        }
        state.claimed.push((accelerator, force, on));
        let fake = self.clone();
        Ok(Subscription::new(move || {
            lock(&fake.0).claimed.retain(|claim| claim.0 != accelerator || claim.1 != force);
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

struct Seen {
    heard: Vec<(&'static str, &'static str, Heard)>,
    _flows: Vec<Flow>,
}

impl Seen {
    fn take(&self) -> Vec<(String, String, Value)> {
        self.heard
            .iter()
            .flat_map(|(owner, name, heard)| {
                heard
                    .take()
                    .into_iter()
                    .map(|body| event(owner, name, body))
            })
            .collect()
    }
}

fn hotkeys() -> (Hotkeys, Fake, Seen) {
    let fake = Fake::default();
    let hotkeys = Hotkeys::new(Arc::new(fake.clone()), Poller::default());
    let mut heard = Vec::new();
    let mut flows = Vec::new();
    for owner in ["a", "b"] {
        let (pressed, released, recorded) = (Heard::default(), Heard::default(), Heard::default());
        flows.push(hotkeys.pressed(owner, pressed.out()));
        flows.push(hotkeys.released(owner, released.out()));
        flows.push(hotkeys.recorded(owner, recorded.out()));
        heard.extend([
            (owner, "pressed", pressed),
            (owner, "released", released),
            (owner, "recorded", recorded),
        ]);
    }
    for flow in &mut flows {
        assert!(begin(flow).is_pending());
    }
    let seen = Seen {
        heard,
        _flows: flows,
    };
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
        seen.take(),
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
fn switching_force_keeps_the_original_callback_until_the_new_claim_succeeds() {
    for force in [true, false] {
        let (hotkeys, fake, seen) = hotkeys();
        let request = Register { id: "paste".into(), accelerator: "Win+V".into(), force };
        hotkeys.register("a", request).unwrap();
        let switch = || hotkeys.bind("a", "paste", "Win+V", !force, || {});
        lock(&fake.0).foreign.push(Accelerator::parse("Win+V").unwrap());
        assert_eq!(switch().unwrap_err().code, Code::Busy);
        assert_eq!(fake.held(), ["Win+V"]);
        fake.press("Win+V", Press::Down);
        assert_eq!(seen.take(), [event("a", "pressed", json!({"id": "paste"}))]);
        lock(&fake.0).foreign.clear();
        switch().unwrap();
        assert_eq!(fake.held(), ["Win+V"]);
        assert_eq!(lock(&fake.0).claimed[0].1, !force);
    }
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
    assert_eq!(seen.take(), [event("a", "pressed", json!({"id": "esc"}))]);
    hotkeys.release("a");
    assert_eq!(grab("b", "esc"), None);
}

#[test]
fn conflicts_name_only_what_cannot_be_claimed() {
    let (hotkeys, fake, _) = hotkeys();
    lock(&fake.0)
        .foreign
        .push(Accelerator::parse("Alt+F4").unwrap());
    lock(&fake.0)
        .not_here
        .push(Accelerator::parse("Ctrl+F20").unwrap());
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
    let asked = ["Ctrl+A", "Ctrl+B", "Ctrl+F20", "Alt+F4", "Q", "Ctrl+C"];
    assert_eq!(
        check(asked.map(String::from).to_vec()),
        Ok(vec![
            ("Ctrl+B".into(), Reason::Taken),
            ("Ctrl+F20".into(), Reason::Invalid),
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
    assert_eq!(seen.take(), [recorded("a", json!("Ctrl+K"))]);
    assert!(lock(&fake.0).recording.is_none());

    hotkeys.record("a").unwrap();
    hotkeys.record("b").unwrap();
    assert_eq!(seen.take(), [recorded("a", Value::Null)]);
    hotkeys.stop_recording("a").unwrap();
    assert!(seen.take().is_empty());
    hotkeys.stop_recording("b").unwrap();
    assert_eq!(seen.take(), [recorded("b", Value::Null)]);

    hotkeys.record("a").unwrap();
    hotkeys.release("a");
    assert!(seen.take().is_empty());
    assert!(lock(&fake.0).recording.is_none());

    lock(&fake.0).cannot_record = true;
    let refused = hotkeys.record("a").unwrap_err();
    assert_eq!(refused.code, Code::Unsupported);
    assert!(seen.take().is_empty());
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
        seen.take(),
        [event("a", "recorded", json!({"accelerator": null}))]
    );
}

fn shortcut(command: &str, key: &str) -> Shortcut {
    Shortcut {
        plugin: "@a/x".into(),
        command: command.into(),
        key: key.into(),
        only_in: Vec::new(),
        takes_selection: false,
        win_v: false,
    }
}

fn press(then: OnShortcut) -> OnCommandPress {
    OnCommandPress {
        front: Arc::new(|| None),
        select: Arc::new(|| Selection::Nothing),
        then,
    }
}

#[test]
fn command_shortcuts_follow_the_list_and_run_on_key_down() {
    let (hotkeys, fake, seen) = hotkeys();
    let hotkeys = Arc::new(hotkeys);
    let run = Arc::new(Mutex::new(Vec::new()));
    let theirs = Arc::clone(&run);
    let shortcuts = Shortcuts::new(
        Arc::clone(&hotkeys),
        press(Arc::new(move |plugin: &str, command: &str, _| {
            lock(&theirs).push(format!("{plugin} {command}"));
        })),
    );
    let first = [shortcut("one", "Ctrl+Alt+K"), shortcut("two", "Command+J")];
    assert_eq!(shortcuts.sync(&first), []);
    assert_eq!(fake.held(), ["Ctrl+Alt+K", "Win+J"]);
    fake.press("Ctrl+Alt+K", Press::Down);
    fake.press("Ctrl+Alt+K", Press::Up);
    assert_eq!(*lock(&run), ["@a/x one"]);
    assert!(seen.take().is_empty(), "the plugin is not told as well");
    hotkeys.release("@a/x");
    assert_eq!(fake.held().len(), 2);
    let swapped = [shortcut("one", "Win+J"), shortcut("two", "Ctrl+Alt+K")];
    assert_eq!(shortcuts.sync(&swapped), []);
    lock(&run).clear();
    fake.press("Win+J", Press::Down);
    assert_eq!(*lock(&run), ["@a/x one"]);
    assert_eq!(shortcuts.sync(&[]), []);
    assert!(fake.held().is_empty());
}

#[test]
fn a_command_shortcut_that_cannot_be_held_is_reported_and_tried_again() {
    let (hotkeys, fake, _seen) = hotkeys();
    let hotkeys = Arc::new(hotkeys);
    assert_eq!(register(&hotkeys, "a", "mine", "Ctrl+Alt+K"), None);
    let shortcuts = Shortcuts::new(Arc::clone(&hotkeys), press(Arc::new(|_, _, _| {})));
    let wanted = [shortcut("one", "Ctrl+Alt+K"), shortcut("two", "K")];
    let unheld = shortcuts.sync(&wanted);
    let codes: Vec<_> = unheld.iter().map(|unheld| unheld.error.code).collect();
    assert_eq!(codes, [Code::Busy, Code::Invalid]);
    hotkeys.release("a");
    assert_eq!(shortcuts.sync(&wanted).len(), 1);
    assert_eq!(fake.held(), ["Ctrl+Alt+K"]);
}

#[test]
fn a_command_on_win_v_takes_the_key_beside_its_own_and_gives_only_that_back() {
    let (hotkeys, fake, _seen) = hotkeys();
    let run = Arc::new(Mutex::new(Vec::new()));
    let theirs = Arc::clone(&run);
    let shortcuts = Shortcuts::new(
        Arc::new(hotkeys),
        press(Arc::new(move |_: &str, command: &str, _| {
            lock(&theirs).push(command.to_owned());
        })),
    );
    let own = shortcut("open", "Ctrl+Alt+K");
    let both = [own.clone(), own.clone().on_win_v()];
    assert_eq!(shortcuts.sync(&both), []);
    let forced = |key: &str| {
        let state = lock(&fake.0);
        let claim = state.claimed.iter().find(|claim| claim.0.label() == key);
        claim.map(|claim| claim.1)
    };
    assert_eq!(forced("Win+V"), Some(true));
    assert_eq!(forced("Ctrl+Alt+K"), Some(false));
    fake.press("Win+V", Press::Down);
    assert_eq!(*lock(&run), ["open"]);
    assert_eq!(shortcuts.sync(&[own]), []);
    assert_eq!(fake.held(), ["Ctrl+Alt+K"]);
}

type Told = Arc<Mutex<Vec<(String, Option<Value>)>>>;

fn taking(got: Selection, front: Option<&'static str>) -> (OnCommandPress, Told) {
    let told = Told::default();
    let theirs = Arc::clone(&told);
    let press = OnCommandPress {
        front: Arc::new(move || {
            front.map(|name| App {
                name: name.into(),
                file: format!("{name}.exe"),
                path: format!(r"C:\Apps\{name}.exe"),
                own: false,
            })
        }),
        select: Arc::new(move || got.clone()),
        then: Arc::new(move |_, command: &str, input| {
            lock(&theirs).push((command.to_owned(), input));
        }),
    };
    (press, told)
}

fn settled(told: &Told) -> Vec<(String, Option<Value>)> {
    for _ in 0..200 {
        if !lock(told).is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    lock(told).clone()
}

#[test]
fn a_shortcut_limited_to_some_programs_runs_only_while_one_of_them_is_in_front() {
    let mut limited = shortcut("one", "Ctrl+Alt+K");
    limited.only_in = vec!["code.exe".into()];
    for (front, runs) in [
        (Some("Code"), true),
        (Some("Notepad"), false),
        (None, false),
    ] {
        let (press, told) = taking(Selection::Nothing, front);
        press.down(&limited);
        assert_eq!(lock(&told).len(), usize::from(runs), "{front:?}");
    }
}

#[test]
fn a_command_that_takes_the_selection_gets_it_before_it_runs() {
    let mut takes = shortcut("one", "Ctrl+Alt+K");
    takes.takes_selection = true;
    let (press, told) = taking(Selection::text("picked"), None);
    press.down(&takes);
    let input = json!({"got": "text", "text": "picked", "cut": false});
    assert_eq!(settled(&told), [("one".to_owned(), Some(input))]);
    let (press, told) = taking(Selection::Busy, None);
    press.down(&takes);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(lock(&told).len(), 0);
}
