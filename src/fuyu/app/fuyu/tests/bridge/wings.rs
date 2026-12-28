use std::{cell::RefCell, rc::Rc, time::Duration};

use app_shell_core::{
    pages::layout::{Dock, PageLayout},
    place::Edge,
    settings::IslandSettings,
    wing::{Opens, Side, WingSettings},
};
use fuyu_api::Inbound;
use fuyu_view::{Node, column, text};
use gpui::TestAppContext;
use serde_json::json;

use crate::{
    asks::{Rig, point},
    fake,
};

const SHOWN: &str = r#""visible":true"#;
const HIDDEN: &str = r#""visible":false"#;

fn drawing() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } | Inbound::Command { id, .. } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, .. } => {
                let tree: Node = column([text(format!("inside {}", surface.id))]).into();
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn has_beside(rig: &Rig, cx: &mut TestAppContext, plugin: &str) -> bool {
    let opened = rig.island.update(cx, |island, _, cx| island.open_beside(plugin, cx));
    opened.expect("the island is there")
}

fn on() -> WingSettings {
    WingSettings { right: Side { on: true, ..Side::default() }, opens: Opens::Click, ..WingSettings::default() }
}

#[gpui::test]
fn a_page_put_on_a_side_opens_there_and_goes_back_to_the_island_when_the_side_is_off(cx: &mut TestAppContext) {
    let mut rig = Rig::with(cx, drawing, &[("@a/one", &[point("island.page/v2", "main", "")]), ("@a/two", &[point("island.page/v2", "main", "")])], |_| {});
    rig.ready(cx);
    let mut layout = PageLayout::default();
    layout.docks.insert("@a/one#main".into(), Dock::Right);
    let bridge = rig.bridge.clone();
    let windows = cx.windows().len();
    assert!(!has_beside(&rig, cx, "@a/one"));
    let kept: Rc<RefCell<Option<WingSettings>>> = Rc::default();
    let hears = Rc::clone(&kept);
    bridge.keeps_wings(move |settings, _| *hears.borrow_mut() = Some(settings), |_| {}, |_, _, _, _| {});
    cx.update(|cx| {
        bridge.set_tray_layout(layout, cx);
        bridge.set_wings(on(), cx);
    });
    let sides = bridge.wing_sides();
    rig.island.update(cx, |island, _, cx| island.set_sides(sides, cx)).expect("the island is there");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), windows + 1);
    assert!(cx.update(|cx| bridge.look_at_wings(Some(Edge::Right), &[], Duration::ZERO, cx)));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), windows);
    assert!(cx.update(|cx| bridge.look_at_wings(Some(Edge::Top), &[], Duration::ZERO, cx)));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), windows + 1);

    rig.open(cx, "@a/one#main");
    rig.see(cx, "the page being drawn beside", |_, world| world.heard("@a/one", SHOWN) == 1 && world.heard("@a/one", "render") > 0);
    assert_eq!(cx.windows().len(), windows + 2);
    let open = |rig: &Rig, cx: &mut TestAppContext| rig.island.read_with(cx, |island, _| island.is_open()).expect("the island is there");
    assert!(!open(&rig, cx));
    assert_eq!(kept.take().and_then(|kept| kept.right.last_page).as_deref(), Some("@a/one#main"));

    rig.open(cx, "@a/two#main");
    assert!(open(&rig, cx));

    cx.update(|cx| bridge.set_wings(WingSettings::default(), cx));
    let sides = bridge.wing_sides();
    rig.island.update(cx, |island, _, cx| island.set_sides(sides, cx)).expect("the island is there");
    rig.see(cx, "the page being put away", |_, world| world.heard("@a/one", HIDDEN) == 1);
    assert_eq!(cx.windows().len(), windows);
    rig.open(cx, "@a/one#main");
    rig.see(cx, "the page on the island", |frame, _| frame.contains("inside main"));
    rig.close(cx);
}

#[gpui::test]
fn a_reminder_opens_a_page_beside_without_the_island_and_never_a_hidden_one_first(cx: &mut TestAppContext) {
    let points = [point("island.page/v2", "first", ""), point("island.page/v2", "main", "")];
    let mut rig = Rig::with(cx, drawing, &[("@a/one", &points), ("@a/two", &[point("island.page/v2", "main", "")])], |_| {});
    rig.ready(cx);
    let mut layout = PageLayout { hidden: vec!["@a/one#first".into()], ..PageLayout::default() };
    layout.docks.insert("@a/one#main".into(), Dock::Right);
    let bridge = rig.bridge.clone();
    let taste = IslandSettings { layout: layout.clone(), ..IslandSettings::default() };
    rig.island.update(cx, |island, _, cx| island.set_settings(taste, cx)).expect("the island is there");
    cx.update(|cx| {
        bridge.set_tray_layout(layout, cx);
        bridge.set_wings(on(), cx);
    });
    let sides = bridge.wing_sides();
    rig.island.update(cx, |island, _, cx| island.set_sides(sides, cx)).expect("the island is there");
    cx.run_until_parked();
    let windows = cx.windows().len();

    assert!(!has_beside(&rig, cx, "@a/two"), "its page is on the island");
    assert!(!has_beside(&rig, cx, "@a/nobody"));
    assert_eq!(cx.windows().len(), windows);
    let wanted = Rc::new(std::cell::Cell::new(false));
    let counted = wanted.clone();
    bridge.on_wanted(move || counted.set(true));
    rig.island.update(cx, |island, window, cx| {
        island.show(false, window, cx);
        island.toast_pressed("@a/one", "notice", None, window, cx);
    }).expect("the island is there");
    rig.see(cx, "the page being drawn beside", |_, world| world.heard("@a/one", SHOWN) == 1);
    assert_eq!(cx.windows().len(), windows + 1);
    assert!(!wanted.get());
    assert!(rig.island.read_with(cx, |island, _| island.is_hidden() && !island.is_open()).expect("the island is there"));
    rig.close(cx);
}
