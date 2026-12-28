use std::sync::{Mutex, atomic::{AtomicUsize, Ordering}, mpsc};

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme};
use app_shell_core::{place::Rect, tray::Display};
use app_shell_native::Pixels;
use app_shell_settings::AtLogin::{Blocked, Elsewhere, Off, On};
use app_shell_ui::tray::words::Word as TrayWord;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, point, px};

use super::*;

type After = Box<dyn FnOnce(&Item) -> Result<(), String> + Send>;

#[derive(Default)]
struct Item {
    value: Mutex<Option<AtLogin>>,
    reads: AtomicUsize,
    writes: Mutex<Vec<bool>>,
    after: Mutex<Option<After>>,
}

impl Item {
    fn put(&self, value: Option<AtLogin>) {
        *self.value.lock().unwrap() = value;
    }

    fn counts(&self, reads: usize, writes: &[bool]) {
        assert_eq!(self.reads.load(Ordering::Relaxed), reads);
        assert_eq!(self.writes.lock().unwrap().as_slice(), writes);
    }
}

impl LoginItem for Item {
    fn now(&self) -> Option<AtLogin> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        *self.value.lock().unwrap()
    }

    fn set(&self, on: bool) -> Result<(), String> {
        self.writes.lock().unwrap().push(on);
        self.put(Some(if on { On } else { Off }));
        let after = self.after.lock().unwrap().take();
        after.map_or(Ok(()), |after| after(self))
    }
}

struct Bench {
    saves: Arc<LoginSaves>,
    changes: Arc<Changes>,
    item: Arc<Item>,
    state: State,
    inbox: UnboundedReceiver<Event>,
}

impl Bench {
    fn new(value: Option<AtLogin>) -> Self {
        let (events, inbox) = unbounded();
        let changes = Arc::new(Changes::default());
        let item = Arc::new(Item::default());
        item.put(value);
        let observed = Watched { item: item.clone(), changes: changes.clone(), events };
        let saves = Arc::new(LoginSaves::new(Arc::new(observed)));
        Self { saves, changes, item, state: State::default(), inbox }
    }

    fn read(&mut self) -> Report {
        let ticket = self.state.probe(&self.saves).unwrap();
        Report::Read(ticket, Sample::read(&self.saves, &self.changes))
    }

    fn open(&mut self) {
        self.state.close();
        let read = self.read();
        let notice = self.accept(read).unwrap();
        assert!(!notice.reload && notice.warning.is_none());
    }

    fn begin(&mut self, target: bool) -> Option<Arc<Save>> {
        self.state.begin(&self.saves, target, Instant::now(), self.changes.revision())
    }

    fn before_publish<T>(&mut self, save: &Save, click: impl FnOnce(&mut Self) -> T) -> T {
        let mut next = None;
        save.done.get_or_init(|| {
            let done = save.write(&self.saves, &self.changes);
            next = Some(click(self));
            done
        });
        next.unwrap()
    }

    fn accept(&mut self, report: Report) -> Option<Notice> {
        self.state.accept(&self.saves, report, Instant::now(), self.changes.revision())
    }

    fn written(&mut self) -> Option<Notice> {
        let Event::Autostart(event) = self.inbox.try_recv().unwrap() else { panic!("missing write") };
        self.accept(event.0)
    }

    fn finish(&mut self, save: Arc<Save>) -> Notice {
        let notice = self.accept(Report::Saved(save.clone())).unwrap();
        assert!(!self.saves.take(&save.done.get().unwrap().0));
        assert!(self.accept(Report::Saved(save)).is_none());
        notice
    }
}

#[test]
fn off_cancels_a_queued_enable_even_when_workers_run_in_reverse() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let enable = bench.begin(true).unwrap();
    let disable = bench.begin(false).unwrap();
    bench.item.counts(1, &[]);
    disable.run(&bench.saves, &bench.changes);
    enable.run(&bench.saves, &bench.changes);
    assert_eq!(enable.done.get().unwrap().0.result, LoginOutcome::Superseded);
    assert_eq!(disable.done.get().unwrap().0.result, LoginOutcome::Unchanged);
    assert!(bench.accept(Report::Saved(enable)).is_none());
    let notice = bench.finish(disable);
    assert!(!notice.reload && notice.warning.is_none());
    assert_eq!(bench.state.shown.unwrap().now, Some(Off));
    bench.item.counts(3, &[]);
}

