use std::{collections::VecDeque, rc::Weak, sync::Mutex};

use app_shell_core::{place::{Edge, Rect}, popup::{EdgeBar, EdgeRegion, logical}};
use app_shell_ui::PopupHost;
use fuyu_api::{BoxFuture, Caller};
use fuyu_system_capture::screen::{Display, Rect as Area};
use gpui::AnyWindowHandle;

use super::*;
use crate::offer::fake::lock;

const A: &str = if cfg!(windows) { r"\\.\DISPLAY1" } else { "1" };
const B: &str = EXTERNAL;
const C: &str = if cfg!(windows) { r"\\.\DISPLAY34" } else { "34" };
const MAIN: Area = Area::new(0, 0, 1440, 900);
const OLD: Area = Area::new(1440, 0, 1680, 1050);
const MOVED: Area = Area::new(-1680, -50, 1680, 1050);
const ABOVE: Area = Area::new(0, -1050, 1680, 1050);
const RIGHT: &str = "bar#right";
const LEFT: &str = "bar#left";

fn layout(b: Option<Area>, c: Option<Area>) -> Displays {
    let mut list = vec![Display::new(A.into(), MAIN, MAIN, 1.0, true)];
    if let Some(area) = b {
        list.push(Display::new(B.into(), area, area, 1.5, false));
    }
    if let Some(area) = c {
        list.push(Display::new(C.into(), area, area, 1.0, false));
    }
    Displays::new(list)
}

type Captured = (Displays, oneshot::Sender<()>);

#[derive(Default)]
struct Screens {
    now: Mutex<Vec<Display>>,
    next: Mutex<VecDeque<oneshot::Sender<Captured>>>,
}

impl Screen for Screens {
    fn displays(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Displays, Failure>> {
        let all = Displays::new(lock(&self.now).clone());
        let held = lock(&self.next).pop_front();
        Box::pin(async move {
            if let Some(held) = held {
                let (release, resume) = oneshot::channel();
                held.send((all.clone(), release)).unwrap();
                resume.await.unwrap();
            }
            Ok(all)
        })
    }
}

impl Screens {
    fn hold(&self) -> oneshot::Receiver<Captured> {
        let (hold, captured) = oneshot::channel();
        lock(&self.next).push_back(hold);
        captured
    }
}

fn selection(host: &Inside) -> (Option<String>, Option<Rect>) {
    let watch = host.edge.as_ref().unwrap().watch.borrow();
    let current = watch.as_ref().unwrap().current.as_ref().unwrap();
    (current.display.clone(), current.area)
}

fn expect(host: &Inside, id: Option<&str>, area: Option<Area>) {
    assert_eq!(selection(host), (id.map(str::to_owned), area.map(rect)));
}

fn rect(r: Area) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}

fn listener(host: &Inside) -> Weak<()> {
    let watch = host.edge.as_ref().unwrap().watch.borrow();
    let watch = watch.as_ref().unwrap();
    assert!(watch._screens.is_some() && watch._power.is_some());
    Rc::downgrade(&watch._live)
}

struct Pair {
    rig: Rig,
    screens: Arc<Screens>,
    changes: Out<Displays>,
    wake: Out<()>,
    source: oneshot::Sender<()>,
    left: Rc<Inside>,
    right: Rc<Inside>,
    windows: [AnyWindowHandle; 2],
    listeners: [Weak<()>; 2],
}

