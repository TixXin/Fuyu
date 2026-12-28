use std::{cell::RefCell, rc::Rc, sync::mpsc};

use app_shell_core::arbiter::{attention::Cause, banner::{Banner, Button}, desk::Desk, lane::Lane};
use app_shell_ui::CardKeyStatus::{Conflict, Invalid, Pending, Registered, Unavailable};
use app_shell_ui::{Deed, Host, Island, Notice, PageEntry, Room};
use app_system_base::{Error, Result, poll::Poller, subscription::Subscription};
use app_system_input::hotkey::{Keyboard, OnPress, OnRecorded};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use futures::{FutureExt, StreamExt};
use gpui::{AnyElement, IntoElement, Pixels, Size, TestAppContext, Window, WindowHandle, div};

use super::*;

mod desktop;
mod registration;
use desktop::Feedback;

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

    fn banner(body: &str, keys: &[&str]) -> Banner {
        Banner {
            plugin: "request".into(), id: "same".into(), revision: 1,
            lane: Lane::NeedsYou, cause: Cause::NeedsAnswer,
            title: "question".into(), body: body.into(),
            buttons: keys.iter().enumerate().map(|(index, key)| Button {
                action: index.to_string(), label: index.to_string(), shortcut: (*key).into(),
                ..Button::default()
            }).collect(),
            ..Banner::default()
        }
    }

    fn offer(&self, cx: &mut TestAppContext, banner: Banner) {
        self.island.update(cx, |island, window, cx| {
            island.notify_user(Notice { banner, ..Notice::default() }, window, cx);
        }).unwrap();
    }

    fn show(&self, cx: &mut TestAppContext, body: &str, keys: &[&str]) -> CardKeyTarget {
        self.offer(cx, Self::banner(body, keys));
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
    assert_eq!(cards.host.card_key_status(&first), None);
    assert_eq!(cards.host.card_key_changes().next().now_or_never(), Some(None));
    assert_eq!(cards.host.keys.status(&first), Some(Unavailable));
    cards.start();
    assert_eq!(cards.host.keys.status(&first), Some(Registered));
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
    let mut feedback = Feedback::new(&cards);
    let on = cards.keyboard.on(YES);
    let before = Instant::now();
    on(Press::Down);
    let after = Instant::now();
    feedback.check(&original, Registered, Registered);
    let batch = cards.host.targets.borrow().clone();
    feedback.repeat(cx, &batch);
    feedback.check(&original, Registered, Registered);
    feedback.quiet();
    let edited = cards.show(cx, "b", &[YES, NO]);
    assert!(original != edited);
    let other_key = cards.host.targets.borrow()[1].clone();
    feedback.changed();
    feedback.gone(&original);
    feedback.check(&edited, Registered, Pending);
    feedback.check(&other_key, Registered, Registered);
    on(Press::Down);
    feedback.repeat(cx, &[other_key.clone(), edited.clone(), edited.clone()]);
    feedback.check(&edited, Registered, Pending);
    feedback.quiet();
    let at = cards.hit(&original);
    assert!((before..=after).contains(&at));
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(NO)(Press::Down);
    cards.keyboard.on(NO)(Press::Up);
    cards.hit(&other_key);
    feedback.check(&edited, Registered, Pending);
    feedback.quiet();
    on(Press::Up);
    feedback.changed();
    feedback.check(&edited, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Down);
    cards.hit(&edited);
    feedback.quiet();
    let other = cards.show(cx, "c", &["Control+Option+y"]);
    cx.run_until_parked();
    feedback.changed();
    feedback.check(&other, Registered, Pending);
    cards.keyboard.on(YES)(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    feedback.quiet();
    cards.keyboard.on(YES)(Press::Up);
    feedback.changed();
    feedback.check(&other, Registered, Registered);
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&other);
    feedback.quiet();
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
    assert_eq!(cards.host.keys.status(&first), None);
    let second = cards.show(cx, "a", &[YES]);
    assert!(first != second);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&second), Some(Pending));
    cards.hit(&first);
    stale(Press::Down);
    stale(Press::Up);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&second), Some(Registered));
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
    let mut feedback = Feedback::new(&cards);
    let (send, released) = mpsc::channel();
    cards.host.keys.on_release(move || { _ = send.send(()); });
    let stale = cards.keyboard.on(YES);
    stale(Press::Down);
    feedback.check(&first, Registered, Registered);
    feedback.quiet();
    cards.hit(&first);
    cards.hide(cx);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&first), None);
    feedback.gone(&first);
    feedback.changed();
    assert!(released.try_recv().is_err());
    cx.executor().advance_clock(RELEASE_WAIT);
    cx.run_until_parked();
    assert!(cards.keyboard.held().is_empty());
    assert!(!cards.host.keys.holds(YES));
    assert_eq!(released.try_recv(), Ok(()));
    feedback.quiet();
    cards.island.update(cx, |island, window, cx| island.show(true, window, cx)).unwrap();
    cx.run_until_parked();
    let back = cards.host.targets.borrow()[0].clone();
    assert_eq!(cards.host.keys.status(&back), Some(Registered));
    feedback.changed();
    feedback.gone(&first);
    feedback.check(&back, Registered, Pending);
    feedback.repeat(cx, std::slice::from_ref(&back));
    feedback.quiet();
    let on = cards.keyboard.on(YES);
    stale(Press::Up);
    feedback.check(&back, Registered, Pending);
    on(Press::Down);
    feedback.check(&back, Registered, Pending);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Up);
    feedback.changed();
    feedback.check(&back, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Down);
    cards.hit(&back);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    assert!(released.try_recv().is_err());
}

