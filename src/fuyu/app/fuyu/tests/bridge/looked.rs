use app_kit::{Look, Spec, Theme, install};
use fuyu_api::{Inbound, Point};
use gpui::TestAppContext;
use serde_json::json;

use crate::{
    asks::{Rig, point},
    fake,
};

fn telling_the_look() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, frame }
            | Inbound::RenderWidget { id, surface, frame: fuyu_api::ViewFrame { area: frame, .. } } => {
                let look = if frame.dark { "dark" } else { "light" };
                let said = format!("drawn:{}:{look}", surface.id);
                let tree: fuyu_view::Node = if surface.point == Point::Header { fuyu_view::button(said).on("Pressed").into() } else { fuyu_view::text(said).into() };
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn wear(rig: &Rig, cx: &mut TestAppContext, look: Look) {
    cx.update(|cx| {
        install(Theme::new(&Spec { look, ..Spec::default() }), cx);
        rig.bridge.look_changed(cx);
    });
}

#[gpui::test]
fn what_is_on_screen_is_told_the_look_and_drawn_again_when_it_changes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("board.json");
    let owner = app_migrate::widgets::owner("levels").expect("a widget that moved over").0;
    let kept = json!({ "layout": { "items": [{ "id": "1", "plugin": owner, "widget": "levels", "size": "s" }], "made": 1 } });
    std::fs::write(&file, kept.to_string()).expect("written");
    let points = [point("island.page/v2", "main", ""), point("island.header/v2", "button", ""), point("widget/v2", "levels", r#", sizes = ["s"]"#)];
    let mut rig = Rig::with(cx, telling_the_look, &[(owner, &points)], |bridge| bridge.keeps_board(file, || None));
    wear(&rig, cx, Look::Light);
    rig.ready(cx);
    rig.open(cx, &format!("{owner}#main"));
    rig.see(cx, "the page and the header in the light", |frame, _| frame.contains("drawn:main:light") && frame.contains("drawn:button:light"));
    wear(&rig, cx, Look::Dark);
    rig.see(cx, "the page and the header in the dark", |frame, _| frame.contains("drawn:main:dark") && frame.contains("drawn:button:dark"));
    rig.open(cx, "fuyu#home");
    rig.see(cx, "the widget in the dark", |frame, _| frame.contains("drawn:levels:dark"));
    wear(&rig, cx, Look::Light);
    rig.see(cx, "the widget in the light", |frame, _| frame.contains("drawn:levels:light"));
    rig.close(cx);
}