#[test]
fn a_completed_write_is_confirmed_before_the_next_click_even_if_its_event_is_late() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let enable = bench.begin(true).unwrap();
    enable.run(&bench.saves, &bench.changes);
    let disable = bench.begin(false).unwrap();
    disable.run(&bench.saves, &bench.changes);
    assert!(bench.written().is_none());
    let notice = bench.finish(disable);
    assert!(notice.reload && notice.warning.is_none());
    assert!(bench.written().is_none());
    assert!(bench.accept(Report::Saved(enable)).is_none());
    assert_eq!(bench.state.shown.unwrap().now, Some(Off));
    bench.item.counts(5, &[true, false]);
}

#[test]
fn reversing_after_the_queue_finishes_does_not_need_the_published_receipt() {
    for (initial, on, changed) in [(Off, true, On), (On, false, Off)] {
        let mut bench = Bench::new(Some(initial));
        bench.open();
        let first = bench.begin(on).unwrap();
        bench.item.counts(1, &[]);
        let last = bench.before_publish(&first, |bench| {
            assert_eq!(*bench.item.value.lock().unwrap(), Some(changed));
            assert!(bench.written().is_none());
            bench.begin(!on).unwrap()
        });
        bench.item.counts(3, &[on]);
        last.run(&bench.saves, &bench.changes);
        let notice = bench.finish(last);
        assert!(notice.reload && notice.warning.is_none());
        assert!(bench.accept(Report::Saved(first)).is_none());
        assert!(bench.written().is_none());
        assert_eq!(*bench.item.value.lock().unwrap(), Some(initial));
        assert_eq!(bench.state.shown.unwrap().switch(), Some(!on));
        bench.item.counts(5, &[on, !on]);
    }
}

#[test]
fn on_off_on_skips_a_queued_disable_and_reverses_a_completed_one() {
    for completed in [false, true] {
        let mut bench = Bench::new(Some(Off));
        bench.open();
        let first = bench.begin(true).unwrap();
        let second = bench.before_publish(&first, |bench| bench.begin(false).unwrap());
        bench.item.counts(3, &[true]);
        let last = if completed {
            let last = bench.before_publish(&second, |bench| bench.begin(true).unwrap());
            bench.item.counts(5, &[true, false]);
            last
        } else {
            let last = bench.begin(true).unwrap();
            second.run(&bench.saves, &bench.changes);
            bench.item.counts(4, &[true]);
            last
        };
        assert!(bench.accept(Report::Saved(second)).is_none());
        last.run(&bench.saves, &bench.changes);
        let notice = bench.finish(last);
        assert!(notice.reload && notice.warning.is_none());
        assert!(bench.accept(Report::Saved(first)).is_none());
        assert_eq!(*bench.item.value.lock().unwrap(), Some(On));
        assert_eq!(bench.state.shown.unwrap().switch(), Some(true));
        if completed {
            bench.item.counts(7, &[true, false, true]);
        } else {
            bench.item.counts(5, &[true]);
        }
    }
}

#[test]
fn an_expired_switch_cannot_replace_a_finished_request_during_publication() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let enable = bench.begin(true).unwrap();
    bench.before_publish(&enable, |bench| {
        let expired = bench.state.shown.unwrap().read_at + VALID_FOR;
        assert!(bench.state.begin(&bench.saves, false, expired, bench.changes.revision()).is_none());
    });
    let expired = enable.done.get().unwrap().1.read_at + VALID_FOR;
    assert!(bench.state.begin(&bench.saves, false, expired, bench.changes.revision()).is_none());
    let notice = bench.state.accept(&bench.saves, Report::Saved(enable), expired, bench.changes.revision()).unwrap();
    assert!(notice.reload && notice.warning.is_none());
    assert!(bench.state.shown.is_none());
    assert_eq!(*bench.item.value.lock().unwrap(), Some(On));
    bench.item.counts(3, &[true]);
}