fn pending_claim(cards: &Cards) -> (OnPress, impl FnOnce(Result<()>) + use<>) {
    let (give, take) = mpsc::channel();
    let (finish, wait) = mpsc::channel();
    *cards.keyboard.next.lock().unwrap() = Some(Box::new(move |on| {
        give.send(on).unwrap();
        wait.recv().unwrap()
    }));
    let keys = Arc::clone(&cards.host.keys);
    let hotkeys = Arc::clone(&cards.hotkeys);
    let starting = std::thread::spawn(move || keys.held_by(hotkeys));
    (take.recv().unwrap(), move |result| {
        finish.send(result).unwrap();
        starting.join().unwrap();
    })
}

#[gpui::test]
fn changes_follow_current_objects_across_revisions_and_stop_on_drop(cx: &mut TestAppContext) {
    let cards = Cards::new(cx);
    let keys = &cards.host.keys;
    let mut changes = keys.changes();
    assert_eq!(changes.next().now_or_never(), None);
    let first = cards.show(cx, "a", &[YES, "Ctrl+F25"]);
    let invalid = cards.host.targets.borrow()[1].clone();
    assert_eq!(changes.next().now_or_never(), Some(Some(())));
    assert_eq!(keys.status(&invalid), Some(Invalid));
    let (on, finish) = pending_claim(&cards);
    assert_eq!(changes.next().now_or_never(), Some(Some(())));
    assert_eq!(keys.status(&first), Some(Pending));

    let mut updates = keys.changes();
    let host = Rc::clone(&cards.host);
    let (send, seen) = mpsc::channel();
    let watching = cards.island.update(cx, |_, _, cx| {
        cx.spawn(async move |island, cx| {
            while updates.next().await.is_some() {
                if island.update(cx, |_, cx| {
                    let targets = host.targets.borrow();
                    send.send(targets.first().and_then(|target| host.keys.status(target))).unwrap();
                    cx.notify();
                }).is_err() {
                    break;
                }
            }
        })
    }).unwrap();
    finish(Ok(()));
    cx.run_until_parked();
    assert_eq!(seen.try_recv(), Ok(Some(Registered)));
    assert_eq!(changes.next().now_or_never(), Some(Some(())));
    assert_eq!(keys.status(&first), Some(Registered));
    on(Press::Down);
    on(Press::Up);
    cx.update(|cx| keys.publish(&[invalid.clone(), first.clone(), first.clone()], cx));
    cx.run_until_parked();
    assert_eq!(changes.next().now_or_never(), None);
    assert!(seen.try_recv().is_err());

    drop(watching);
    let mut revised = Cards::banner("a", &[YES, "Ctrl+F25"]);
    revised.revision += 1;
    cards.offer(cx, revised);
    let next = cards.host.targets.borrow()[0].clone();
    assert_eq!(keys.status(&first), None);
    assert_eq!(keys.status(&invalid), None);
    assert_eq!(keys.status(&next), Some(Registered));
    assert_eq!(changes.next().now_or_never(), Some(Some(())));
    cards.hide(cx);
    assert_eq!(keys.status(&next), None);
    assert_eq!(changes.next().now_or_never(), Some(Some(())));
    cx.update(|cx| keys.publish(&[], cx));
    cx.run_until_parked();
    assert_eq!(changes.next().now_or_never(), None);
    assert_eq!(seen.try_recv(), Err(mpsc::TryRecvError::Disconnected));
}

