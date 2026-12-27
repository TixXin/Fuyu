use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use app_shell_ui::{Host, TrailReply};
use fuyu_api::{Inbound, Outbound, Point, Surface, raw};
use fuyu_view::{Action, Line, Node, Span, Trail};
use gpui::TestAppContext;
use serde_json::{Value, json};

use crate::{
    asks::{Rig, point},
    fake,
};

pub fn furnishing() -> fake::Act {
    let pressed = Arc::new(AtomicUsize::new(0));
    Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Act { surface, .. } if surface.point == Point::Widget => {
                pressed.fetch_add(1, Ordering::SeqCst);
                out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
            }
            Inbound::Render { id, surface, frame } | Inbound::RenderWidget { id, surface, frame: fuyu_api::ViewFrame { area: frame, .. } } => {
                let tree: Node = if surface.point == Point::Widget {
                    fuyu_view::button(format!("drawn:{}:{}:{}", surface.id, frame.width, pressed.load(Ordering::SeqCst))).on("Pressed").into()
                } else {
                    let line = Line::new().with_spans(vec![Span::new("hello"), Span::new(" words")]).with_on(Action::new("LinePressed".into())).with_ttl_ms(600_000);
                    let trail = Trail::new().with_name("beside".into()).with_on(Action::new("TrailPressed".into()));
                    let put = |point, content: Value| Outbound::Put { surface: Surface::new(point, "words"), content: raw(&content).expect("content") };
                    out.said.push(put(Point::Line, serde_json::to_value(line).expect("a line")));
                    out.said.push(put(Point::Collapsed, serde_json::to_value(trail).expect("a trail")));
                    fuyu_view::text(format!("drawn:{}", surface.id)).into()
                };
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

pub fn seen(world: &fake::World, plugin: &str, id: &str, visible: bool) -> usize {
    world.heard(plugin, &format!(r#""id":"{id}"}},"visible":{visible}"#))
}

#[gpui::test]
fn a_line_is_drawn_pressed_and_closed_when_its_time_is_over(cx: &mut TestAppContext) {
    let points = [point("island.page/v2", "main", ""), point("island.line/v2", "words", ""), point("island.collapsed/v2", "words", "")];
    let mut rig = Rig::with(cx, furnishing, &[("@a/one", &points)], |_| {});
    rig.ready(cx);
    rig.open(cx, "@a/one#main");
    rig.see(cx, "the page", |frame, _| frame.contains("drawn:main"));
    rig.fold(cx);
    let label = "words：hello words";
    rig.see(cx, "the line on the bar", |frame, world| frame.contains(label) && seen(world, "@a/one", "words", true) == 1);
    rig.press(cx, label);
    rig.see(cx, "the press on the line", |_, world| world.heard("@a/one", "LinePressed") == 1);
    let item = rig.island.update(cx, |island, _, _| island.trail_target("@a/one#words")).expect("the island window is there").expect("the item is on the bar");
    assert_eq!(cx.update(|cx| rig.bridge.try_trail(&item, cx)), TrailReply::Accepted);
    rig.see(cx, "the press on the item of the same name", |_, world| world.heard("@a/one", "TrailPressed") == 1);
    assert_eq!(rig.world.heard("@a/one", "LinePressed"), 1);
    assert_eq!(rig.world.heard("@a/one", r#""why":"expired""#), 0);
    cx.executor().advance_clock(std::time::Duration::from_secs(700));
    rig.see(cx, "the plugin told that its line is over", |frame, world| world.heard("@a/one", r#""why":"expired""#) == 1 && !frame.contains(label));
    rig.close(cx);
}
