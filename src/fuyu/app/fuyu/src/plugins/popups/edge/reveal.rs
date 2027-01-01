use std::{rc::Rc, sync::atomic::Ordering};

use app_kernel::Patience;
use app_kit::{Spec, Theme, install};
use app_shell_core::popup::EdgeShare;
use app_shell_native::{Pixels, Screen};
use fuyu_contracts_island::{OpenInstance, UpdateWindow};
use gpui::TestAppContext;
use tokio::runtime::Builder;

use super::{Bridge, Edge, Inside, Popup, Rect};
use crate::offer::fake::{World, quiet};

const RUST: &str = "@sample/rust-bar";
const NODE: &str = "@sample/node-bar";

async fn plugins() -> World {
    let world = World::new();
    world.fakes.script("ok", quiet);
    world.install(RUST, "ok", r#"
        points = [
            { kind = "plugin-window/v1", id = "dock", title = { zh = "底栏", en = "Bottom" }, window = "small", edge = { side = "bottom", thickness = 64, auto_hide = true, resizable = true } },
            { kind = "plugin-window/v1", id = "fixed", title = { zh = "常显", en = "Fixed" }, window = "small", edge = { side = "bottom", thickness = 40 } }
        ]
    "#).await;
    world.up(RUST).await;
    world.fakes.node.store(true, Ordering::SeqCst);
    let folder = world.package(NODE, "1.0.0", "ok", r#"
        runtime = "node"
        points = [
            { kind = "plugin-window/v1", id = "dock", title = { zh = "底栏", en = "Bottom" }, window = "small", edge = { side = "bottom", thickness = 40, auto_hide = true } },
            { kind = "plugin-window/v1", id = "side", title = { zh = "右栏", en = "Right" }, window = "small", edge = { side = "right", thickness = 48, auto_hide = true } }
        ]
    "#);
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(NODE).await;
    world
}

fn open(bridge: &Bridge, plugin: &str, id: &str, instance: Option<&str>, cx: &mut TestAppContext) -> Rc<Inside> {
    let request = OpenInstance { window: id.into(), instance: instance.map(str::to_owned), at: None };
    let host = cx.update(|cx| bridge.show_window(plugin, request, false, cx)).unwrap();
    cx.run_until_parked();
    assert!(host.info.borrow().visible);
    let windows: Vec<_> = bridge.popups.borrow().values().filter_map(|held| held.popup()).collect();
    let screen = Screen {
        id: "A".into(), area: Pixels::new(0, 0, 1200, 800), work: Pixels::new(0, 0, 1200, 760),
        scale: 1.0, primary: true, notch: None,
    };
    cx.update(|cx| Popup::refresh_edge_work(&windows, true, || vec![screen], |_| {}, cx));
    host
}

fn first_segment(probe: &EdgeShare, end: i32) {
    let claim = probe.claim();
    assert!(claim.contains((2, 754)));
    assert!(claim.contains((end - 1, 759)));
    assert!(!claim.contains((end, 759)));
}

#[gpui::test]
fn real_popup_creation_shares_only_auto_hiding_instances_and_releases_the_original_only(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(plugins());
    let (bridge, _) = Bridge::new(false);
    bridge.kernel.replace(Some(world.kernel.clone()));
    let probe = bridge.edge_reveals.join(Edge::Bottom);
    probe.place("A", Rect::new(2, 754, 1196, 6));
    let fixed = open(&bridge, RUST, "fixed", None, cx);
    let side = open(&bridge, NODE, "side", None, cx);
    first_segment(&probe, 1198);
    let a = open(&bridge, RUST, "dock", Some("a"), cx);
    first_segment(&probe, 600);
    let node = open(&bridge, NODE, "dock", None, cx);
    first_segment(&probe, 400);
    let frame = |host: &Inside, cx: &TestAppContext| {
        cx.read(|cx| bridge.popup(&host.at).unwrap().read(cx).frame_on_screen().unwrap())
    };
    assert_eq!(frame(&a, cx), Rect::new(2, 696, 1196, 64));
    assert_eq!(frame(&node, cx), Rect::new(2, 720, 1196, 40));
    assert_eq!(frame(&side, cx), Rect::new(1150, 2, 48, 758));
    let hide = UpdateWindow { id: "dock".into(), visible: Some(false), ..UpdateWindow::default() };
    cx.update(|cx| bridge.change_window(NODE, hide, true, cx)).unwrap();
    first_segment(&probe, 600);
    let b = open(&bridge, RUST, "dock", Some("b"), cx);
    first_segment(&probe, 400);
    let old = bridge.popup(&a.at).unwrap();
    cx.update(|cx| bridge.remove_window(&a.at, cx));
    first_segment(&probe, 600);
    let replacement = open(&bridge, RUST, "dock", Some("a"), cx);
    assert!(a.info.borrow().closed && !Rc::ptr_eq(&a, &replacement));
    first_segment(&probe, 400);
    drop(old);
    cx.run_until_parked();
    first_segment(&probe, 400);
    for host in [&replacement, &b, &side, &fixed, &node] {
        cx.update(|cx| bridge.remove_window(&host.at, cx));
    }
    first_segment(&probe, 1198);
    cx.run_until_parked();
    runtime.block_on(world.kernel.close());
}
