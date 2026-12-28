use app_kernel::{Limits, Status};
use fuyu_api::PluginRuntime::{Node, Rust};

use super::*;

fn main_page(bridge: &Bridge) -> At {
    let at = At::new(ONE, Point::IslandPage, "main");
    bridge.shown.borrow_mut().insert(at.clone());
    at
}

#[gpui::test]
fn a_waiting_window_and_card_cannot_wake_a_same_version_replacement(cx: &mut TestAppContext) {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let rig = Rig::with(cx, from);
        let bridge = &rig.bridge;
        let package = rig.world.kernel.receiver_packages().next().unwrap();
        let old = Arc::downgrade(&package);
        let manifest = Arc::downgrade(&package.manifest);
        drop(package);
        let at = At::new(ONE, Point::Window, "bar#a");
        let piece = Piece {
            id: "desktop/1".into(), plugin: ONE.into(), widget: "clock".into(),
            widget_size: WidgetSize::S, room: size(145.0, 98.0), scale: 1.0,
        };
        cx.update(|cx| {
            bridge.request(at.clone(), request(311), cx);
            bridge.showing(Place::Desktop, vec![piece], cx);
        });
        assert_eq!(bridge.refresh.borrow().flights.len(), 2);
        assert!(rig.calls(ONE).is_empty());
        rig.replace(to);
        rig.runtime.block_on(rig.world.until(|_| old.upgrade().is_none() && manifest.upgrade().is_none()));
        let launches = rig.world.fakes.launches.load(Ordering::SeqCst);
        rig.feed(cx);
        cx.run_until_parked();
        assert!(bridge.refresh.borrow().flights.is_empty());
        assert_eq!(rig.world.fakes.launches.load(Ordering::SeqCst), launches);
        assert!(rig.calls(ONE).is_empty() && bridge.failed.borrow().is_empty());
        cx.update(|cx| bridge.request(at.clone(), request(633), cx));
        assert_eq!(rig.widths(cx), [633]);
        assert!(!bridge.refresh.borrow().loading(&at));
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_buffered_success_and_failure_cannot_change_the_new_views(cx: &mut TestAppContext) {
    for (from, to) in [(Rust, Node), (Node, Rust)] {
        let rig = Rig::with(cx, from);
        let bridge = &rig.bridge;
        let page = main_page(bridge);
        let popup = At::new(ONE, Point::Window, "bar");
        cx.update(|cx| {
            bridge.open_popup(ONE, "bar", None, cx);
            bridge.request(page.clone(), request(INVALID), cx);
        });
        cx.run_until_parked();
        let room = bridge.popup_room(&popup).unwrap();
        let mut widths = rig.widths(cx);
        widths.sort();
        let mut expected = [room.0, INVALID];
        expected.sort();
        assert_eq!(widths, expected);
        assert!(bridge.element(&popup).is_none());
        rig.replace(to);
        bridge.failed.borrow_mut().insert(popup.clone());
        rig.feed(cx);
        assert!(rig.widths(cx).is_empty());
        assert!(bridge.refresh.borrow().flights.is_empty());
        assert!(bridge.element(&popup).is_none() && bridge.element(&page).is_none());
        assert!(bridge.failed.borrow().contains(&popup) && !bridge.failed.borrow().contains(&page));
        cx.update(|cx| bridge.render(popup.clone(), cx));
        assert_eq!(rig.widths(cx), [room.0]);
        assert!(bridge.element(&popup).is_some() && bridge.failed.borrow().is_empty());
        cx.update(|cx| bridge.close_popup(ONE, "bar", cx));
        rig.finish(cx);
    }
}

#[gpui::test]
fn only_a_pending_request_from_the_replacement_can_follow_an_old_reply(cx: &mut TestAppContext) {
    for (from, to, queue_new) in [(Rust, Rust, false), (Node, Node, true), (Rust, Node, true), (Node, Rust, false)] {
        let rig = Rig::with(cx, from);
        let bridge = &rig.bridge;
        let at = main_page(bridge);
        cx.update(|cx| bridge.request_from(at.clone(), request(311), true, cx));
        cx.run_until_parked();
        assert!(matches!(&rig.calls(ONE)[..], [Inbound::Render { frame, .. }] if frame.width == 311));
        cx.update(|cx| bridge.request(at.clone(), request(355), cx));
        rig.replace(to);
        if queue_new {
            cx.update(|cx| {
                bridge.request_from(at.clone(), request(620), true, cx);
                bridge.request_from(at.clone(), request(630), true, cx);
            });
        }
        rig.feed(cx);
        cx.run_until_parked();
        assert!(bridge.element(&at).is_none() && bridge.failed.borrow().is_empty());
        assert_eq!(bridge.refresh.borrow().loading(&at), queue_new);
        if !queue_new {
            assert!(rig.calls(ONE).is_empty());
            cx.update(|cx| bridge.request(at.clone(), request(620), cx));
        }
        assert_eq!(rig.widths(cx), [620]);
        assert!(bridge.element(&at).is_some() && !bridge.refresh.borrow().loading(&at));
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_retry_scheduled_for_the_old_package_cannot_draw_after_reinstall(cx: &mut TestAppContext) {
    let rig = Rig::with(cx, Node);
    let bridge = &rig.bridge;
    let at = main_page(bridge);
    let kernel = &rig.world.kernel;
    let job = Queued::capture(kernel, &at, request(INVALID), false).unwrap();
    let (serial, job, stopped) = bridge.refresh.borrow_mut().schedule(&at, job).unwrap();
    {
        let mut draw = pin!(job.draw(&at, kernel, None, stopped));
        assert!(draw.as_mut().now_or_never().is_none());
        assert!(matches!(&rig.calls(ONE)[..], [Inbound::Render { frame, .. }] if frame.width == INVALID));
        assert!(matches!(draw.now_or_never(), Some(Some(Err(Issue::Invalid)))));
    }
    cx.update(|cx| assert!(bridge.completed(&at, serial, job.request, true, cx).is_none()));
    assert!(bridge.refresh.borrow().loading(&at));
    rig.runtime.block_on(kernel.uninstall(ONE, false)).unwrap();
    assert!(Queued::capture(kernel, &at, request(500), false).is_none());
    rig.replace(Node);
    rig.feed(cx);
    assert!(rig.widths(cx).is_empty());
    assert!(bridge.element(&at).is_none() && bridge.failed.borrow().is_empty());
    assert!(!bridge.refresh.borrow().loading(&at));
    cx.update(|cx| bridge.request(at.clone(), request(640), cx));
    assert_eq!(rig.widths(cx), [640]);
    assert!(bridge.element(&at).is_some());
    rig.finish(cx);
}

#[gpui::test]
fn a_failed_trial_restores_the_original_owner_and_its_pending_size(cx: &mut TestAppContext) {
    for (from, to) in [(Rust, Node), (Node, Rust)] {
        let rig = Rig::with(cx, from);
        let world = &rig.world;
        let at = main_page(&rig.bridge);
        let owner = installed(&world.kernel, &at).unwrap();
        cx.update(|cx| {
            rig.bridge.request(at.clone(), request(313), cx);
            rig.bridge.request(at.clone(), request(515), cx);
        });
        world.fakes.script("bad", || fake::plain(&[], |msg, out| {
            if let Inbound::Render { id, .. } = msg {
                out.said.pop();
                out.done(*id, Value::Null);
            }
            Ok(())
        }));
        let trial = package(world, "bad", to);
        let result = rig.runtime.block_on(world.kernel.install(trial, false, Patience::User));
        assert!(result.unwrap_err().contains("old one is back"));
        rig.runtime.block_on(world.up(ONE));
        assert_eq!(owner.same_package(&installed(&world.kernel, &at).unwrap()), Some(true));
        fake::lock(&world.fakes.heard).clear();
        rig.feed(cx);
        assert_eq!(rig.widths(cx), [313]);
        assert!(rig.bridge.element(&at).is_none());
        assert_eq!(rig.widths(cx), [313, 515]);
        assert!(rig.bridge.element(&at).is_some() && rig.bridge.failed.borrow().is_empty());
        rig.finish(cx);
    }
}

#[tokio::test]
async fn the_same_install_can_wake_from_idle_to_draw() {
    for kind in [Rust, Node] {
        let world = fake::World::with(Limits { unopened: std::time::Duration::ZERO, ..fake::quick() });
        world.fakes.script("views", script);
        let kernel = &world.kernel;
        kernel.install(package(&world, "views", kind), false, Patience::User).await.unwrap();
        world.until(|w| w.kernel.status(ONE) == Some(Status::Idle)).await;
        let launches = world.fakes.launches.load(Ordering::SeqCst);
        let at = At::new(ONE, Point::Window, "bar");
        let job = Queued::capture(kernel, &at, request(450), false).unwrap();
        let (_stop, stopped) = oneshot::channel();
        assert!(matches!(job.draw(&at, kernel, None, stopped).await, Some(Ok(_))));
        assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches + 1);
        assert!(matching_install(kernel, &at, &job.owner).is_some());
        kernel.close().await;
    }
}