impl Pair {
    fn new(cx: &mut TestAppContext, node: bool) -> Self {
        let screens = Arc::new(Screens::default());
        *lock(&screens.now) = layout(Some(OLD), None).displays;
        let mut rig = Rig::with_screen(cx, screens.clone(), node);
        rig.set("shared", A);
        rig.set("own", B);
        let left = rig.open(cx, "left");
        let right = rig.open(cx, "right");
        let ((changes, source), wake) = rig.runtime.block_on(async {
            timeout(Duration::from_secs(5), async {
                (rig.subscriptions.recv().await.unwrap(), rig.wakes.recv().await.unwrap())
            }).await.unwrap()
        });
        let windows = [left.window.get().unwrap(), right.window.get().unwrap()];
        let listeners = [listener(&left), listener(&right)];
        assert!(!listeners[0].ptr_eq(&listeners[1]));
        let opened = rig.heard.take();
        for id in [LEFT, RIGHT] {
            assert!(opened.iter().any(|event| event["id"] == id && event["visible"] == true));
        }
        cx.update(|cx| {
            left.changed(Rect::new(2, 818, 1436, 80), false, cx);
            right.changed(Rect::new(1443, 879, 1116, 112), false, cx);
        });
        let pair = Self { rig, screens, changes, wake, source, left, right, windows, listeners };
        pair.notices(&[&pair.left, &pair.right]);
        pair.position(Some(B), Some(OLD));
        pair
    }

    fn position(&self, id: Option<&str>, area: Option<Area>) {
        expect(&self.left, Some(A), Some(MAIN));
        expect(&self.right, id, area);
        for (i, host) in [&self.left, &self.right].into_iter().enumerate() {
            assert_eq!(host.info.borrow().bounds.height, [80, 112][i]);
            assert_eq!(host.window.get(), (!host.hidden.get()).then_some(self.windows[i]));
            assert!(host.bridge().is_some() && !host.info.borrow().closed);
            assert_eq!(host.info.borrow().visible, !host.hidden.get());
            assert!(listener(host).ptr_eq(&self.listeners[i]));
        }
        assert!(!self.source.is_canceled());
        assert!(self.rig.subscriptions.is_empty() && self.rig.wakes.is_empty());
    }

    fn notices(&self, hosts: &[&Inside]) {
        let actual: Vec<WindowInfo> = self.rig.heard.take().into_iter()
            .map(|v| serde_json::from_value(v).unwrap()).collect();
        let expected: Vec<_> = hosts.iter().map(|host| host.info.borrow().clone()).collect();
        assert_eq!(actual, expected);
    }

    fn projected_region(&self, host: &Inside, expected: &str) -> (EdgeRegion, Rect) {
        let requested = selection(host).1;
        let screens = lock(&self.screens.now);
        let screen = screens.iter().find(|screen| {
            requested.map_or(screen.primary, |area| rect(screen.bounds) == area)
        }).unwrap();
        assert_eq!(screen.id, expected);
        let bar = EdgeBar { side: Edge::Bottom, thickness: host.info.borrow().bounds.height, length: None };
        let region = EdgeRegion::new(bar, rect(screen.bounds), rect(screen.work_area), screen.scale.into()).unwrap();
        (region, logical(region.frame, screen.scale))
    }

    fn publish(&self, all: Displays) {
        lock(&self.screens.now).clone_from(&all.displays);
        self.changes.send(&all).unwrap();
    }

    fn change(&self, cx: &mut TestAppContext, all: Displays) {
        self.publish(all);
        cx.run_until_parked();
    }

    fn hold(&self, cx: &mut TestAppContext, change: UpdateWindow, all: Displays) -> (oneshot::Sender<()>, Reply) {
        let captured = self.screens.hold();
        let mut reply = self.rig.queue(cx, change, false);
        let (snapshot, release) = wait(cx, captured);
        assert_eq!(snapshot, all);
        assert!(reply.try_recv().unwrap().is_none());
        (release, reply)
    }

    fn hold_wake(&self, cx: &mut TestAppContext, all: Displays) -> [oneshot::Sender<()>; 2] {
        let reads = [self.screens.hold(), self.screens.hold()];
        self.wake.send(&()).unwrap();
        reads.map(|read| {
            let (snapshot, release) = wait(cx, read);
            assert_eq!(snapshot, all);
            release
        })
    }
}

