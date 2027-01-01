use std::time::{Duration, Instant};

use app_kit::{Look, Spec, Theme, install, unit};
use app_shell_core::{arbiter::desk::{Desk, Wishes}, settings::IslandSettings};
use app_shell_ui::{Island, Room};
use fuyu_api::{Caller, Inbound, Point};
use fuyu_contracts_island::{OpenInstance, WindowHost};
use fuyu_view::{List, Node, row_item, text};
use futures::FutureExt;
use gpui::{EntityId, Role, TestAppContext, VisualTestContext, px, size};
use serde_json::json;

use super::bridge::{At, Bridge};
use crate::offer::fake;

const PLUGIN: &str = "@demo/one";
const POINTS: &str = r#"points = [
    { kind = "plugin-window/v1", id = "bar", window = "small", title = { zh = "栏", en = "Bar" }, edge = { side = "bottom", thickness = 144, resizable = true } },
    { kind = "plugin-window/v1", id = "main", window = "normal", title = { zh = "窗口", en = "Window" } }
]"#;

fn drawing() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, frame } => {
                let tree: Node = if surface.id == "bar#a" && frame.height == 320 {
                    text("旧回包").into()
                } else {
                    let rows = (0..40).map(|i| row_item(format!("r{i}"), format!("第 {i} 行")));
                    List::of("items", rows).name(frame.height.to_string()).into()
                };
                out.done(*id, json!(tree));
            }
            _ => {}
        }
        Ok(())
    })
}

fn open(host: &dyn WindowHost, id: &str, instance: &str, cx: &mut TestAppContext) -> (At, VisualTestContext) {
    let before = cx.windows();
    let request = OpenInstance { window: id.into(), instance: Some(instance.into()), at: None };
    let at = At::new(PLUGIN, Point::Window, &request.id());
    let caller = Caller::of(&at.plugin).with_by_user(true);
    let mut opened = host.open_window(caller, request);
    assert!(opened.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    opened.now_or_never().unwrap().unwrap();
    let handle = cx.windows().into_iter().find(|handle| !before.contains(handle)).unwrap();
    let mut view = VisualTestContext::from_window(handle, cx);
    view.simulate_accessibility_activation();
    (at, view)
}

fn check(bridge: &Bridge, at: &At, cx: &mut VisualTestContext, room: u32, limit: f32) -> (EntityId, EntityId) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if !bridge.refresh.borrow().loading(at) && bridge.element(at).is_some() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(15), "未收到 {} 的页面", at.name());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(bridge.popup_room(at).unwrap().1, room);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, cx| {
        let tree = window.last_a11y_tree_update().unwrap();
        let name = room.to_string();
        let (_, node) = tree.nodes.iter().find(|(_, node)| node.role() == Role::List && node.label() == Some(name.as_str())).unwrap();
        let bounds = node.bounds().unwrap();
        let height = (bounds.y1 - bounds.y0) / f64::from(window.scale_factor());
        let expected = f64::from(f32::from(unit(limit).to_pixels(window.rem_size())));
        assert!((height - expected).abs() <= 1.0, "{height} vs {expected}");
        let page = bridge.element(at).unwrap();
        (page.entity_id(), page.read(cx).list("items").unwrap().entity_id())
    })
}

