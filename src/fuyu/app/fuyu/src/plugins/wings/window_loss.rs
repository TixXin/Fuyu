use std::sync::mpsc;

use app_render::Page;
use app_shell_core::place::Rect;
use app_shell_ui::wing::{Ground, Seen, room};
use fuyu_api::Inbound;
use gpui::{TestAppContext, px, size};

use super::{tests::page, *};
use crate::offer::fake;

const KEY: &str = "@a/one#main";

#[gpui::test]
fn removing_the_drawer_releases_the_page_and_a_retry_measures_the_new_drawer(cx: &mut TestAppContext) {
    let (bridge, _) = Bridge::new(false);
    let host = Rc::new(Beside(Rc::downgrade(&bridge)));
    let at = At::of(Point::IslandPage, KEY).unwrap();
    let mut settings = WingSettings::default();
    settings.right.on = true;
    let wing = cx.update(|cx| {
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        let frame = Rect::new(0, 0, 1440, 900);
        let screen = Ground { frame, work: frame, scale: 1.0 };
        let eyes = Rc::new(move || Seen { screens: vec![screen], ..Seen::default() });
        cx.new(|cx| {
            let mut wing = SideWing::seeing(eyes, WingEdge::Right, host.clone(), cx);
            wing.set_pages(vec![page(KEY)], Vec::new(), cx);
            wing.set_settings(settings.clone(), true, cx);
            wing
        })
    });
    cx.run_until_parked();
    cx.update(|cx| wing.update(cx, |wing, cx| wing.open_page(&KEY.into(), true, cx)));
    cx.run_until_parked();
    let old = bridge.wings.window_of(&at).unwrap();
    let before = bridge.wings.room_of(&at).unwrap();
    old.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(bridge.wings.window_of(&at).is_none());
    assert!(bridge.wings.room_of(&at).is_none());
    assert!(!bridge.owners.borrow().contains_key(&at));
    assert_eq!(bridge.wings.settings.borrow().right.last_page.as_deref(), Some(KEY));

    settings.drawer_width = 480.0;
    settings.drawer_height = 620.0;
    let (width, height) = room(&settings);
    cx.update(|cx| wing.update(cx, |wing, cx| {
        wing.set_settings(settings, true, cx);
        wing.open_page(&KEY.into(), true, cx);
    }));
    cx.run_until_parked();
    let new = bridge.wings.window_of(&at).unwrap();
    assert_ne!(new, old);
    cx.update(|cx| host.window_lost(&KEY.into(), old, cx));
    assert_eq!(bridge.wings.window_of(&at), Some(new));
    assert_ne!(bridge.wings.room_of(&at), Some(before));
    assert_eq!(bridge.wings.room_of(&at), Some((width as u32, height as u32)));
}

#[gpui::test]
fn loss_stops_refresh_once_and_reopening_resumes_visibility(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (send, received) = mpsc::channel();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("watch", move || {
            let send = send.clone();
            fake::plain(&[], move |message, _| {
                if let Inbound::Visible { surface, visible } = message {
                    send.send((surface.clone(), *visible)).unwrap();
                }
                Ok(())
            })
        });
        let points = r#"points = [{ kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } }]"#;
        world.install("@a/one", "watch", points).await;
        world.up("@a/one").await;
        world
    });
    let (bridge, _) = Bridge::new(false);
    bridge.kernel.replace(Some(world.kernel.clone()));
    let host = Beside(Rc::downgrade(&bridge));
    let key = SharedString::from(KEY);
    let at = At::of(Point::IslandPage, &key).unwrap();
    let old = cx.add_window(|_, _| Page::new(|_| {}));
    let new = cx.add_window(|_, _| Page::new(|_| {}));
    cx.update(|cx| {
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        old.update(cx, |_, window, cx| host.seen(&key, Some(size(px(300.0), px(400.0))), window, cx)).unwrap();
        bridge.views.borrow_mut().insert(at.clone(), cx.new(|_| Page::new(|_| {})));
        host.window_lost(&"@a/two#main".into(), old.into(), cx);
        host.window_lost(&"@a/one#other".into(), old.into(), cx);
        assert!(bridge.active(&at));
        assert!(bridge.refresh.borrow().loading(&at));
        host.window_lost(&key, old.into(), cx);
        assert!(!bridge.active(&at));
        assert!(!bridge.refresh.borrow().loading(&at));
        assert!(bridge.element(&at).is_none());
        host.window_lost(&key, old.into(), cx);
        new.update(cx, |_, window, cx| {
            host.seen(&key, Some(size(px(420.0), px(510.0))), window, cx);
            host.window_lost(&key, old.into(), cx);
            assert!(bridge.active(&at));
            assert!(bridge.refresh.borrow().loading(&at));
            host.seen(&key, None, window, cx);
            host.window_lost(&key, new.into(), cx);
            assert!(!bridge.active(&at));
            host.seen(&key, Some(size(px(430.0), px(510.0))), window, cx);
            assert!(bridge.active(&at));
            assert_eq!(bridge.wings.room_of(&at), Some((430, 510)));
        }).unwrap();
    });
    runtime.block_on(world.kernel.close());
    let expected = [true, false, true, false, true].map(|visible| (at.surface.clone(), visible));
    assert_eq!(received.try_iter().collect::<Vec<_>>(), expected);
}