fn late_refresh(cx: &mut TestAppContext, node: bool, edit: UpdateWindow) {
    let pair = Pair::new(cx, node);
    let (release, mut reply) = pair.hold(cx, edit.clone(), layout(Some(OLD), None));
    let before = pair.right.info.borrow().clone();
    pair.change(cx, layout(Some(MOVED), Some(OLD)));
    pair.position(Some(B), Some(MOVED));
    assert!(reply.try_recv().unwrap().is_none());
    assert_eq!(*pair.right.info.borrow(), before);
    pair.notices(&[]);
    let (region, frame) = pair.projected_region(&pair.right, B);
    assert_eq!(frame, Rect::new(-1677, 829, 1116, 112));
    assert!(region.wants_change(true, Some((-500, 995))));
    assert!(!region.wants_change(true, Some((1500, 1040))));
    cx.update(|cx| pair.right.changed(frame, false, cx));
    pair.notices(&[&pair.right]);
    let moved = pair.right.info.borrow().clone();
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(B), Some(MOVED));
    assert_eq!(pair.projected_region(&pair.right, B), (region, frame));
    if edit.title.is_some() {
        assert_eq!(*pair.right.info.borrow(), WindowInfo { title: "Dock B".into(), topmost: false, ..moved });
        pair.notices(&[&pair.right]);
    } else {
        assert_eq!(*pair.right.info.borrow(), moved);
        pair.notices(&[]);
    }
    pair.rig.finish(cx);
}

#[gpui::test]
fn refreshing_only_the_right_id_cannot_move_it_to_c(cx: &mut TestAppContext) {
    late_refresh(cx, false, refresh(RIGHT));
}

#[gpui::test]
fn a_node_refresh_keeps_the_new_position_and_applies_both_edits(cx: &mut TestAppContext) {
    let edit = UpdateWindow { title: Some("Dock B".into()), topmost: Some(false), ..refresh(RIGHT) };
    late_refresh(cx, true, edit);
}

#[gpui::test]
fn a_completed_refresh_still_follows_moves_unplug_and_reconnect(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, false);
    let (release, reply) = pair.hold(cx, refresh(RIGHT), layout(Some(OLD), None));
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(B), Some(OLD));
    pair.notices(&[]);
    pair.change(cx, layout(Some(MOVED), Some(OLD)));
    pair.position(Some(B), Some(MOVED));
    let (release, reply) = pair.hold(cx, refresh(RIGHT), layout(Some(MOVED), Some(OLD)));
    pair.change(cx, layout(None, Some(MOVED)));
    pair.position(Some(B), None);
    assert_eq!(pair.projected_region(&pair.right, A).1, Rect::new(2, 786, 1436, 112));
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(B), None);
    let (release, reply) = pair.hold(cx, refresh(RIGHT), layout(None, Some(MOVED)));
    pair.publish(layout(Some(OLD), Some(MOVED)));
    pair.change(cx, layout(Some(ABOVE), Some(OLD)));
    pair.position(Some(B), Some(ABOVE));
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(B), Some(ABOVE));
    pair.notices(&[]);
    pair.rig.finish(cx);
}

#[gpui::test]
fn a_slow_wake_does_not_block_changes_or_overwrite_a_later_read(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, false);
    let old = layout(Some(OLD), None);
    let moved = layout(Some(MOVED), Some(OLD));
    let above = layout(Some(ABOVE), Some(MOVED));
    let waking = pair.hold_wake(cx, old);
    pair.change(cx, moved.clone());
    pair.position(Some(B), Some(MOVED));
    for release in waking {
        release.send(()).unwrap();
    }
    cx.run_until_parked();
    pair.position(Some(B), Some(MOVED));
    let waking = pair.hold_wake(cx, moved.clone());
    *lock(&pair.screens.now) = above.displays.clone();
    pair.rig.update(cx, refresh(RIGHT), false).unwrap();
    pair.position(Some(B), Some(ABOVE));
    for release in waking {
        release.send(()).unwrap();
    }
    cx.run_until_parked();
    pair.position(Some(B), Some(ABOVE));
    let (release, reply) = pair.hold(cx, refresh(RIGHT), above);
    *lock(&pair.screens.now) = moved.displays;
    pair.wake.send(&()).unwrap();
    cx.run_until_parked();
    pair.position(Some(B), Some(MOVED));
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(B), Some(MOVED));
    pair.notices(&[]);
    pair.rig.finish(cx);
}