#[test]
fn a_click_during_the_write_uses_the_original_until_the_shared_queue_confirms_it() {
    let pending = if cfg!(target_os = "macos") { Word::LoginPendingMac } else { Word::LoginPending };
    let failed = if cfg!(target_os = "macos") { Word::LoginFailedMac } else { Word::LoginFailed };
    for (after, refused, warning) in [
        (Some(On), false, None), (Some(Blocked), false, Some(pending)),
        (Some(Off), true, Some(failed)), (Some(On), true, Some(failed)),
        (Some(Elsewhere), false, Some(Word::SaveConflict)), (None, false, Some(Word::LoginUnknown)),
    ] {
        let mut bench = Bench::new(Some(Off));
        bench.open();
        let enable = bench.begin(true).unwrap();
        let (send, receive) = mpsc::channel();
        let mut state = std::mem::take(&mut bench.state);
        let (saves, changes) = (bench.saves.clone(), bench.changes.clone());
        *bench.item.after.lock().unwrap() = Some(Box::new(move |item| {
            let disable = state.begin(&saves, false, Instant::now(), changes.revision()).unwrap();
            send.send((state, disable)).unwrap();
            item.put(after);
            if refused { Err("refused".into()) } else { Ok(()) }
        }));
        enable.run(&bench.saves, &bench.changes);
        let (state, disable) = receive.try_recv().unwrap();
        bench.state = state;
        assert!(bench.accept(Report::Saved(enable)).is_none());
        disable.run(&bench.saves, &bench.changes);
        let notice = bench.finish(disable);
        assert_eq!(notice.warning, warning);
        let final_value = if warning.is_none() { Some(Off) } else { after };
        assert_eq!(*bench.item.value.lock().unwrap(), final_value);
        assert_eq!(bench.state.shown.unwrap().now, final_value);
        if warning.is_none() {
            assert!(notice.reload);
            bench.item.counts(5, &[true, false]);
        } else {
            bench.item.counts(3, &[true]);
        }
    }
}

#[test]
fn only_a_visible_confirmed_switch_can_be_changed() {
    for value in [Some(Blocked), Some(Elsewhere), None] {
        let mut bench = Bench::new(value);
        bench.open();
        let shown = bench.state.shown.unwrap();
        assert_eq!(shown.now, value);
        assert_eq!(shown.switch(), None);
        assert!(bench.begin(true).is_none());
        assert!(bench.begin(false).is_none());
        bench.item.counts(1, &[]);
    }
    let mut bench = Bench::new(Some(On));
    assert!(bench.begin(true).is_none());
    bench.open();
    assert!(bench.begin(true).is_none());
    let expired = bench.state.shown.unwrap().read_at + VALID_FOR;
    assert!(bench.state.begin(&bench.saves, false, expired, bench.changes.revision()).is_none());
    bench.item.counts(1, &[]);
}

#[test]
fn the_system_can_block_or_redirect_startup_between_drawing_and_saving() {
    for value in [Some(Blocked), Some(Elsewhere), None] {
        let mut bench = Bench::new(Some(Off));
        bench.open();
        let enable = bench.begin(true).unwrap();
        bench.item.put(value);
        enable.run(&bench.saves, &bench.changes);
        let notice = bench.finish(enable);
        assert!(notice.warning.is_some());
        assert_eq!(bench.state.shown.unwrap().now, value);
        assert_eq!(bench.state.shown.unwrap().switch(), None);
        bench.item.counts(2, &[]);
    }
}

#[test]
fn pending_approval_or_a_failed_write_reports_the_actual_readback_once() {
    for (after, failed, visible) in [
        (Some(Blocked), false, None), (Some(Off), true, Some(false)),
        (Some(On), true, Some(true)), (None, true, None), (Some(Blocked), true, None),
    ] {
        let mut bench = Bench::new(Some(Off));
        bench.open();
        *bench.item.after.lock().unwrap() = Some(Box::new(move |item| {
            item.put(after);
            if failed { Err("refused".into()) } else { Ok(()) }
        }));
        let save = bench.begin(true).unwrap();
        assert!(bench.before_publish(&save, |bench| bench.begin(false)).is_none());
        assert!(bench.begin(false).is_none());
        assert!(bench.written().is_none());
        let notice = bench.finish(save);
        let expected = match (failed, cfg!(target_os = "macos")) {
            (true, true) => Word::LoginFailedMac,
            (true, false) => Word::LoginFailed,
            (false, true) => Word::LoginPendingMac,
            (false, false) => Word::LoginPending,
        };
        assert_eq!(notice.warning, Some(expected));
        assert_eq!(bench.state.shown.unwrap().now, after);
        assert_eq!(bench.state.shown.unwrap().switch(), visible);
        bench.item.counts(3, &[true]);
    }
}

