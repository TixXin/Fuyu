use std::time::Duration;

use app_kit::{icon::IconSource, list::ListEvent};
use app_shell_core::{
    board::size::WidgetSize,
    desktop::{frame::Frame as CardFrame, settings::Saved},
};
use app_shell_native::{Desk, Pixels, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::Eyes};
use fuyu_api::Caller;
use fuyu_contracts_island::OpenInstance;
use gpui::size;

use super::*;
use crate::plugins::{faces::Place, recovery::{Problem, Recorder}};

fn open(rig: &Rig, name: &str, cx: &mut TestAppContext) -> At {
    let host = cx.update(|cx| rig.bridge.window_host(cx));
    rig.bridge.places.connected.set(false);
    let request = OpenInstance { window: "doc".into(), instance: Some(name.into()), at: None };
    let at = At::new(ID, Point::Window, &request.id());
    let mut opened = host.open_window(Caller::of(&at.plugin).with_by_user(true), request);
    assert!(opened.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    opened.now_or_never().unwrap().unwrap();
    rig.flush(cx);
    rig.page(&at);
    at
}

#[gpui::test]
fn the_first_batch_is_automatic_and_an_unpainted_window_cannot_claim_the_old_list(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let at = open(&rig, "empty", cx);
        rig.flush(cx);
        let page = rig.page(&at);
        hits(&page, &[1], &[], cx);
        rig.install("b", kind);
        let pending = rig.paint(&at, Ok(fuyu_view::text("下一页").into()));
        rig.emit(&at, 40, 80, cx);
        rig.flush(cx);
        rig.bridge.shown.borrow_mut().remove(&at);
        rig.send(pending, cx);
        rig.bridge.shown.borrow_mut().insert(at.clone());
        rig.emit(&at, 40, 80, cx);
        rig.flush(cx);
        hits(&page, &[1], &[2], cx);
        rig.expect(&[("a", &at, ITEMS, 0, 40)]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn two_windows_with_the_same_list_do_not_exchange_rows_on_reopen(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let one = open(&rig, "one", cx);
        let two = open(&rig, "two", cx);
        let old = rig.page(&one);
        let queued = rig.event(&one, ITEMS, 80, 120);
        let first = rig.reply(&one, ITEMS, 40, 80, cx);
        let second = rig.reply(&two, ITEMS, 40, 80, cx);
        assert!(rig.bridge.refresh.borrow().shown.contains_key(&one));
        cx.update(|cx| rig.bridge.close_popup(ID, &one.surface.id, cx));
        assert!(rig.bridge.face(&one).is_none());
        assert!(!rig.bridge.refresh.borrow().shown.contains_key(&one));
        assert!(rig.bridge.refresh.borrow().shown.contains_key(&two));
        assert_eq!(open(&rig, "one", cx), one);
        let new = rig.page(&one);
        assert_ne!(old.entity_id(), new.entity_id());
        rig.send(queued, cx);
        rig.send(first, cx);
        rig.send(second, cx);
        rig.emit(&one, 40, 80, cx);
        rig.flush(cx);
        let ask = ("a", &one, ITEMS, 40, 80);
        rig.expect(&[ask, ("a", &two, ITEMS, 40, 80), ask]);
        hits(&old, &[], &[1, 2, 3], cx);
        hits(&new, &[3], &[1, 2], cx);
        hits(&rig.page(&two), &[2], &[1, 3], cx);
        rig.finish(cx);
    }
}

fn needs(rig: &Rig, at: &At, cx: &mut TestAppContext) -> Rc<Cell<usize>> {
    let total = Rc::new(Cell::new(0));
    let count = total.clone();
    cx.update(|cx| {
        let list = rig.page(at).read(cx).list(ITEMS).unwrap();
        cx.subscribe(&list, move |_, event: &ListEvent, _| {
            if matches!(event, ListEvent::Need(_)) { count.set(count.get() + 1); }
        }).detach();
    });
    total
}

#[gpui::test]
fn only_the_current_window_failure_is_retried_and_scrolling_an_old_tree_is_silent(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let at = open(&rig, "one", cx);
        let page = rig.page(&at);
        let requests = needs(&rig, &at, cx);
        rig.fail();
        rig.change(&at, cx);
        rig.flush(cx);
        rig.flush(cx);
        let head = ("a", &at, ITEMS, 0, 40);
        rig.expect(&[head, head]);
        assert_eq!(requests.get(), 2);
        hits(&page, &[2], &[1], cx);

        rig.fail();
        rig.change(&at, cx);
        cx.run_until_parked();
        rig.runtime.block_on(rig.world.kernel.command(ID, "sync", None)).unwrap();
        rig.expect(&[head, head, head]);
        assert_eq!(requests.get(), 3);
        rig.install("b", kind);
        rig.flush(cx);
        assert_eq!(requests.get(), 3);
        cx.update(|cx| page.read(cx).list(ITEMS).unwrap().update(cx, |list, cx| list.show(52, cx)));
        rig.flush(cx);
        assert!(requests.get() > 3);
        rig.expect(&[head, head, head]);
        hits(&page, &[], &[3, 4], cx);
        rig.finish(cx);
    }
}

fn desktop(rig: &Rig, cx: &mut TestAppContext) {
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
    };
    let kind = WidgetKind {
        plugin: ID.into(), widget: "card".into(), title: "Card".into(), maker: Default::default(),
        icon: IconSource::Name("clock".into()), sizes: Vec::new(), standing: Standing::Ready, settings: false,
    };
    let mut saved = Saved::default();
    saved.settings.on = true;
    for top in [16.0, 400.0] {
        saved.cards.add(ID, "card", Default::default(), CardFrame::new(16.0, top, 320.0, 176.0)).unwrap();
    }
    cx.update(|cx| {
        rig.bridge.keeps_desktop(eyes, |_| {}, cx);
        rig.bridge.set_desktop(saved, cx);
        rig.bridge.furnish_desktop(&[kind], cx);
    });
    rig.flush(cx);
}