#[gpui::test]
fn new_preferences_use_the_latest_list_and_primary_forgets_the_old_device(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, true);
    let old = layout(Some(OLD), None);
    let moved = layout(Some(MOVED), Some(OLD));
    pair.rig.set("own", C);
    let (release, reply) = pair.hold(cx, refresh(RIGHT), old);
    pair.change(cx, moved.clone());
    pair.position(Some(B), Some(MOVED));
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(C), Some(OLD));
    let waking = pair.hold_wake(cx, moved);
    pair.rig.set("own", "primary");
    pair.rig.update(cx, refresh(RIGHT), false).unwrap();
    pair.position(None, None);
    for release in waking {
        release.send(()).unwrap();
    }
    pair.change(cx, layout(Some(OLD), Some(MOVED)));
    pair.position(None, None);
    pair.rig.set("own", B);
    let (release, reply) = pair.hold(cx, refresh(RIGHT), layout(Some(OLD), Some(MOVED)));
    *lock(&pair.screens.now) = layout(Some(ABOVE), Some(OLD)).displays;
    pair.wake.send(&()).unwrap();
    cx.run_until_parked();
    pair.position(None, None);
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(B), Some(ABOVE));
    pair.notices(&[]);
    pair.rig.finish(cx);
}

#[gpui::test]
fn cancelling_the_right_order_does_not_cancel_the_left_one(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, false);
    let old = layout(Some(OLD), None);
    let left = UpdateWindow { title: Some("Dock A".into()), ..refresh(LEFT) };
    let right = UpdateWindow { title: Some("Stale".into()), ..refresh(RIGHT) };
    let (left_done, left_reply) = pair.hold(cx, left, old.clone());
    let (right_done, right_reply) = pair.hold(cx, right.clone(), old.clone());
    pair.rig.set("own", "primary");
    pair.rig.update(cx, refresh(RIGHT), false).unwrap();
    right_done.send(()).unwrap();
    assert!(wait(cx, right_reply).unwrap_err().is(Failure::CANCELLED));
    pair.position(None, None);
    pair.notices(&[]);
    pair.rig.set("own", B);
    let (discard, cancelled) = pair.hold(cx, right, old);
    drop(cancelled);
    discard.send(()).unwrap();
    cx.run_until_parked();
    pair.position(None, None);
    assert_ne!(pair.right.info.borrow().title, "Stale");
    pair.notices(&[]);
    left_done.send(()).unwrap();
    wait(cx, left_reply).unwrap();
    pair.position(None, None);
    assert_eq!(pair.left.info.borrow().title, "Dock A");
    pair.notices(&[&pair.left]);
    pair.rig.finish(cx);
}

#[gpui::test]
fn hidden_windows_keep_the_new_area_and_reject_invalid_preferences_atomically(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, false);
    pair.rig.update(cx, UpdateWindow { visible: Some(false), ..refresh(RIGHT) }, false).unwrap();
    assert!(pair.right.hidden.get());
    pair.position(Some(B), Some(OLD));
    pair.notices(&[&pair.right]);
    let edit = UpdateWindow { title: Some("Hidden B".into()), ..refresh(RIGHT) };
    let (release, reply) = pair.hold(cx, edit, layout(Some(OLD), None));
    pair.change(cx, layout(Some(MOVED), Some(OLD)));
    pair.position(Some(B), Some(MOVED));
    pair.notices(&[]);
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    pair.position(Some(B), Some(MOVED));
    assert_eq!(pair.right.info.borrow().title, "Hidden B");
    pair.notices(&[&pair.right]);
    pair.rig.set("own", "invalid");
    let bad = UpdateWindow { visible: Some(true), title: Some("Bad".into()), ..refresh(RIGHT) };
    assert!(pair.rig.update(cx, bad, true).unwrap_err().is(Failure::BAD_PARAMS));
    assert!(pair.right.hidden.get());
    assert_eq!(pair.right.info.borrow().title, "Hidden B");
    pair.position(Some(B), Some(MOVED));
    pair.notices(&[]);
    pair.rig.finish(cx);
}