#[gpui::test]
fn a_registration_finishing_after_replacement_cannot_press_for_either_card(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    assert_eq!(cards.host.keys.status(&first), Some(Pending));
    feedback.check(&first, Pending, Pending);
    old(Press::Down);
    old(Press::Up);
    feedback.quiet();
    assert!(cards.hotkeys.bind("command", "other", YES, false, || {}).is_err());
    let second = cards.show(cx, "b", &[YES]);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&first), None);
    assert_eq!(cards.host.keys.status(&second), Some(Pending));
    feedback.changed();
    feedback.gone(&first);
    feedback.check(&second, Pending, Pending);
    finish(Ok(()));
    assert_eq!(cards.host.keys.status(&first), None);
    assert_eq!(cards.host.keys.status(&second), Some(Registered));
    feedback.changed();
    feedback.gone(&first);
    feedback.check(&second, Registered, Registered);
    old(Press::Down);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&second);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn a_late_claim_cannot_restore_a_conflicting_key(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let conflict = cards.show(cx, "b", &[YES, "Ctrl+Option+Y"]);
    cx.run_until_parked();
    let mut changes = cards.host.keys.changes();
    finish(Ok(()));
    assert_eq!(changes.next().now_or_never(), None);
    assert_eq!(cards.host.keys.status(&conflict), Some(Conflict));
    assert!(cards.keyboard.held().is_empty());
    let restored = cards.show(cx, "c", &[YES]);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&restored), Some(Registered));
    old(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&restored);
}

#[gpui::test]
fn a_late_failure_cannot_reject_a_reissued_target(cx: &mut TestAppContext) {
    let cards = Cards::new(cx);
    let target = cards.show(cx, "a", &[YES]);
    let (_, finish) = pending_claim(&cards);
    let keys = Arc::clone(&cards.host.keys);
    cx.update(|cx| {
        keys.publish(&[], cx);
        keys.publish(std::slice::from_ref(&target), cx);
    });
    let mut changes = keys.changes();
    let reissued = target.clone();
    *cards.keyboard.next.lock().unwrap() = Some(Box::new(move |_| {
        assert_eq!(keys.status(&reissued), Some(Pending));
        assert_eq!(changes.next().now_or_never(), None);
        Ok(())
    }));
    finish(Err(Error::busy("taken")));
    assert_eq!(cards.host.keys.status(&target), Some(Registered));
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
    let first = cards.show(cx, "a", &[YES, NO]);
    cx.run_until_parked();
    let failed = take.try_recv().unwrap();
    assert_eq!(cards.host.keys.status(&first), Some(Unavailable));
    assert_eq!(cards.host.keys.status(&cards.host.targets.borrow()[1]), Some(Registered));
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(NO).unwrap()]);
    let second = cards.show(cx, "b", &[YES, NO]);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&first), None);
    assert_eq!(cards.host.keys.status(&second), Some(Registered));
    failed(Press::Down);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&second);
}

