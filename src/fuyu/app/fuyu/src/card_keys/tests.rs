use std::{cell::RefCell, rc::Rc, sync::mpsc};

use app_shell_core::arbiter::{attention::Cause, banner::{Banner, Button}, desk::Desk, lane::Lane};
use app_shell_ui::{Deed, Host, Island, Notice, PageEntry, Room};
use app_system_base::{Error, Result, poll::Poller, subscription::Subscription};
use app_system_input::hotkey::{Keyboard, OnPress, OnRecorded};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{AnyElement, IntoElement, Pixels, Size, TestAppContext, Window, WindowHandle, div};

use super::*;

const YES: &str = "Ctrl+Alt+Y";
const NO: &str = "Ctrl+Alt+N";

type OnClaim = Box<dyn FnOnce(OnPress) -> Result<()> + Send>;

#[derive(Default)]
struct Pressed {
    live: Arc<Mutex<Vec<(Accelerator, OnPress)>>>,
    next: Mutex<Option<OnClaim>>,
}

impl Pressed {
    fn on(&self, text: &str) -> OnPress {
        let held = self.live.lock().unwrap();
        let key = Accelerator::parse(text).unwrap();
        Arc::clone(&held.iter().find(|(one, _)| *one == key).unwrap().1)
    }

    fn held(&self) -> Vec<Accelerator> {
        self.live.lock().unwrap().iter().map(|(key, _)| *key).collect()
    }
}

impl Keyboard for Pressed {
    fn claim(&self, accelerator: Accelerator, force: bool, on: OnPress) -> Result<Subscription> {
        assert!(!force);
        let next = self.next.lock().unwrap().take();
        if let Some(next) = next {
            next(Arc::clone(&on))?;
        }
        self.live.lock().unwrap().push((accelerator, on));
        let claimed = Arc::clone(&self.live);
        Ok(Subscription::new(move || claimed.lock().unwrap().retain(|held| held.0 != accelerator)))
    }

    fn record(&self, _: OnRecorded) -> Result<Subscription> {
        Ok(Subscription::new(|| {}))
    }
}

struct Recorder {
    keys: Arc<CardKeys>,
    targets: RefCell<Vec<CardKeyTarget>>,
}

impl Host for Recorder {
    fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }

    fn told(&self, _: Deed, _: &mut App) {}

    fn card_targets(&self, targets: &[CardKeyTarget], _: bool, cx: &mut App) {
        *self.targets.borrow_mut() = targets.to_vec();
        self.keys.publish(targets, cx);
    }
}

struct Cards {
    host: Rc<Recorder>,
    island: WindowHandle<Island>,
    keyboard: Arc<Pressed>,
    hotkeys: Arc<Hotkeys>,
    inbox: UnboundedReceiver<Event>,
}

impl Cards {
    fn new(cx: &mut TestAppContext) -> Self {
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (events, inbox) = unbounded();
        let host = Rc::new(Recorder { keys: Arc::new(CardKeys::new(events)), targets: RefCell::default() });
        let given = host.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(given, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        let keyboard = Arc::new(Pressed::default());
        let hotkeys = Arc::new(Hotkeys::new(keyboard.clone(), Poller::default()));
        Self { host, island, keyboard, hotkeys, inbox }
    }

    fn start(&self) {
        self.host.keys.held_by(Arc::clone(&self.hotkeys));
    }

    fn show(&self, cx: &mut TestAppContext, body: &str, keys: &[&str]) -> CardKeyTarget {
        let banner = Banner {
            plugin: "request".into(), id: "same".into(), revision: 1,
            lane: Lane::NeedsYou, cause: Cause::NeedsAnswer,
            title: "question".into(), body: body.into(),
            buttons: keys.iter().enumerate().map(|(index, key)| Button {
                action: index.to_string(), label: index.to_string(), shortcut: (*key).into(),
                ..Button::default()
            }).collect(),
            ..Banner::default()
        };
        self.island.update(cx, |island, window, cx| {
            island.notify_user(Notice { banner, ..Notice::default() }, window, cx);
        }).unwrap();
        self.host.targets.borrow()[0].clone()
    }

    fn hide(&self, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| island.close_up(window, cx)).unwrap();
        assert!(self.host.targets.borrow().is_empty());
    }

    fn hit(&mut self, expected: &CardKeyTarget) -> Instant {
        let Ok(Event::CardKey(target, at)) = self.inbox.try_recv() else { panic!("missing key press") };
        assert!(target == *expected);
        at
    }
}