#[gpui::test]
fn captured_results_belong_to_one_window_and_one_installation(cx: &mut TestAppContext) {
    let pair = Pair::new(cx, false);
    let rig = &pair.rig;
    let stale = || UpdateWindow { title: Some("Stale".into()), ..refresh(RIGHT) };
    let (release, reply) = pair.hold(cx, stale(), layout(Some(OLD), None));
    cx.update(|cx| rig.bridge.close_popup(PLUGIN, RIGHT, cx));
    assert!(pair.listeners[1].upgrade().is_none());
    pair.change(cx, layout(Some(MOVED), Some(OLD)));
    let reopened = rig.open(cx, "right");
    assert!(pair.right.info.borrow().closed && !reopened.info.borrow().closed);
    assert_ne!(reopened.window.get(), Some(pair.windows[1]));
    expect(&reopened, Some(B), Some(MOVED));
    pair.notices(&[&pair.right, &reopened]);
    release.send(()).unwrap();
    assert!(wait(cx, reply).unwrap_err().is(Failure::CANCELLED));
    expect(&reopened, Some(B), Some(MOVED));
    assert_ne!(reopened.info.borrow().title, "Stale");
    pair.notices(&[]);

    let former = listener(&reopened);
    let (release, reply) = pair.hold(cx, stale(), layout(Some(MOVED), Some(OLD)));
    rig.world.fakes.script("again", quiet);
    rig.runtime.block_on(rig.world.install(PLUGIN, "again", PACKAGE));
    rig.runtime.block_on(rig.world.up(PLUGIN));
    rig.set("own", B);
    *lock(&pair.screens.now) = layout(Some(ABOVE), Some(MOVED)).displays;
    let replacement = rig.open(cx, "right");
    assert!(former.upgrade().is_none() && reopened.info.borrow().closed);
    expect(&replacement, Some(B), Some(ABOVE));
    pair.notices(&[&reopened, &replacement]);
    release.send(()).unwrap();
    assert!(wait(cx, reply).unwrap_err().is(Failure::CANCELLED));
    expect(&replacement, Some(B), Some(ABOVE));
    assert_ne!(replacement.info.borrow().title, "Stale");
    pair.notices(&[]);
    pair.rig.finish(cx);
}

#[gpui::test]
fn waking_during_the_first_read_never_presents_an_unvalidated_window(cx: &mut TestAppContext) {
    let screens = Arc::new(Screens::default());
    *lock(&screens.now) = layout(Some(OLD), None).displays;
    let mut rig = Rig::with_screen(cx, screens.clone(), false);
    rig.set("own", B);
    let opening = screens.hold();
    let request = OpenInstance { window: "bar".into(), instance: Some("right".into()), at: None };
    let host = cx.update(|cx| rig.bridge.show_window(PLUGIN, request, false, cx)).unwrap();
    let (send, mut reply) = oneshot::channel();
    host.answer_when_shown(send);
    let (initial, release) = wait(cx, opening);
    assert_eq!(initial, layout(Some(OLD), None));
    let wake = rig.runtime.block_on(async {
        timeout(Duration::from_secs(5), rig.wakes.recv()).await.unwrap().unwrap()
    });
    let resumed = screens.hold();
    *lock(&screens.now) = layout(Some(MOVED), Some(OLD)).displays;
    wake.send(&()).unwrap();
    let (recent, finish) = wait(cx, resumed);
    assert_eq!(recent, layout(Some(MOVED), Some(OLD)));
    finish.send(()).unwrap();
    cx.run_until_parked();
    assert!(host.window.get().is_none() && reply.try_recv().unwrap().is_none());
    assert!(rig.heard.take().is_empty());
    release.send(()).unwrap();
    wait(cx, reply).unwrap();
    expect(&host, Some(B), Some(MOVED));
    assert!(host.info.borrow().visible && host.window.get().is_some());
    let events = rig.heard.take();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0], json!(*host.info.borrow()));
    rig.finish(cx);
}
