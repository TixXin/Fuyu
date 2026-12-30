use std::{rc::Rc, sync::{Arc, atomic::Ordering}};

use app_kernel::Patience;
use app_kit::{Spec, Theme, install};
use app_shell_core::place::Rect;
use app_shell_native::Pixels;
use app_system_base::flow::{Heard, begin};
use fuyu_contracts_island::{OpenInstance, UpdateWindow, WindowBounds, WindowInfo};
use fuyu_system_capture::screen::{Display, FakeScreen, Rect as Area, ScreenV1};
use gpui::TestAppContext;
use tokio::runtime::Builder;

use super::{Bridge, Moment, Screen};
use super::super::Inside;
use crate::offer::fake::{World, quiet};

const RUST: &str = "@sample/bottom";
const NODE: &str = "@sample/right";
const B: &str = if cfg!(windows) { r"\\.\DISPLAY27" } else { "27" };

async fn plugins() -> World {
    let world = World::new();
    let service = Arc::new(FakeScreen::default());
    let area = Area::new(-1500, -120, 1500, 900);
    service.set_displays(vec![Display::new(B.into(), area, area, 1.5, false)]);
    world.kernel.system("screen", |_| {}, |ctx| {
        ctx.provide::<ScreenV1>(service);
        Ok(())
    }).unwrap();
    world.fakes.script("ok", quiet);
    world.install(RUST, "ok", r#"
        points = [
            { kind = "plugin-window/v1", id = "dock", title = { zh = "底条", en = "Bottom" }, window = "small", edge = { side = "bottom", thickness = 80, resizable = true } },
            { kind = "plugin-window/v1", id = "free", title = { zh = "普通", en = "Plain" }, window = "small" }
        ]
    "#).await;
    world.up(RUST).await;
    world.fakes.node.store(true, Ordering::SeqCst);
    let declaration = format!(r#"
        runtime = "node"
        points = [
            {{ kind = "plugin-window/v1", id = "dock", title = {{ zh = "右栏", en = "Right" }}, window = "small", edge = {{ side = "right", display = '{B}', thickness = 112, auto_hide = true, resizable = true }} }}
        ]
    "#);
    let folder = world.package(NODE, "1.0.0", "ok", &declaration);
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(NODE).await;
    world
}

fn open(bridge: &Bridge, plugin: &str, id: &str, cx: &mut TestAppContext) -> Rc<Inside> {
    let request = OpenInstance { window: id.into(), ..Default::default() };
    let host = cx.update(|cx| bridge.show_window(plugin, request, false, cx)).unwrap();
    cx.run_until_parked();
    assert!(host.info.borrow().visible);
    host
}

fn notify(bridge: &Bridge, moment: Moment, screens: &[Screen], cx: &mut TestAppContext) -> usize {
    let mut reads = 0;
    cx.update(|cx| bridge.refresh_work(moment, || {
        assert!(bridge.popups.try_borrow_mut().is_ok());
        reads += 1;
        screens.to_vec()
    }, cx));
    reads
}

fn settle(cx: &mut TestAppContext) {
    cx.run_until_parked();
    let rest = cx.read(|cx| Theme::of(cx).motion.rest);
    cx.executor().advance_clock(rest);
    cx.run_until_parked();
}

fn bounds(host: &Inside) -> WindowBounds {
    host.info.borrow().bounds
}

#[gpui::test]
fn one_native_snapshot_updates_both_runtimes_without_a_desktop(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(plugins());
    let (bridge, _) = Bridge::new(false);
    bridge.kernel.replace(Some(world.kernel.clone()));
    assert!(bridge.desktop.borrow().is_none());
    let heard = Heard::default();
    let mut rust = bridge.places.changes.listen(RUST, heard.out());
    let mut node = bridge.places.changes.listen(NODE, heard.out());
    assert!(begin(&mut rust).is_pending() && begin(&mut node).is_pending());
    let free = open(&bridge, RUST, "free", cx);
    cx.update(|cx| bridge.popup_screens(Moment::SpaceChanged, cx));
    assert_eq!(notify(&bridge, Moment::ScreensChanged, &[], cx), 0);
    let a = open(&bridge, RUST, "dock", cx);
    let b = open(&bridge, NODE, "dock", cx);
    let windows = || [a.window.get(), b.window.get(), free.window.get()];
    let original = windows();
    let plain = bounds(&free);
    let main = Pixels::new(0, 0, 1440, 900);
    let other = Pixels::new(-1500, -120, 1500, 900);
    let mut screens = [
        Screen { id: "A".into(), area: main, work: main, scale: 1.0, primary: true, notch: None },
        Screen { id: "B".into(), area: other, work: other, scale: 1.5, primary: false, notch: None },
    ];
    assert_eq!(notify(&bridge, Moment::ScreensChanged, &screens, cx), 1);
    settle(cx);
    let bottom = WindowBounds { x: 0, y: 820, width: 1440, height: 80 };
    let full = WindowBounds { x: -171, y: -117, width: 112, height: 596 };
    assert_eq!((bounds(&a), bounds(&b)), (bottom, full));
    let frame = |host: &Inside, cx: &TestAppContext| {
        cx.read(|cx| bridge.popup(&host.at).unwrap().read(cx).frame_on_screen().unwrap())
    };
    assert_eq!(frame(&a, cx), Rect::new(0, 820, 1440, 80));
    _ = heard.take();
    let changes = || heard.take().into_iter()
        .map(|event| serde_json::from_value::<WindowInfo>(event).unwrap()).collect::<Vec<_>>();
    let low = Pixels::new(-1500, -120, 1500, 840);
    let left = Pixels::new(-1440, -120, 1440, 900);
    let shorter = WindowBounds { height: 558, ..full };
    for (moment, work, expected, count) in [
        (Moment::ScreensChanged, low, shorter, 1),
        (Moment::ScreensChanged, low, shorter, 0),
        (Moment::Resumed, left, full, 1),
        (Moment::ScreensChanged, other, full, 0),
        (Moment::SpaceChanged, low, shorter, 1),
    ] {
        screens[1].work = work;
        assert_eq!(notify(&bridge, moment, &screens, cx), 1);
        assert!(changes().is_empty());
        settle(cx);
        assert_eq!(windows(), original);
        let height = if work == low { 837 } else { 894 };
        assert_eq!(frame(&b, cx), Rect::new(-171, -117, 168, height));
        assert_eq!((bounds(&a), bounds(&b), bounds(&free)), (bottom, expected, plain));
        assert_eq!(changes(), vec![b.info.borrow().clone(); count]);
    }
    assert_eq!(notify(&bridge, Moment::FrontChanged, &screens, cx), 0);
    screens[1].scale = 1.0;
    screens[1].work = Pixels::new(-1500, -94, 1440, 874);
    assert_eq!(notify(&bridge, Moment::Rescaled(1.0), &screens, cx), 1);
    settle(cx);
    assert_eq!(bounds(&b), WindowBounds { x: -172, y: -94, width: 112, height: 872 });
    assert_eq!(changes(), [b.info.borrow().clone()]);
    screens[1].work = Pixels::new(-1500, -94, 1500, 802);
    assert_eq!(notify(&bridge, Moment::SpaceChanged, &screens, cx), 1);
    settle(cx);
    assert_eq!(bounds(&b), WindowBounds { x: -114, y: -94, width: 112, height: 802 });
    assert_eq!(changes(), [b.info.borrow().clone()]);
    let hide = |name: &str, cx: &mut TestAppContext| {
        let request = UpdateWindow { id: "dock".into(), visible: Some(false), ..Default::default() };
        cx.update(|cx| bridge.change_window(name, request, true, cx)).unwrap();
        cx.run_until_parked();
    };
    hide(NODE, cx);
    let hidden = bounds(&b);
    _ = heard.take();
    screens[1].work = other;
    screens[0].work = Pixels::new(0, 0, 1440, 850);
    assert_eq!(notify(&bridge, Moment::ScreensChanged, &screens, cx), 1);
    settle(cx);
    assert_eq!(bounds(&a), WindowBounds { y: 770, ..bottom });
    assert_eq!(changes(), [a.info.borrow().clone()]);
    assert_eq!(bounds(&b), hidden);
    assert!(b.window.get().is_none() && !b.info.borrow().visible);
    hide(RUST, cx);
    assert_eq!(notify(&bridge, Moment::SpaceChanged, &screens, cx), 0);
    assert_eq!(bounds(&free), plain);
    let replacement = open(&bridge, NODE, "dock", cx);
    assert_eq!(notify(&bridge, Moment::Resumed, &screens, cx), 1);
    cx.update(|cx| bridge.remove_window(&replacement.at, cx));
    let next = open(&bridge, NODE, "dock", cx);
    assert!(!Rc::ptr_eq(&replacement, &next));
    let first = bounds(&next);
    _ = heard.take();
    settle(cx);
    assert_eq!(bounds(&next), first);
    assert!(changes().is_empty());
    for host in [&a, &next, &free] {
        cx.update(|cx| bridge.remove_window(&host.at, cx));
    }
    cx.run_until_parked();
    runtime.block_on(world.kernel.close());
}
