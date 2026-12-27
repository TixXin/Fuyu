use std::{pin::pin, sync::{Arc, Mutex, mpsc}, time::{Duration, Instant}};

use app_shell_core::{arbiter::{banner::Banner, outlet::Errand}, tray::IslandStep};
use app_shell_native::{Toast, ToastTold};
use app_shell_settings::BehaviorError::WriteFailed;
use app_shell_ui::tray::TrayHost;
use futures::{FutureExt, channel::mpsc::unbounded};
use gpui::TestAppContext;
use serde_json::json;

use super::{Attempt, FUYU, Lang, Queue, Slips, message};
use super::super::{Bridge, Deed, Event, ISLAND, Quiet, Report, tests::{DEFAULT, refresh, setup}};
use crate::toasts::{Cover, Post, Slip, heard};

type Pause = Mutex<Option<Box<dyn FnOnce() + Send>>>;

#[derive(Default)]
struct Sent {
    shown: Mutex<Vec<Toast>>,
    closed: Mutex<Vec<String>>,
    cover: Mutex<Cover>,
    finished: Mutex<usize>,
    checking: Pause,
    showing: Pause,
}

fn pause_once(at: &Pause) {
    let pause = at.lock().unwrap().take();
    if let Some(pause) = pause {
        pause();
    }
}

fn pause_during(at: &Pause, send: impl FnOnce() + Send + 'static) -> impl FnOnce() {
    let (entered, ready) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    *at.lock().unwrap() = Some(Box::new(move || {
        entered.send(()).unwrap();
        let _ = wait.recv();
    }));
    let worker = std::thread::spawn(send);
    ready.recv_timeout(Duration::from_secs(5)).expect("notification did not reach the receiver");
    move || {
        resume.send(()).unwrap();
        worker.join().unwrap();
    }
}

impl Post for Arc<Sent> {
    fn show(&self, toast: Toast) {
        self.shown.lock().unwrap().push(toast);
        pause_once(&self.showing);
    }

    fn close(&self, id: &str) {
        self.closed.lock().unwrap().push(id.to_owned());
    }

    fn sweep(&self) {}

    fn finish(&self, _: Duration) {
        *self.finished.lock().unwrap() += 1;
    }
}

fn notifications() -> (Arc<Slips>, Arc<Sent>, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let sent = Arc::new(Sent::default());
    let cover = Arc::clone(&sent);
    let slips = Slips::with(
        Box::new(Arc::clone(&sent)),
        Box::new(|_, _| None),
        Box::new(move || {
            let state = *cover.cover.lock().unwrap();
            pause_once(&cover.checking);
            Some(state)
        }),
        Lang::Zh,
        folder.path().join("tray.png"),
    );
    (Arc::new(slips), sent, folder)
}

fn finish(cx: &mut TestAppContext, attempt: Attempt, shown: bool, text: &str, slips: &Arc<Slips>) {
    let (text, slips) = (text.to_owned(), Arc::clone(slips));
    cx.update(|cx| cx.spawn(async move |cx| attempt.finish(shown, text, slips, cx).await).detach());
    cx.run_until_parked();
}

#[test]
fn a_new_click_or_a_changed_value_retires_the_previous_warning() {
    let (_home, kept, desk) = setup();
    let tray = Quiet::default();
    let mut first = tray.0.borrow_mut().warn(DEFAULT);
    let unchanged = refresh(&tray, &kept, &desk);
    assert!(tray.accept(unchanged).is_some());
    assert!(matches!(first.stop.try_recv(), Ok(None)));
    kept.set(ISLAND, &json!({"scenes":{"quiet_in_fullscreen":!DEFAULT}})).unwrap();
    let changed = refresh(&tray, &kept, &desk);
    assert!(tray.accept(changed).is_some());
    assert!(first.stop.try_recv().is_err());
    let mut second = tray.0.borrow_mut().warn(!DEFAULT);
    assert!(tray.0.borrow_mut().start(DEFAULT));
    assert!(second.stop.try_recv().is_err());
}

#[gpui::test]
fn a_visible_popup_and_a_cancelled_fallback_neither_post_nor_close(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    let mut queue = Queue::default();
    finish(cx, queue.warn(false), true, "visible", &slips);
    let app = cx.to_async();
    let mut queued = pin!(queue.warn(false).finish(false, "late".into(), slips.clone(), &app));
    assert!(queued.as_mut().now_or_never().is_none());
    assert!(queue.start(true));
    cx.run_until_parked();
    assert_eq!(queued.now_or_never(), Some(()));
    drop(queue);
    let abandoned = Queue::default().warn(true);
    finish(cx, abandoned, false, "abandoned", &slips);
    assert!(sent.shown.lock().unwrap().is_empty());
    assert!(sent.closed.lock().unwrap().is_empty());
}

