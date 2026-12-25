use std::path::PathBuf;

use fuyu_api::Inbound;
use fuyu_view::{List, Node};
use gpui::{ExternalPaths, FileDropEvent, Pixels, Point, TestAppContext, point as spot, px};
use serde_json::json;

use crate::{
    asks::{Rig, point},
    fake,
};

const BAR: Point<Pixels> = spot(px(500.0), px(10.0));
const BELOW_THE_LIST: Point<Pixels> = spot(px(500.0), px(280.0));

fn taking() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, .. } => {
                let said = Node::from(fuyu_view::text(format!("drawn:{}", surface.id)));
                let more: Option<Node> = match surface.id.as_str() {
                    "shelf" => Some(List::of("files", []).name("the shelf").takes("Dropped").into()),
                    "note" => Some(fuyu_view::textarea("note", "the note").on_pictures("Pasted").into()),
                    _ => None,
                };
                let tree: Node = fuyu_view::column(std::iter::once(said).chain(more)).into();
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn rig(cx: &mut TestAppContext) -> Rig {
    let shelf = [point("island.page/v2", "shelf", ", takes_files = true")];
    let others = [point("island.page/v2", "note", ""), point("island.page/v2", "plain", "")];
    let rig = Rig::with(cx, taking, &[("@a/others", &others), ("@a/shelf", &shelf)], |_| {});
    rig.ready(cx);
    rig
}

fn drag(rig: &mut Rig, position: Point<Pixels>) {
    let paths = ExternalPaths([PathBuf::from("C:/one.png")].into_iter().collect());
    rig.window.simulate_event(FileDropEvent::Entered { position, paths });
}

fn drop_at(rig: &mut Rig, position: Point<Pixels>) {
    rig.window.simulate_event(FileDropEvent::Submit { position });
}

fn told(world: &fake::World) -> usize {
    world.heard("@a/shelf", r#""value":["C:/one.png"]"#)
}

fn settle(rig: &mut Rig, cx: &mut TestAppContext) -> String {
    for _ in 0..60 {
        rig.frame(cx);
    }
    rig.frame(cx)
}

#[gpui::test]
fn files_over_the_bar_open_the_page_named_in_the_manifest_and_its_list_gets_them_once(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    drag(&mut rig, BAR);
    rig.see(cx, "the shelf", |frame, _| frame.contains("drawn:shelf"));
    settle(&mut rig, cx);
    drop_at(&mut rig, BELOW_THE_LIST);
    rig.see(cx, "the drop", |_, world| told(world) > 0);
    settle(&mut rig, cx);
    assert_eq!(told(&rig.world), 1);
    rig.close(cx);
}

#[gpui::test]
fn files_dropped_before_the_page_is_drawn_are_kept_for_it(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    drag(&mut rig, BAR);
    drop_at(&mut rig, BAR);
    rig.see(cx, "the drop", |_, world| told(world) == 1);
    rig.close(cx);
}

#[gpui::test]
fn an_open_page_with_a_box_for_pictures_is_not_turned_away_from(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.open(cx, "@a/others#note");
    rig.see(cx, "the note", |frame, _| frame.contains("drawn:note"));
    settle(&mut rig, cx);
    drag(&mut rig, BELOW_THE_LIST);
    let frame = settle(&mut rig, cx);
    assert!(frame.contains("drawn:note") && !frame.contains("drawn:shelf"));
    drop_at(&mut rig, BELOW_THE_LIST);

    rig.open(cx, "@a/others#plain");
    rig.see(cx, "the plain page", |frame, _| frame.contains("drawn:plain"));
    settle(&mut rig, cx);
    drag(&mut rig, BELOW_THE_LIST);
    rig.see(cx, "the shelf", |frame, _| frame.contains("drawn:shelf"));
    assert_eq!(told(&rig.world), 0);
    rig.close(cx);
}

#[gpui::test]
fn files_dropped_on_the_list_itself_are_told_once_and_the_island_lets_go(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.open(cx, "@a/shelf#shelf");
    rig.see(cx, "the shelf", |frame, _| frame.contains("drawn:shelf"));
    settle(&mut rig, cx);
    let on_the_list = rig.middle_of("the shelf");
    drag(&mut rig, on_the_list);
    drop_at(&mut rig, on_the_list);
    rig.see(cx, "the drop", |_, world| told(world) > 0);
    settle(&mut rig, cx);
    assert_eq!(told(&rig.world), 1);
    drag(&mut rig, on_the_list);
    drop_at(&mut rig, on_the_list);
    rig.see(cx, "the second drop", |_, world| told(world) == 2);
    rig.close(cx);
}