#[gpui::test]
fn desktop_and_home_cards_share_a_definition_but_never_a_request(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        desktop(&rig, cx);
        let piece = Piece {
            id: "1".into(), plugin: ID.into(), widget: "card".into(),
            widget_size: WidgetSize::S, room: size(145.0, 98.0), scale: 1.0,
        };
        cx.update(|cx| rig.bridge.showing(Place::Home, vec![piece], cx));
        rig.flush(cx);
        let [one, two, home] = ["desktop/1", "desktop/2", "1"].map(|instance| {
            let mut at = At::new(ID, Point::Widget, "card");
            at.surface.instance = Some(instance.into());
            at
        });
        let first = rig.reply(&one, ITEMS, 40, 80, cx);
        let other = rig.reply(&two, ITEMS, 40, 80, cx);
        rig.send(other, cx);
        rig.send(first, cx);
        rig.emit(&home, 40, 80, cx);
        rig.flush(cx);
        hits(&rig.page(&one), &[1], &[2, 3], cx);
        hits(&rig.page(&two), &[2], &[1, 3], cx);
        hits(&rig.page(&home), &[3], &[1, 2], cx);
        let late = rig.reply(&one, ITEMS, 80, 120, cx);
        rig.fail();
        let failure = rig.reply(&two, ITEMS, 80, 120, cx);
        rig.install("b", kind);
        let seen = notices(&rig.page(&two), cx);
        rig.send(failure, cx);
        rig.send(late, cx);
        assert_eq!(seen.get(), 0);
        for at in [&one, &two, &home] { rig.emit(at, 120, 160, cx); }
        rig.flush(cx);
        hits(&rig.page(&one), &[1], &[4], cx);
        rig.expect(&[
            ("a", &one, ITEMS, 40, 80), ("a", &two, ITEMS, 40, 80), ("a", &home, ITEMS, 40, 80),
            ("a", &one, ITEMS, 80, 120), ("a", &two, ITEMS, 80, 120),
        ]);
        cx.update(|cx| {
            rig.bridge.showing(Place::Home, Vec::new(), cx);
            rig.bridge.set_desktop(Saved::default(), cx);
        });
        rig.finish(cx);
    }
}

struct Record;

impl Recorder for Record {
    fn check(&mut self, _: &str, _: &Surface, _: bool) -> Result<(), Problem> { Ok(()) }
    fn begin(&mut self, _: &str, _: &Surface, _: bool) -> Result<(), Problem> { Ok(()) }
    fn end(&mut self, _: &str, _: &Surface, installed: bool) -> Result<(), Problem> {
        assert!(installed);
        Ok(())
    }
    fn clean(&mut self) {}
}

#[gpui::test]
async fn the_first_recovered_tree_owns_its_first_request(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let (recording, drained) = cx.update(|cx| Recording::start(|| Record, cx));
        rig.bridge.protect(recording).await;
        let at = rig.draw(cx);
        assert!(rig.bridge.first_install(&at).is_none());
        rig.emit(&at, 40, 80, cx);
        rig.flush(cx);
        hits(&rig.page(&at), &[1], &[], cx);
        rig.install("b", kind);
        rig.emit(&at, 80, 120, cx);
        rig.flush(cx);
        rig.expect(&[("a", &at, ITEMS, 40, 80)]);
        rig.bridge.stop_recording();
        drained.await;
        rig.finish(cx);
    }
}

#[gpui::test]
fn the_original_install_can_wake_for_another_segment(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let limits = app_kernel::Limits { unopened: Duration::ZERO, idle: Duration::ZERO, ..fake::quick() };
        let rig = Rig::with(cx, kind, limits);
        let at = rig.draw(cx);
        rig.runtime.block_on(rig.world.until(|world| world.kernel.status(ID) == Some(Status::Idle)));
        let before = rig.world.fakes.launches.load(SeqCst);
        let reply = rig.reply(&at, ITEMS, 40, 80, cx);
        assert_eq!(rig.world.fakes.launches.load(SeqCst), before + 1);
        rig.send(reply, cx);
        rig.expect(&[("a", &at, ITEMS, 40, 80)]);
        hits(&rig.page(&at), &[1], &[], cx);
        rig.finish(cx);
    }
}