#[gpui::test]
fn retry_withdraws_the_silent_host_notification_once_even_when_the_save_succeeds(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    let (_home, kept, desk) = setup();
    let (bridge, _teller) = Bridge::new(true);
    let (events, mut inbox) = unbounded();
    let tray = Quiet::listen(&bridge, events.clone());
    let before = refresh(&tray, &kept, &desk);
    assert_eq!(tray.accept(before).unwrap().1, DEFAULT);
    let text = message(Lang::Zh, DEFAULT, WriteFailed);
    let failed = tray.0.borrow_mut().warn(DEFAULT);
    finish(cx, failed, false, &text, &slips);
    let shown = sent.shown.lock().unwrap().clone();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, text);
    assert!(shown[0].silent && !shown[0].passive);
    let Some(Slip::Shown { plugin, id }) = heard(ToastTold::Shown { id: shown[0].id.clone() }) else {
        panic!("missing notification identity");
    };
    assert_eq!(plugin, FUYU);
    assert!(sent.closed.lock().unwrap().is_empty());
    cx.update(|cx| bridge.deed(Deed::Quiet(!DEFAULT), cx));
    assert_eq!(*sent.closed.lock().unwrap(), [shown[0].id.clone()]);
    let Event::TrayDeed(Deed::Quiet(target)) = inbox.try_recv().unwrap() else { panic!("missing retry") };
    let desk = Arc::new(desk);
    tray.save(target, desk.clone(), events, &mut cx.to_async());
    cx.run_until_parked();
    assert!(matches!(inbox.try_recv(), Ok(Event::Tastes)));
    let after = refresh(&tray, &kept, &desk);
    assert_eq!(tray.accept(after).unwrap().1, !DEFAULT);
    assert_eq!(tray.0.borrow_mut().take_result(!DEFAULT), Some(Ok(())));
    drop(tray);
    assert_eq!(sent.shown.lock().unwrap().len(), 1);
    assert_eq!(sent.closed.lock().unwrap().len(), 1);
    slips.send(Errand::Show(Banner { plugin, id, title: "probe".into(), ..Banner::default() }));
    assert!(!sent.shown.lock().unwrap()[1].silent);
}

