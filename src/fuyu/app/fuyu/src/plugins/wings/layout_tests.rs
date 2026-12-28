use std::{rc::Rc, sync::atomic::Ordering, time::Duration};

use app_kernel::Patience;
use app_shell_core::{
    pages::{book::{Book, Page}, layout::{Dock, PageLayout}},
    place::Edge,
    settings::IslandSettings,
    wing::{WingEdge, WingSettings},
};
use app_shell_ui::{Host, tray::TrayCard, wing::{Seen, SideWing}};
use gpui::{App, AppContext, TestAppContext};

use super::{Beside, Bridge};
use crate::offer::fake;

const RUST: &str = "@b/rust#main";
const NODE: &str = "@y/node#main";

async fn plugins() -> fake::World {
    let points = r#"points = [{ kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } }]"#;
    let world = fake::World::new();
    world.fakes.script("page", fake::quiet);
    world.fakes.node.store(true, Ordering::SeqCst);
    world.install("@b/rust", "page", points).await;
    let folder = world.package("@y/node", "1.0.0", "page", &format!("runtime = \"node\"\n{points}"));
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up("@b/rust").await;
    world.up("@y/node").await;
    world
}

fn saved(prefix: &str) -> PageLayout {
    let mut layout = PageLayout { order: vec![NODE.into(), RUST.into()], ..PageLayout::default() };
    for i in 0..63 {
        layout.set_dock(&format!("@{prefix}/offline#{i}"), Dock::Left);
    }
    layout
}

#[track_caller]
fn locations(bridge: &Bridge, saved: &PageLayout, expected: [Option<Dock>; 2], cx: &App) {
    let island = IslandSettings { layout: saved.clone(), ..IslandSettings::default() }.cleaned();
    let pages = [RUST, NODE].map(|key| Page::new(key, None));
    let top = Book { pages: &pages, layout: &island.layout, sides: bridge.wing_sides() };
    for (key, place) in [RUST, NODE].into_iter().zip(expected) {
        assert_eq!(top.is_shown(key), place == Some(Dock::Top), "top {key}");
        for edge in WingEdge::BOTH {
            let listed = bridge.wings.sides.borrow().get(&edge).is_some_and(|wing| wing.read(cx).has(key));
            assert_eq!(listed, place == Some(edge.dock()), "{edge:?} {key}");
        }
    }
}

#[gpui::test]
fn the_island_and_wings_agree_on_the_last_dock_and_forward_only_listed_pages(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(plugins());
    let (bridge, _) = Bridge::new(false);
    bridge.kernel.replace(Some(world.kernel.clone()));
    let (top, left, right) = (Some(Dock::Top), Some(Dock::Left), Some(Dock::Right));
    cx.update(|cx| {
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        let mut old = saved("z");
        old.set_dock(RUST, Dock::Left);
        old.set_dock(NODE, Dock::Right);
        bridge.set_tray_layout(old.clone(), cx);
        locations(&bridge, &old, [top, top], cx);
        assert!(!bridge.opens_beside(RUST, true, cx));
        let tray = cx.new(|cx| TrayCard::headless(bridge.clone(), Vec::new(), (0, 0), cx));
        bridge.set_tray(tray.clone(), cx);
        let keys = |cx: &App| {
            tray.read(cx).state().pages.iter().map(|page| page.key.to_string()).collect::<Vec<_>>()
        };

        let mut settings = WingSettings::default();
        for edge in WingEdge::BOTH {
            settings.side_mut(edge).on = true;
            let host = Rc::new(Beside(Rc::downgrade(&bridge)));
            let wing = cx.new(|cx| SideWing::seeing(Rc::new(Seen::default), edge, host, cx));
            bridge.wings.sides.borrow_mut().insert(edge, wing);
        }
        bridge.set_wings(settings.clone(), cx);
        locations(&bridge, &old, [left, right], cx);

        let rust = (RUST, Dock::Left);
        let node = (NODE, Dock::Right);
        for (first, second, before) in [(rust, node, [left, top]), (node, rust, [top, right])] {
            let mut layout = saved("a");
            layout.set_dock(first.0, first.1);
            bridge.set_tray_layout(layout.clone(), cx);
            locations(&bridge, &layout, before, cx);
            layout.set_dock(second.0, second.1);
            bridge.set_tray_layout(layout.clone(), cx);
            locations(&bridge, &layout, [left, top], cx);
            assert!(!bridge.opens_beside(NODE, true, cx));
            assert!(bridge.opens_beside(RUST, false, cx));
            assert!(bridge.wings.sides.borrow()[&WingEdge::Left].read(cx).is_open());
            bridge.set_tray_layout(layout.clone().cleaned(), cx);
            locations(&bridge, &layout, [left, top], cx);
            layout.set_dock(RUST, Dock::Top);
            bridge.set_tray_layout(layout.clone(), cx);
            locations(&bridge, &layout, [top, right], cx);
            assert!(bridge.opens_beside(NODE, true, cx));
            assert!(bridge.wings.sides.borrow()[&WingEdge::Right].read(cx).is_open());
        }
        let mut layout = saved("m");
        layout.order.push(NODE.into());
        layout.set_dock(RUST, Dock::Right);
        layout.set_dock(NODE, Dock::Left);
        bridge.set_tray_layout(layout.clone(), cx);
        locations(&bridge, &layout, [right, top], cx);
        assert_eq!(keys(cx), [NODE, RUST]);
        layout.set_hidden(RUST, true);
        bridge.set_tray_layout(layout.clone(), cx);
        locations(&bridge, &layout, [None, top], cx);
        assert!(!bridge.opens_beside(RUST, true, cx));
        assert_eq!(keys(cx), [NODE]);
        layout.set_hidden(RUST, false);
        layout.set_dock("@m/offline#0", Dock::Top);
        bridge.set_tray_layout(layout.clone(), cx);
        locations(&bridge, &layout, [right, left], cx);
        assert!(bridge.opens_beside(RUST, true, cx));
        assert!(bridge.opens_beside(NODE, false, cx));

        settings.left.on = false;
        bridge.set_wings(settings, cx);
        locations(&bridge, &layout, [right, top], cx);
        assert!(!bridge.opens_beside(NODE, true, cx));
        assert!(bridge.wings.sides.borrow()[&WingEdge::Right].read(cx).is_open());
        bridge.look_at_wings(Some(Edge::Right), &[], Duration::ZERO, cx);
        locations(&bridge, &layout, [top, top], cx);
        assert!(!bridge.opens_beside(RUST, false, cx));
        bridge.tray_card.take();
    });
    runtime.block_on(world.kernel.close());
}