#[gpui::test]
fn a_card_holds_its_keys_only_while_it_is_shown(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES, NO]);
    cx.run_until_parked();
    assert!(cards.keyboard.held().is_empty());
    cards.start();
    assert_eq!(cards.keyboard.held().len(), 2);
    let on = cards.keyboard.on(YES);
    on(Press::Down);
    on(Press::Up);
    cards.hit(&first);
    cards.show(cx, "b", &[NO]);
    cx.run_until_parked();
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(NO).unwrap()]);
    cards.hide(cx);
    on(Press::Down);
    cx.run_until_parked();
    assert!(cards.keyboard.held().is_empty());
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn queued_hits_keep_their_press_time_and_target_across_edits(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let original = cards.show(cx, "a", &[YES, NO]);
    cx.run_until_parked();
    let on = cards.keyboard.on(YES);
    let before = Instant::now();
    on(Press::Down);
    let after = Instant::now();
    let edited = cards.show(cx, "b", &[YES, NO]);
    assert!(original != edited);
    on(Press::Down);
    let at = cards.hit(&original);
    assert!((before..=after).contains(&at));
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Up);
    on(Press::Down);
    cards.hit(&edited);
    let other = cards.show(cx, "c", &["Control+Option+y"]);
    cx.run_until_parked();
    cards.keyboard.on(YES)(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Up);
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&other);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn a_gap_invalidates_the_old_callback_even_if_the_workers_have_not_run(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let stale = cards.keyboard.on(YES);
    cards.hide(cx);
    cards.island.update(cx, |island, window, cx| island.show(true, window, cx)).unwrap();
    let back = cards.host.targets.borrow()[0].clone();
    assert!(first != back);
    stale(Press::Down);
    cx.run_until_parked();
    stale(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    let on = cards.keyboard.on(YES);
    on(Press::Down);
    cards.hit(&back);
    stale(Press::Up);
    on(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Up);
    on(Press::Down);
    cards.hit(&back);
}

#[gpui::test]
fn withdrawing_while_down_waits_for_release_before_accepting_the_reissue(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let stale = cards.keyboard.on(YES);
    stale(Press::Down);
    cards.island.update(cx, |island, window, cx| island.withdraw("request", "same", window, cx)).unwrap();
    assert!(cards.host.targets.borrow().is_empty());
    let second = cards.show(cx, "a", &[YES]);
    assert!(first != second);
    cx.run_until_parked();
    cards.hit(&first);
    stale(Press::Down);
    stale(Press::Up);
    cx.run_until_parked();
    stale(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&second);
}

#[gpui::test]
fn a_missing_release_does_not_keep_a_global_key_or_rearm_it(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let stale = cards.keyboard.on(YES);
    stale(Press::Down);
    cards.hit(&first);
    cards.hide(cx);
    cx.run_until_parked();
    cx.executor().advance_clock(RELEASE_WAIT);
    cx.run_until_parked();
    assert!(cards.keyboard.held().is_empty());
    cards.island.update(cx, |island, window, cx| island.show(true, window, cx)).unwrap();
    cx.run_until_parked();
    let back = cards.host.targets.borrow()[0].clone();
    let on = cards.keyboard.on(YES);
    stale(Press::Up);
    on(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Up);
    on(Press::Down);
    cards.hit(&back);
}

#[gpui::test]
fn a_registration_finishing_after_replacement_cannot_press_for_either_card(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.show(cx, "a", &[YES]);
    let (give, take) = mpsc::channel();
    let (finish, wait) = mpsc::channel();
    *cards.keyboard.next.lock().unwrap() = Some(Box::new(move |on| {
        give.send(on).unwrap();
        wait.recv().unwrap();
        Ok(())
    }));
    let keys = Arc::clone(&cards.host.keys);
    let hotkeys = Arc::clone(&cards.hotkeys);
    let starting = std::thread::spawn(move || keys.held_by(hotkeys));
    let old = take.recv().unwrap();
    old(Press::Down);
    old(Press::Up);
    assert!(cards.hotkeys.bind("command", "other", YES, false, || {}).is_err());
    let second = cards.show(cx, "b", &[YES]);
    cx.run_until_parked();
    finish.send(()).unwrap();
    starting.join().unwrap();
    old(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&second);
}

#[gpui::test]
fn a_failed_claim_is_inert_and_the_same_key_can_retry(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let (give, take) = mpsc::channel();
    *cards.keyboard.next.lock().unwrap() = Some(Box::new(move |on| {
        give.send(on).unwrap();
        Err(Error::busy("taken"))
    }));
    cards.show(cx, "a", &[YES, NO]);
    cx.run_until_parked();
    let failed = take.try_recv().unwrap();
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(NO).unwrap()]);
    let second = cards.show(cx, "b", &[YES, NO]);
    cx.run_until_parked();
    failed(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&second);
}