#[test]
fn undo_in_another_window_owns_its_receipt_and_the_tray_only_refreshes() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let enable = bench.begin(true).unwrap();
    let receipt = bench.before_publish(&enable, |bench| {
        let undo = bench.saves.begin_checked(On, false);
        assert!(bench.begin(false).is_none());
        bench.saves.save(&undo)
    });
    assert_eq!(receipt.result, LoginOutcome::Saved);
    assert!(bench.begin(false).is_none());
    let stale = bench.finish(enable);
    assert!(!stale.reload && stale.warning.is_none());
    assert!(bench.state.shown.is_none());
    assert!(bench.saves.take(&receipt));
    assert!(!bench.saves.take(&receipt));
    let current = bench.read();
    assert!(bench.accept(current).is_some());
    assert!(bench.written().is_none());
    assert!(bench.written().is_none());
    assert_eq!(bench.state.shown.unwrap().now, Some(Off));
    bench.item.counts(6, &[true, false]);
}

#[test]
fn a_read_before_reopening_or_another_write_cannot_replace_the_switch() {
    let mut bench = Bench::new(Some(On));
    let old = bench.read();
    assert!(bench.state.probe(&bench.saves).is_none());
    bench.item.put(Some(Off));
    bench.open();
    assert!(bench.accept(old).is_none());
    assert_eq!(bench.state.shown.unwrap().now, Some(Off));
    let delayed = bench.read();
    let receipt = bench.saves.save(&bench.saves.begin(Off, true));
    assert!(bench.saves.take(&receipt));
    assert!(bench.written().is_none());
    let stale = bench.accept(delayed).unwrap();
    assert!(!stale.reload && stale.warning.is_none());
    assert!(bench.state.shown.is_none());
    bench.open();
    assert_eq!(bench.state.shown.unwrap().now, Some(On));
    bench.item.counts(6, &[true]);
}

#[test]
fn a_newer_window_can_cancel_an_enable_before_either_worker_starts() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let enable = bench.begin(true).unwrap();
    let cancel = bench.saves.begin(Off, false);
    enable.run(&bench.saves, &bench.changes);
    let receipt = bench.saves.save(&cancel);
    assert_eq!(receipt.result, LoginOutcome::Unchanged);
    assert!(bench.saves.take(&receipt));
    let stale = bench.finish(enable);
    assert!(!stale.reload && stale.warning.is_none());
    let read = bench.read();
    assert!(bench.accept(read).is_some());
    assert_eq!(bench.state.shown.unwrap().now, Some(Off));
    bench.item.counts(4, &[]);
}

#[test]
fn a_write_in_another_window_invalidates_the_open_switch_before_its_event_arrives() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let receipt = bench.saves.save(&bench.saves.begin(Off, true));
    assert!(bench.saves.take(&receipt));
    assert!(bench.begin(true).is_none());
    let notice = bench.written().unwrap();
    assert!(!notice.reload && notice.warning.is_none());
    let read = bench.read();
    assert!(bench.accept(read).is_some());
    assert_eq!(bench.state.shown.unwrap().now, Some(On));
    bench.item.counts(4, &[true]);
}

#[test]
fn a_write_from_another_window_releases_a_reopened_card_before_the_old_worker_returns() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let enable = bench.begin(true).unwrap();
    bench.state.close();
    assert!(bench.state.probe(&bench.saves).is_none());
    let receipt = bench.saves.save(&bench.saves.begin(Off, true));
    assert!(bench.saves.take(&receipt));
    let invalidated = bench.written().unwrap();
    assert!(!invalidated.reload && invalidated.warning.is_none());
    let current = bench.read();
    assert!(bench.accept(current).is_some());
    enable.run(&bench.saves, &bench.changes);
    assert!(bench.accept(Report::Saved(enable)).is_none());
    assert_eq!(bench.state.shown.unwrap().now, Some(On));
    bench.item.counts(5, &[true]);
}