#[gpui::test]
fn the_first_handoff_can_finish_after_the_next_failure_without_closing_it(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    let mut queue = Queue::default();
    let app = cx.to_async();
    let mut first = pin!(queue.warn(false).finish(false, "A".into(), slips.clone(), &app));
    assert!(first.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    assert_eq!(sent.shown.lock().unwrap().len(), 1);
    finish(cx, queue.warn(false), false, "B", &slips);
    assert_eq!(first.now_or_never(), Some(()));
    let shown = sent.shown.lock().unwrap().clone();
    assert_eq!(shown.iter().map(|toast| toast.title.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    assert_ne!(shown[0].id, shown[1].id);
    assert!(shown.iter().all(|toast| toast.silent));
    assert_eq!(*sent.closed.lock().unwrap(), [shown[0].id.clone()]);
    drop(queue);
    assert_eq!(*sent.closed.lock().unwrap(), [shown[0].id.clone(), shown[1].id.clone()]);
}

#[gpui::test]
fn a_late_refusal_does_not_remove_the_next_failure_from_the_cover_queue(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    let mut queue = Queue::default();
    finish(cx, queue.warn(false), false, "A", &slips);
    let first = sent.shown.lock().unwrap()[0].id.clone();
    *sent.cover.lock().unwrap() = Cover { locked: true, hides: true };
    let second = queue.warn(false);
    assert_eq!(sent.closed.lock().unwrap().as_slice(), std::slice::from_ref(&first));
    finish(cx, second, false, "B", &slips);
    let Some(Slip::Refused { plugin, id }) = heard(ToastTold::Refused { id: first }) else {
        panic!("missing late receipt");
    };
    slips.refused(&plugin, &id);
    *sent.cover.lock().unwrap() = Cover::default();
    slips.look(false, Instant::now());
    let shown = sent.shown.lock().unwrap().clone();
    assert_eq!(shown.len(), 3);
    assert_ne!(shown[0].id, shown[1].id);
    assert_eq!(shown[2].id, shown[1].id);
    assert_eq!(shown[2].title, "B");
    assert!(shown[2].silent && shown[2].passive);
    assert_eq!(sent.closed.lock().unwrap().len(), 1);
    drop(queue);
    assert_eq!(*sent.closed.lock().unwrap(), [shown[0].id.clone(), shown[1].id.clone()]);
}

#[gpui::test]
fn changing_the_switch_while_locked_prevents_only_that_warning_from_returning(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    let (_home, kept, desk) = setup();
    let tray = Quiet::default();
    *sent.cover.lock().unwrap() = Cover { locked: true, hides: true };
    let warning = tray.0.borrow_mut().warn(DEFAULT);
    let id = warning.id.clone();
    let app = cx.to_async();
    let mut receipt = pin!(warning.finish(false, "A".into(), slips.clone(), &app));
    assert!(receipt.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    slips.send(Errand::Show(Banner { plugin: "other".into(), id, title: "other".into(), ..Banner::default() }));
    let hidden = sent.shown.lock().unwrap().clone();
    assert_eq!(hidden.len(), 2);
    assert_ne!(hidden[0].title, "A");
    kept.set(ISLAND, &json!({"open_delay_ms":215})).unwrap();
    let unchanged = refresh(&tray, &kept, &desk);
    assert_eq!(tray.accept(unchanged).unwrap().1, DEFAULT);
    assert!(sent.closed.lock().unwrap().is_empty());
    kept.set(ISLAND, &json!({"scenes":{"quiet_in_fullscreen":!DEFAULT}})).unwrap();
    let changed = refresh(&tray, &kept, &desk);
    assert_eq!(tray.accept(changed).unwrap().1, !DEFAULT);
    assert_eq!(*sent.closed.lock().unwrap(), [hidden[0].id.clone()]);
    *sent.cover.lock().unwrap() = Cover::default();
    slips.look(false, Instant::now());
    slips.look(false, Instant::now());
    assert_eq!(receipt.now_or_never(), Some(()));
    assert_eq!(sent.closed.lock().unwrap().len(), 1);
    let shown = sent.shown.lock().unwrap();
    assert_eq!(shown.len(), 3);
    assert_eq!(shown[2].id, hidden[1].id);
    assert_eq!(shown[2].title, "other");
    assert!(shown[2].silent && shown[2].passive);
}

#[gpui::test]
fn turning_off_the_island_keeps_the_warning_until_the_tray_owner_leaves(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    let (bridge, _teller) = Bridge::new(true);
    let (events, mut inbox) = unbounded();
    let tray = Quiet::listen(&bridge, events);
    let warning = tray.0.borrow_mut().warn(false);
    finish(cx, warning, false, "A", &slips);
    cx.update(|cx| bridge.deed(Deed::Island(IslandStep::TurnOff), cx));
    assert!(matches!(inbox.try_recv(), Ok(Event::TrayDeed(Deed::Island(IslandStep::TurnOff)))));
    assert!(sent.closed.lock().unwrap().is_empty());
    drop(tray);
    let shown = sent.shown.lock().unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(*sent.closed.lock().unwrap(), [shown[0].id.clone()]);
    assert_eq!(*sent.finished.lock().unwrap(), 0);
}

#[gpui::test]
fn stopping_slips_blocks_late_work_and_leaves_shutdown_to_the_host(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    let mut queue = Queue::default();
    finish(cx, queue.warn(false), false, "A", &slips);
    slips.stop();
    finish(cx, queue.warn(false), false, "B", &slips);
    drop(queue);
    assert_eq!(sent.shown.lock().unwrap().len(), 1);
    assert!(sent.closed.lock().unwrap().is_empty());
    assert_eq!(*sent.finished.lock().unwrap(), 0);
    slips.finish();
    assert_eq!(*sent.finished.lock().unwrap(), 1);
}

fn reminder(plugin: &str, id: &str) -> Errand {
    Errand::Show(Banner { plugin: plugin.into(), id: id.into(), title: "same".into(), ..Banner::default() })
}

fn pressed(slips: &Slips, plugin: &str, id: &str, now: Instant, unread: bool) {
    let press = Slip::Pressed { plugin: plugin.into(), id: id.into(), action: None };
    let expected = if unread { Slip::Unread { plugin: plugin.into(), id: id.into() } } else { press.clone() };
    assert_eq!(slips.sorted(press, now, |_, _| false), Some(expected));
}

#[gpui::test]
fn unlocking_before_the_first_post_returns_skips_only_the_retired_warning(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    *sent.cover.lock().unwrap() = Cover { locked: true, hides: true };
    let mut queue = Queue::default();
    let first = queue.warn(false);
    let a = first.id.clone();
    let (post, returned) = first.fallback("same".into(), slips.clone()).unwrap();
    let resume = pause_during(&sent.showing, post);
    let now = Instant::now();
    pressed(&slips, FUYU, &a, now, true);
    assert!(queue.start(true));
    pressed(&slips, FUYU, &a, now, false);
    assert!(sent.closed.lock().unwrap().is_empty());
    assert_eq!(queue.next(Report { latest: Err(WriteFailed), result: Err(WriteFailed) }), None);
    assert_eq!(queue.take_result(false), Some(Err(WriteFailed)));
    let second = queue.warn(false);
    let b = second.id.clone();
    assert_ne!(a, b);
    finish(cx, second, false, "same", &slips);
    for plugin in ["@a/one", "@b/two"] {
        slips.send(reminder(plugin, &a));
    }
    let hidden = sent.shown.lock().unwrap().clone();
    assert_eq!(hidden.len(), 4);
    let sources: [(&str, &str); 4] = [(FUYU, &a), (FUYU, &b), ("@a/one", &a), ("@b/two", &a)];
    for (toast, (plugin, id)) in hidden.iter().zip(sources) {
        assert_eq!(heard(ToastTold::Shown { id: toast.id.clone() }), Some(Slip::Shown { plugin: plugin.into(), id: id.into() }));
        assert_eq!((toast.silent, toast.passive), (plugin == FUYU, false));
        assert_ne!(toast.title, "same");
    }
    *sent.cover.lock().unwrap() = Cover::default();
    slips.look(true, now);
    assert_eq!(sent.shown.lock().unwrap().len(), 4);
    slips.look(false, now);
    slips.look(false, now);
    assert!(sent.closed.lock().unwrap().is_empty());
    let shown = sent.shown.lock().unwrap().clone();
    assert_eq!(shown.len(), 7);
    for (old, again) in hidden[1..].iter().zip(&shown[4..]) {
        assert_eq!(again.id, old.id);
        assert_eq!(again.title, "same");
        assert!(again.silent && again.passive);
    }
    for (plugin, id) in sources {
        pressed(&slips, plugin, id, now, plugin != FUYU || id != a.as_str());
    }
    let up = Slip::Shown { plugin: FUYU.into(), id: a.clone() };
    assert_eq!(slips.sorted(up.clone(), now, |_, _| false), Some(up));
    resume();
    returned();
    assert_eq!(sent.closed.lock().unwrap().as_slice(), std::slice::from_ref(&hidden[0].id));
    drop(queue);
    assert_eq!(*sent.closed.lock().unwrap(), [hidden[0].id.clone(), hidden[1].id.clone()]);
    for (plugin, id) in sources {
        slips.send(reminder(plugin, id));
    }
    let probes = sent.shown.lock().unwrap();
    assert_eq!(probes.len(), 11);
    assert!(probes[7..].iter().all(|toast| !toast.silent && !toast.passive));
}

#[gpui::test]
fn a_retry_after_the_batch_was_taken_stops_the_pending_replay(cx: &mut TestAppContext) {
    let (slips, sent, _folder) = notifications();
    *sent.cover.lock().unwrap() = Cover { locked: true, hides: true };
    let mut queue = Queue::default();
    let first = queue.warn(false);
    let id = first.id.clone();
    slips.send(reminder("@a/one", &id));
    finish(cx, first, false, "same", &slips);
    slips.send(reminder("@b/two", &id));
    let hidden = sent.shown.lock().unwrap().clone();
    assert_eq!(hidden.len(), 3);
    *sent.cover.lock().unwrap() = Cover::default();
    let now = Instant::now();
    let lifting = slips.clone();
    let resume = pause_during(&sent.showing, move || lifting.look(false, now));
    assert_eq!(sent.shown.lock().unwrap()[3].id, hidden[0].id);
    assert!(queue.start(true));
    assert_eq!(sent.closed.lock().unwrap().as_slice(), std::slice::from_ref(&hidden[1].id));
    pressed(&slips, FUYU, &id, now, false);
    resume();
    slips.look(false, now);
    pressed(&slips, FUYU, &id, now, false);
    let shown = sent.shown.lock().unwrap();
    assert_eq!(shown.len(), 5);
    assert_eq!(shown[4].id, hidden[2].id);
    assert!(shown[3..].iter().all(|toast| toast.silent && toast.passive));
    assert_eq!(sent.closed.lock().unwrap().len(), 1);
}

#[test]
fn cancellation_while_checking_the_cover_posts_and_closes_nothing() {
    let (slips, sent, _folder) = notifications();
    *sent.cover.lock().unwrap() = Cover { locked: true, hides: true };
    let (_home, kept, desk) = setup();
    let tray = Quiet::default();
    let first = tray.0.borrow_mut().warn(DEFAULT);
    let id = first.id.clone();
    let (post, returned) = first.fallback("same".into(), slips.clone()).unwrap();
    let resume = pause_during(&sent.checking, post);
    kept.set(ISLAND, &json!({"scenes":{"quiet_in_fullscreen":!DEFAULT}})).unwrap();
    let changed = refresh(&tray, &kept, &desk);
    assert_eq!(tray.accept(changed).unwrap().1, !DEFAULT);
    resume();
    returned();
    *sent.cover.lock().unwrap() = Cover::default();
    slips.look(false, Instant::now());
    assert!(sent.shown.lock().unwrap().is_empty());
    assert!(sent.closed.lock().unwrap().is_empty());
    slips.send(reminder(FUYU, &id));
    assert!(!sent.shown.lock().unwrap()[0].silent);
}
