use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use app_kernel::Why;
use app_shell_core::{
    pages::layout::PageLayout,
    place::Rect,
    tray::{Deed as TrayDeed, Display, TraySettings, TrayStyle},
};
use app_shell_native::Pixels;
use app_shell_ui::tray::{CARD_ROOM, TrayCard};
use fuyu_api::{Inbound, Outbound, Point};
use fuyu_view::Node;
use gpui::{AppContext, Entity, Modifiers, TestAppContext, VisualContext, VisualTestContext, point as spot, px};
use serde_json::json;

use crate::{
    asks::{Rig, point},
    fake,
    lined::seen,
};

fn icon() -> Pixels {
    Pixels::new(1700, 1050, 24, 24)
}

fn cards() -> fake::Act {
    let pressed = Arc::new(AtomicUsize::new(0));
    Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Act { surface, .. } if surface.point == Point::Tray => {
                pressed.fetch_add(1, Ordering::SeqCst);
                out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
            }
            Inbound::Render { id, surface, frame } => {
                let label = format!("tray:{}:{}:{}:{}", surface.id, frame.width, frame.height, pressed.load(Ordering::SeqCst));
                let tree: Node = if surface.point == Point::Tray {
                    fuyu_view::button(label).on("CardPressed").into()
                } else {
                    fuyu_view::text(label).into()
                };
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn display() -> Display {
    Display {
        area: Rect::new(0, 0, 1920, 1080),
        work: Rect::new(0, 0, 1920, 1040),
        scale: 1.0,
    }
}

fn tray_window(rig: &Rig, cx: &TestAppContext) -> VisualTestContext {
    let island = rig.window.window_handle();
    let handle = cx.windows().into_iter().find(|window| *window != island).expect("the tray card window");
    let mut there = VisualTestContext::from_window(handle, cx);
    there.simulate_accessibility_activation();
    there
}

fn tray_frame(rig: &mut Rig, cx: &mut TestAppContext) -> String {
    rig.frame(cx);
    let mut there = tray_window(rig, cx);
    there.update(|window, _| window.refresh());
    there.run_until_parked();
    there.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default())
}

fn see_tray(rig: &mut Rig, cx: &mut TestAppContext, what: &str, ready: impl Fn(&str, &fake::World) -> bool) -> String {
    let began = Instant::now();
    loop {
        let frame = tray_frame(rig, cx);
        if ready(&frame, &rig.world) {
            return frame;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "{what} did not happen: {frame}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn press_in_tray(rig: &mut Rig, cx: &mut TestAppContext, label: &str) {
    for _ in 0..30 {
        tray_frame(rig, cx);
    }
    let mut there = tray_window(rig, cx);
    let (x, y) = there.update(|window, _| {
        let scale = f64::from(window.scale_factor());
        let tree = window.last_a11y_tree_update().expect("a tree of what is drawn");
        let bounds = tree.nodes.iter().find(|(_, node)| node.label() == Some(label)).and_then(|(_, node)| node.bounds()).expect("drawn");
        (((bounds.x0 + bounds.x1) / 2.0 / scale) as f32, ((bounds.y0 + bounds.y1) / 2.0 / scale) as f32)
    });
    there.simulate_click(spot(px(x), px(y)), Modifiers::default());
    there.run_until_parked();
}

#[gpui::test]
fn tray_cards_draw_when_open_forward_presses_hide_on_close_drop_when_stopped_and_skip_disabled_ones(cx: &mut TestAppContext) {
    let one = [point("tray.card/v2", "one", ""), point("island.page/v2", "main", "")];
    let two = [point("tray.card/v2", "two", "")];
    let off_in_tray = [point("tray.card/v2", "three", "")];
    let mut rig = Rig::with(cx, cards, &[("@a/one", &one), ("@a/two", &two), ("@a/three", &off_in_tray)], |_| {});

    let menus = Rc::new(Cell::new(0_usize));
    let deeds = Rc::new(std::cell::RefCell::new(Vec::<TrayDeed>::new()));
    rig.bridge.on_tray_deed({
        let deeds = Rc::clone(&deeds);
        move |deed, _| deeds.borrow_mut().push(deed)
    });
    rig.bridge.on_tray_menu({
        let menus = Rc::clone(&menus);
        move |_| menus.set(menus.get() + 1)
    });

    let card: Entity<TrayCard> = cx.update(|cx| {
        rig.bridge.set_tray_layout(PageLayout::default(), cx);
        let host = rig.bridge.clone();
        let card = cx.new(|cx| {
            let mut card = TrayCard::headless(host, vec![display()], (1710, 1060), cx);
            card.set_settings(
                TraySettings {
                    visible: true,
                    style: TrayStyle::Entry,
                    cards: vec!["@a/two".into(), "@a/one".into()],
                },
                cx,
            );
            card
        });
        rig.bridge.set_tray(card.clone(), cx);
        card
    });
    rig.ready(cx);
    rig.frame(cx);

    assert_eq!(seen(&rig.world, "@a/one", "one", true), 0);
    assert_eq!(seen(&rig.world, "@a/two", "two", true), 0);
    assert_eq!(seen(&rig.world, "@a/three", "three", true), 0);
    assert_eq!(rig.world.heard("@a/three", r#""id":"three""#), 0);

    cx.update(|cx| {
        let host = rig.bridge.clone();
        let nowhere = cx.new(|cx| TrayCard::headless(host, Vec::new(), (1710, 1060), cx));
        nowhere.update(cx, |card, cx| card.clicked(icon(), cx));
        assert!(!nowhere.read(cx).is_open(cx));
    });
    cx.run_until_parked();
    assert_eq!(menus.get(), 1);

    cx.update(|cx| card.update(cx, |card, cx| card.clicked(icon(), cx)));
    cx.run_until_parked();
    assert!(cx.read(|cx| card.read(cx).is_open(cx)));

    let (wide, tall) = CARD_ROOM;
    let first_one = format!("tray:one:{wide}:{tall}:0");
    let first_two = format!("tray:two:{wide}:{tall}:0");
    let frame = see_tray(&mut rig, cx, "both enabled cards drawn", |frame, world| {
        frame.contains(&first_one)
            && frame.contains(&first_two)
            && seen(world, "@a/one", "one", true) == 1
            && seen(world, "@a/two", "two", true) == 1
    });
    assert!(frame.find(&first_two).unwrap() < frame.find(&first_one).unwrap());
    assert_eq!(seen(&rig.world, "@a/three", "three", true), 0);
    assert_eq!(rig.world.heard("@a/three", r#""id":"three""#), 0);

    press_in_tray(&mut rig, cx, &first_one);
    let pressed_one = format!("tray:one:{wide}:{tall}:1");
    see_tray(&mut rig, cx, "the button press reaching the plugin and redrawing", |frame, world| {
        world.heard("@a/one", "CardPressed") == 1 && frame.contains(&pressed_one)
    });
    assert_eq!(rig.world.heard("@a/two", "CardPressed"), 0);

    rig.runtime.block_on(rig.world.kernel.turn_off("@a/two", Why::User)).expect("turned off");
    see_tray(&mut rig, cx, "the stopped plugin removed from the tray card", |frame, _| {
        !frame.contains("tray:two:") && frame.contains(&pressed_one)
    });

    press_in_tray(&mut rig, cx, "打开main");
    cx.run_until_parked();
    assert!(!cx.read(|cx| card.read(cx).is_open(cx)));
    assert_eq!(deeds.take(), [TrayDeed::Page { key: "@a/one#main".into() }]);
    let began = Instant::now();
    while seen(&rig.world, "@a/one", "one", false) != 1 {
        rig.frame(cx);
        assert!(began.elapsed() < Duration::from_secs(10), "the plugin was not told its card closed");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(rig.world.heard("@a/three", r#""id":"three""#), 0);

    let extra: Vec<_> = cx
        .windows()
        .into_iter()
        .filter(|window| *window != rig.window.window_handle())
        .collect();
    drop(card);
    for window in extra {
        drop(cx.update(|cx| cx.update_window(window, |_, window, _| window.remove_window())));
    }
    rig.close(cx);
}