#[gpui::test]
fn aliases_neither_steal_a_command_nor_choose_between_buttons(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let (send, command) = mpsc::channel();
    cards.hotkeys.bind("command", "one", YES, false, move || send.send(()).unwrap()).unwrap();
    let aliases = ["Control+Option+y", YES];
    for keys in [&aliases[..1], &aliases[..]] {
        cards.show(cx, "a", keys);
        cx.run_until_parked();
        cards.keyboard.on(YES)(Press::Down);
        cards.keyboard.on(YES)(Press::Up);
        assert_eq!(command.try_recv(), Ok(()));
        assert!(cards.inbox.try_recv().is_err());
    }
    cards.hotkeys.release("command");
    cards.show(cx, "b", &aliases);
    cx.run_until_parked();
    assert!(cards.keyboard.held().is_empty());
    let only = cards.show(cx, "c", &aliases[..1]);
    cx.run_until_parked();
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(YES).unwrap()]);
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&only);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn a_third_match_cannot_revive_a_conflict_or_block_another_key(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let mut card = Cards::banner("a", &[YES, NO, "Control+Alt+Y", "Ctrl+F5", YES, "Ctrl+F05"]);
    card.sealed = true;
    card.buttons[0].after_reading = true;
    card.buttons[2].confirm = "sure?".into();
    cards.offer(cx, card);
    cx.run_until_parked();
    let targets = cards.host.targets.borrow().clone();
    assert_eq!(targets.len(), 6);
    assert_eq!(
        targets.iter().map(|target| cards.host.keys.status(target)).collect::<Vec<_>>(),
        [Conflict, Registered, Conflict, Conflict, Conflict, Conflict].map(Some),
    );
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(NO).unwrap()]);
    cards.keyboard.on(NO)(Press::Down);
    cards.hit(&targets[1]);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn identical_buttons_conflict_but_copies_of_one_target_do_not(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let mut card = Cards::banner("a", &[YES, YES]);
    card.buttons[1] = card.buttons[0].clone();
    cards.offer(cx, card);
    cx.run_until_parked();
    let targets = cards.host.targets.borrow().clone();
    assert!(targets[0] != targets[1]);
    assert!(cards.keyboard.held().is_empty());
    let first = &targets[0];
    cx.update(|cx| cards.host.keys.publish(&[first.clone(), first.clone()], cx));
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(first), Some(Registered));
    assert_eq!(cards.host.keys.status(&targets[1]), None);
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(YES).unwrap()]);
    let old = cards.keyboard.on(YES);
    old(Press::Down);
    old(Press::Up);
    cards.hit(first);
    cx.update(|cx| cards.host.keys.publish(&[first.clone(), targets[1].clone(), first.clone()], cx));
    assert!(targets.iter().all(|target| cards.host.keys.status(target) == Some(Conflict)));
    old(Press::Down);
    cx.run_until_parked();
    assert!(cards.keyboard.held().is_empty());
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn the_island_omits_disabled_busy_and_unkeyed_buttons_before_matching(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let mut card = Cards::banner("a", &["Control+Alt+Y", "Ctrl+Option+Y", "", YES]);
    card.sealed = true;
    card.buttons[0].disabled = true;
    card.buttons[1].busy = true;
    cards.offer(cx, card);
    cx.run_until_parked();
    let targets = cards.host.targets.borrow().clone();
    assert_eq!(targets.iter().map(CardKeyTarget::key).collect::<Vec<_>>(), [YES]);
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&targets[0]);
}

#[gpui::test]
fn a_conflict_while_down_keeps_the_queued_hit_and_waits_for_release(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let original = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let old = cards.keyboard.on(YES);
    let before = Instant::now();
    old(Press::Down);
    let after = Instant::now();
    let conflict = cards.show(cx, "b", &[YES, YES]);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&original), None);
    assert_eq!(cards.host.keys.status(&conflict), Some(Conflict));
    feedback.changed();
    feedback.gone(&original);
    feedback.check(&conflict, Conflict, Conflict);
    let alias = cards.show(cx, "aliases", &[YES, "Control+Option+y"]);
    cx.run_until_parked();
    feedback.changed();
    feedback.gone(&conflict);
    for target in cards.host.targets.borrow().iter() {
        feedback.check(target, Conflict, Conflict);
    }
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(YES).unwrap()]);
    old(Press::Down);
    feedback.quiet();
    let restored = cards.show(cx, "c", &["Control+Option+y"]);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&restored), Some(Pending));
    feedback.changed();
    feedback.gone(&alias);
    feedback.check(&restored, Pending, Pending);
    cards.keyboard.on(YES)(Press::Down);
    assert!((before..=after).contains(&cards.hit(&original)));
    assert!(cards.inbox.try_recv().is_err());
    feedback.quiet();
    old(Press::Up);
    cx.run_until_parked();
    assert_eq!(cards.host.keys.status(&restored), Some(Registered));
    feedback.changed();
    feedback.check(&restored, Registered, Registered);
    old(Press::Down);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&restored);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn consecutive_cards_can_each_use_the_same_key(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    cards.keyboard.on(YES)(Press::Down);
    feedback.check(&first, Registered, Registered);
    feedback.quiet();
    let mut next = Cards::banner("b", &[YES]);
    next.plugin = "other".into();
    cards.offer(cx, next);
    cards.island.update(cx, |island, window, cx| island.withdraw("request", "same", window, cx)).unwrap();
    let second = cards.host.targets.borrow()[0].clone();
    assert!(first != second);
    assert_eq!(cards.host.keys.status(&first), None);
    assert_eq!(cards.host.keys.status(&second), Some(Registered));
    feedback.changed();
    feedback.gone(&first);
    feedback.check(&second, Registered, Pending);
    cx.run_until_parked();
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&first);
    assert!(cards.inbox.try_recv().is_err());
    feedback.quiet();
    cards.keyboard.on(YES)(Press::Up);
    feedback.changed();
    feedback.check(&second, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&second);
    feedback.quiet();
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