#[gpui::test]
fn each_window_uses_its_latest_content_height_when_reusing_the_page(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("drawing", drawing);
        world.install(PLUGIN, "drawing", POINTS).await;
        world.up(PLUGIN).await;
        world
    });
    let (bridge, teller) = Bridge::new(true);
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let owner = bridge.clone();
    let island = cx.add_window(move |_, _| Island::new(owner, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
    let host = cx.update(|cx| {
        bridge.feed(island, cx);
        let host = bridge.window_host(cx);
        bridge.places.connected.set(false);
        host
    });
    teller.ready(world.kernel.clone());
    cx.run_until_parked();
    let (a, mut first) = open(&*host, "bar", "a", cx);
    let (b, mut second) = open(&*host, "bar", "b", cx);
    first.simulate_resize(size(px(720.0), px(144.0)));
    second.simulate_resize(size(px(720.0), px(380.0)));
    cx.update(|cx| {
        bridge.measured(&a, (720, 144), cx);
        bridge.measured(&b, (720, 380), cx);
    });
    let initial = check(&bridge, &a, &mut first, 144, 100.0);
    let other = check(&bridge, &b, &mut second, 380, 240.0);
    assert_ne!(initial.0, other.0);
    fake::lock(&world.fakes.heard).clear();
    first.simulate_resize(size(px(720.0), px(540.0)));
    cx.update(|cx| {
        bridge.measured(&a, (720, 320), cx);
        bridge.measured(&a, (720, 460), cx);
        bridge.measured(&a, (720, 540), cx);
        bridge.measured(&a, (0, 180), cx);
        bridge.measured(&a, (720, 0), cx);
        Theme::of(cx).with_look(Look::Light).install(cx);
        bridge.look_changed(cx);
    });
    assert_eq!(check(&bridge, &a, &mut first, 540, 400.0), initial);
    assert_eq!(check(&bridge, &b, &mut second, 380, 240.0), other);
    let heights: Vec<_> = fake::lock(&world.fakes.heard).iter().filter_map(|(_, message)| {
        let Inbound::Render { surface, frame, .. } = serde_json::from_str(message).unwrap() else { return None };
        (surface == a.surface).then_some(frame.height)
    }).collect();
    assert_eq!(heights, [320, 540]);
    first.simulate_resize(size(px(960.0), px(180.0)));
    cx.update(|cx| bridge.measured(&a, (960, 180), cx));
    assert_eq!(check(&bridge, &a, &mut first, 180, 100.0), initial);
    let (normal, mut main) = open(&*host, "main", "a", cx);
    let mut resize = |height| {
        main.simulate_resize(size(px(520.0), px(height)));
        main.run_until_parked();
        let room = bridge.popup_room(&normal).unwrap().1;
        assert!((height as u32 - 24..height as u32).contains(&room));
        check(&bridge, &normal, &mut main, room, (room as f32 - 140.0).max(100.0))
    };
    assert_eq!(resize(240.0), resize(600.0));
    let page = bridge.element(&a).unwrap();
    for is_plain in [true, false] {
        let plain = is_plain.then(|| PLUGIN.to_owned()).into_iter().collect();
        cx.update(|cx| bridge.set_plain(plain, cx));
        assert_eq!((bridge.is_plain(PLUGIN), cx.read(|cx| page.read(cx).is_plain())), (is_plain, is_plain));
        assert_eq!(bridge.element(&a).unwrap().entity_id(), page.entity_id());
    }
    cx.update(|cx| bridge.popups_gone(&a.plugin, cx));
    cx.run_until_parked();
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn a_window_with_two_faces_turns_when_the_user_picks_the_other(cx: &mut TestAppContext) {
    const TWO: &str = r#"points = [
        { kind = "plugin-window/v1", id = "main", title = { zh = "窗口", en = "Window" }, page = "assets/page/index.html", page_by_choice = true }
    ]"#;
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("drawing", drawing);
        world.install(PLUGIN, "drawing", TWO).await;
        world.up(PLUGIN).await;
        world
    });
    let (bridge, teller) = Bridge::new(true);
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let owner = bridge.clone();
    let island = cx.add_window(move |_, _| Island::new(owner, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
    let host = cx.update(|cx| {
        bridge.feed(island, cx);
        let host = bridge.window_host(cx);
        bridge.places.connected.set(false);
        host
    });
    teller.ready(world.kernel.clone());
    cx.run_until_parked();
    let (at, _view) = open(&*host, "main", "a", cx);
    let drawn = |cx: &mut TestAppContext| {
        let start = Instant::now();
        while bridge.element(&at).is_none() {
            assert!(start.elapsed() < Duration::from_secs(15), "没有画插件的界面");
            std::thread::sleep(Duration::from_millis(5));
            cx.run_until_parked();
        }
    };
    drawn(cx);
    let windows = cx.windows().len();
    assert!(!bridge.is_web_window(&at) && bridge.element(&at).is_some());
    for picked in [true, false] {
        let paged = picked.then(|| PLUGIN.to_owned()).into_iter().collect();
        cx.update(|cx| bridge.set_paged(paged, cx));
        cx.run_until_parked();
        assert_eq!(bridge.is_web_window(&at), picked);
        assert_eq!(cx.windows().len(), windows);
    }
    drawn(cx);
    cx.update(|cx| bridge.popups_gone(&at.plugin, cx));
    cx.run_until_parked();
    runtime.block_on(world.kernel.close());
}