#[test]
fn reopening_while_saving_waits_for_one_new_read_instead_of_replaying_the_receipt() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let enable = bench.begin(true).unwrap();
    bench.state.close();
    assert!(bench.state.probe(&bench.saves).is_none());
    enable.run(&bench.saves, &bench.changes);
    bench.item.put(Some(Elsewhere));
    let notice = bench.finish(enable);
    assert!(notice.reload && notice.warning.is_none());
    assert!(bench.state.shown.is_none());
    let current = bench.read();
    assert!(bench.accept(current).is_some());
    assert_eq!(bench.state.shown.unwrap().now, Some(Elsewhere));
    bench.item.counts(4, &[true]);
}

#[test]
fn shutdown_between_dispatch_and_the_system_lock_stops_the_queued_write() {
    let mut bench = Bench::new(Some(Off));
    bench.open();
    let save = bench.begin(true).unwrap();
    bench.changes.stop();
    save.run(&bench.saves, &bench.changes);
    assert_eq!(save.done.get().unwrap().0.result, LoginOutcome::Unread);
    assert!(bench.inbox.try_recv().is_err());
    bench.item.counts(1, &[]);
}

struct Forward;

impl TrayHost for Forward {
    fn deed(&self, deed: Deed, _: &mut App) {
        panic!("unexpected forwarded deed {deed:?}");
    }
}

#[gpui::test]
fn the_real_switch_uses_the_desk_and_quit_ignores_late_events(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let desk = Arc::new(Desk::new(Preferences::open(home.path().join("settings.json")).0));
    let item = Arc::new(Item::default());
    item.put(Some(Off));
    let (events, mut inbox) = unbounded();
    let login = Login::new(desk.clone(), Some(item.clone()), events);
    let card = cx.update(|cx| {
        app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx);
        cx.new(|cx| {
            let host = login.host(Rc::new(Forward), cx.weak_entity());
            let display = Display { area: Rect::new(0, 0, 1920, 1080), work: Rect::new(0, 0, 1920, 1040), scale: 1.0 };
            let mut card = TrayCard::headless(host, vec![display], (1710, 1060), cx);
            login.layout(TrayStyle::Entry, &mut card, cx);
            card
        })
    });
    cx.update(|cx| card.update(cx, |card, cx| {
        card.clicked(Pixels::new(1700, 1050, 24, 24), cx);
        login.refresh(card, cx);
    }));
    cx.run_until_parked();
    let Event::Autostart(read) = inbox.try_recv().unwrap() else { panic!("missing probe") };
    cx.update(|cx| card.update(cx, |card, cx| assert!(login.receive(read, card, cx).is_some())));
    cx.run_until_parked();
    let window = cx.windows()[0];
    let mut view = VisualTestContext::from_window(window, cx);
    view.simulate_accessibility_activation();
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    let at = view.update(|window, _| {
        let label = TrayWord::starts_with_system().text(Lang::En);
        let tree = window.last_a11y_tree_update().unwrap();
        let bounds = tree.nodes.iter().find(|(_, node)| node.label() == Some(label)).unwrap().1.bounds().unwrap();
        let scale = f64::from(window.scale_factor());
        let center = |a: f64, b: f64| px(((a + b) / 2.0 / scale) as f32);
        point(center(bounds.x0, bounds.x1), center(bounds.y0, bounds.y1))
    });
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    let saves = desk.login_saves().unwrap();
    let request = login.state.borrow().pending.as_ref().unwrap().request.clone();
    assert!(saves.is_current(&request));
    item.counts(3, &[true]);
    let cancel = saves.begin_checked(On, false);
    let receipt = saves.save(&cancel);
    assert!(saves.take(&receipt));
    assert_eq!(receipt.now, Some(Off));
    login.stop();
    let mut replies = 0;
    while let Ok(Event::Autostart(event)) = inbox.try_recv() {
        if matches!(&event.0, Report::Saved(_)) {
            replies += 1;
        }
        cx.update(|cx| card.update(cx, |card, cx| assert!(login.receive(event, card, cx).is_none())));
    }
    assert_eq!(replies, 1);
    cx.update(|cx| card.update(cx, |card, cx| {
        login.refresh(card, cx);
        login.press(true, card, cx);
    }));
    cx.run_until_parked();
    assert!(inbox.try_recv().is_err());
    item.counts(5, &[true, false]);
    assert_eq!(*item.value.lock().unwrap(), Some(Off));
}