#[gpui::test]
fn aliases_have_one_binding_and_do_not_steal_a_command(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let (send, command) = mpsc::channel();
    cards.hotkeys.bind("command", "one", YES, false, move || send.send(()).unwrap()).unwrap();
    cards.show(cx, "a", &["Control+Option+y", YES]);
    cx.run_until_parked();
    cards.keyboard.on(YES)(Press::Down);
    assert_eq!(command.try_recv(), Ok(()));
    assert!(cards.inbox.try_recv().is_err());
    cards.hotkeys.release("command");
    let first = cards.show(cx, "b", &["Control+Option+y", YES]);
    cx.run_until_parked();
    assert_eq!(cards.keyboard.held().len(), 1);
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&first);
    assert!(cards.inbox.try_recv().is_err());
}

const HELD: [(&str, &[&str], &str); 4] = [
    ("Ctrl", &["Ctrl", "Control"], "⌃"),
    ("Alt", &["Alt", "Option"], "⌥"),
    ("Shift", &["Shift"], "⇧"),
    ("Win", &["Win", "Windows", "Meta", "Cmd", "Command", "Super"], "⌘"),
];

const LAST: [(&str, &[&str], &str, &str); 14] = [
    ("Y", &["Y", "y"], "Y", "Y"),
    ("1", &["1"], "1", "1"),
    ("F5", &["F5", "f5"], "F5", "F5"),
    ("Space", &["Space"], "Space", "Space"),
    ("Esc", &["Esc", "Escape"], "Esc", "Esc"),
    ("Tab", &["Tab"], "Tab", "Tab"),
    ("Enter", &["Enter", "Return"], "Enter", "↩"),
    ("Backspace", &["Backspace"], "Backspace", "⌫"),
    ("Delete", &["Delete", "Del"], "Delete", "⌦"),
    ("Left", &["Left", "ArrowLeft"], "←", "←"),
    ("Up", &["Up", "ArrowUp"], "↑", "↑"),
    ("PageDown", &["PageDown", "Page Down"], "PageDown", "PageDown"),
    ("PrintScreen", &["PrintScreen", "PrtSc", "Snapshot"], "PrintScreen", "PrintScreen"),
    ("Pause", &["Pause", "PauseBreak"], "Pause", "Pause"),
];

fn caps_of(held: Accelerator) -> Vec<String> {
    let mac = cfg!(target_os = "macos");
    let cap = |name: &str| {
        let modifier = HELD.iter().find(|(known, ..)| *known == name).map(|(known, _, sign)| if mac { *sign } else { *known });
        let last = || LAST.iter().find(|(known, ..)| *known == name).map(|(_, _, usual, sign)| if mac { *sign } else { *usual });
        modifier.or_else(last).unwrap_or(name).to_owned()
    };
    held.label().split('+').map(cap).collect()
}

fn drawn(key: &str) -> Vec<String> {
    app_kit::badge::key_text(&Keys::system_wide(key).shown()).iter().map(ToString::to_string).collect()
}

#[test]
fn however_a_key_is_written_it_is_drawn_as_the_one_that_is_registered() {
    for (_, names, _) in HELD {
        for (_, lasts, ..) in LAST {
            for text in names.iter().flat_map(|name| lasts.iter().map(move |last| format!("{name}+{last}"))) {
                let claimed = Accelerator::parse(&text).expect("a shortcut");
                assert_eq!(Accelerator::parse(&registered(&text)), Some(claimed), "{text}");
                assert_eq!(drawn(&text), caps_of(claimed), "{text}");
            }
        }
    }
    for text in ["", "K", "Ctrl", "Ctrl+A+B", "Ctrl+Hyper+A", "Ctrl+F25"] {
        assert_eq!(Accelerator::parse(&registered(text)), None, "{text}");
    }
}

#[gpui::test]
fn another_key_on_a_card_changes_what_is_drawn_and_what_is_registered_together(cx: &mut TestAppContext) {
    let cards = Cards::new(cx);
    cards.start();
    let mac = cfg!(target_os = "macos");
    for (key, usual, signs) in [
        ("Ctrl+Alt+Y", ["Ctrl", "Alt", "Y"], ["⌃", "⌥", "Y"]),
        ("Ctrl+Alt+N", ["Ctrl", "Alt", "N"], ["⌃", "⌥", "N"]),
        ("Ctrl+Shift+W", ["Ctrl", "Shift", "W"], ["⌃", "⇧", "W"]),
        ("Shift+Win+V", ["Shift", "Win", "V"], ["⇧", "⌘", "V"]),
    ] {
        cards.show(cx, key, &[key]);
        cx.run_until_parked();
        let held = cards.keyboard.held();
        assert_eq!(held, [Accelerator::parse(key).expect("a shortcut")]);
        assert_eq!(drawn(key), if mac { signs } else { usual });
        assert_eq!(caps_of(held[0]), drawn(key));
    }
}