#[gpui::test]
fn an_island_draw_reclaims_the_room_before_the_old_wing_reports_loss(cx: &mut TestAppContext) {
    let (bridge, _) = Bridge::new(false);
    let host = Beside(Rc::downgrade(&bridge));
    let old = cx.add_window(|_, _| Page::new(|_| {}));
    let island = cx.add_window(|_, _| Page::new(|_| {}));
    let entry = page(KEY);
    let at = At::of(Point::IslandPage, KEY).unwrap();
    let small = size(px(300.0), px(400.0));
    cx.update(|cx| {
        old.update(cx, |_, window, cx| host.seen(&entry.key, Some(small), window, cx)).unwrap();
        island.update(cx, |_, window, cx| {
            drop(bridge.page(&entry, size(px(640.0), px(560.0)), window, cx));
        }).unwrap();
        assert!(bridge.wings.room_of(&at).is_none());
        assert_eq!(bridge.rooms.borrow().get(&at), Some(&(640, 560)));
        let current = cx.new(|_| Page::new(|_| {}));
        bridge.views.borrow_mut().insert(at.clone(), current.clone());
        bridge.shown.borrow_mut().insert(at.clone());
        bridge.wings.shown.borrow_mut().insert(at.clone(), Shown { window: old.into(), room: whole(small) });
        old.update(cx, |_, window, cx| drop(host.page(&entry, small, window, cx))).unwrap();
        host.window_lost(&entry.key, old.into(), cx);
        assert!(bridge.wings.window_of(&at).is_none());
        assert!(bridge.active(&at));
        assert_eq!(bridge.owners.borrow().get(&at).copied(), Some(island.into()));
        assert_eq!(bridge.element(&at).unwrap().entity_id(), current.entity_id());
        assert_eq!(bridge.rooms.borrow().get(&at), Some(&(640, 560)));
    });
}

#[gpui::test]
fn a_stopped_page_cannot_be_rebound_by_a_late_draw(cx: &mut TestAppContext) {
    let (bridge, _) = Bridge::new(false);
    let host = Beside(Rc::downgrade(&bridge));
    let old = cx.add_window(|_, _| Page::new(|_| {}));
    let new = cx.add_window(|_, _| Page::new(|_| {}));
    let entry = page(KEY);
    let at = At::of(Point::IslandPage, KEY).unwrap();
    cx.update(|cx| {
        old.update(cx, |_, window, cx| {
            host.seen(&entry.key, Some(size(px(320.0), px(410.0))), window, cx);
            bridge.shown.borrow_mut().insert(at.clone());
            bridge.owners.borrow_mut().remove(&at);
            drop(host.page(&entry, size(px(330.0), px(440.0)), window, cx));
            assert!(!bridge.owners.borrow().contains_key(&at));
        }).unwrap();
        host.window_lost(&entry.key, old.into(), cx);
        assert!(!bridge.active(&at));
        assert!(bridge.wings.room_of(&at).is_none());
        new.update(cx, |_, window, cx| {
            host.seen(&entry.key, Some(size(px(350.0), px(460.0))), window, cx);
        }).unwrap();
        host.window_lost(&entry.key, old.into(), cx);
        assert_eq!(bridge.wings.room_of(&at), Some((350, 460)));
        assert_eq!(bridge.owners.borrow().get(&at).copied(), Some(new.into()));
    });
}
