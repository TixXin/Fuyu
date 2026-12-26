use app_kernel::WindowAt;
use fuyu_api::Inbound;
use fuyu_view::{Node, column, text};
use gpui::TestAppContext;
use serde_json::json;

use crate::{
    asks::{Rig, point},
    fake,
};

const HIDDEN: &str = r#""visible":false"#;

fn drawing() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } | Inbound::Command { id, .. } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, .. } => {
                let tree: Node = column([text(surface.id.clone())]).into();
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn rig(cx: &mut TestAppContext, more: &str) -> Rig {
    let small = point("plugin-window/v1", "small", r#", window = "small""#);
    let popup = point("plugin-window/v1", "popup", r#", window = "popup""#);
    let page = point("island.page/v2", "main", "");
    let points = format!("points = [{small}, {popup}, {page}]");
    let command = format!(r#"commands = [{{ id = "open", title = {{ zh = "开", en = "Open" }}, view = "popup"{more} }}]"#);
    let setting = r#"settings = [{ key = "openIn", kind = "choice", title = { zh = "开在哪", en = "Open in" }, default = "popup", options = [{ value = "popup", zh = "弹窗", en = "Pop-up" }, { value = "small", zh = "小窗", en = "Window" }, { value = "main", zh = "岛", en = "Island" }] }]"#;
    let rig = Rig::said(cx, drawing, &[("@a/one", [points, command, setting.into()].join("\n"))], |_| {});
    rig.ready(cx);
    rig
}

fn windows(cx: &mut TestAppContext) -> usize {
    cx.run_until_parked();
    cx.windows().len()
}

#[gpui::test]
fn a_plugin_opens_its_window_and_closes_it_when_the_user_asked_for_it(cx: &mut TestAppContext) {
    let mut rig = rig(cx, "");
    let before = windows(cx);
    assert!(rig.world.kernel.open_window("@a/one", "small", None, false).is_err());
    rig.frame(cx);
    assert_eq!(windows(cx), before);
    rig.world.kernel.open_window("@a/one", "small", Some(WindowAt::Center), true).expect("it opens");
    rig.see(cx, "the window being drawn", |_, world| world.heard("@a/one", r#""small""#) > 0);
    assert_eq!(windows(cx), before + 1);
    rig.world.kernel.close_window("@a/one", "small").expect("it closes");
    rig.see(cx, "the plugin hearing that it closed", |_, world| world.heard("@a/one", HIDDEN) == 1);
    rig.close(cx);
}

#[gpui::test]
fn a_command_opens_the_view_the_user_chose(cx: &mut TestAppContext) {
    let setting = r#", view_setting = "openIn""#;
    let mut rig = rig(cx, setting);
    let kernel = rig.world.kernel.clone();
    assert_eq!(kernel.window_for("@a/one", "open").as_deref(), Some("popup"));
    kernel.set("@a/one", "openIn", Some(json!("small"))).expect("it is set");
    assert_eq!(kernel.window_for("@a/one", "open").as_deref(), Some("small"));
    kernel.set("@a/one", "openIn", Some(json!("main"))).expect("it is set");
    assert_eq!(kernel.window_for("@a/one", "open"), None);
    kernel.set("@a/one", "openIn", Some(json!("small"))).expect("it is set");
    rig.runtime.block_on(kernel.command("@a/one", "open", None)).expect("it runs");
    rig.see(cx, "the chosen window being drawn", |_, world| world.heard("@a/one", r#""small""#) > 0);
    rig.close(cx);
}

#[gpui::test]
fn the_frame_fits_below_the_bar_and_inside_the_padding(cx: &mut TestAppContext) {
    let mut rig = rig(cx, "");
    rig.world.kernel.open_window("@a/one", "small", Some(WindowAt::Center), true).unwrap();
    rig.see(cx, "the content measured", |_, world| {
        fake::lock(&world.fakes.heard).iter().any(|(_, text)| {
            matches!(serde_json::from_str(text), Ok(Inbound::Render { surface, .. }) if surface.id == "small")
        })
    });
    let popup = cx.windows().into_iter().find(|window| *window != rig.island.into()).unwrap();
    let mut window = gpui::VisualTestContext::from_window(popup, cx);
    window.simulate_resize(gpui::size(gpui::px(460.0), gpui::px(400.0)));
    window.run_until_parked();
    rig.see(cx, "the resized content below the bar", |_, world| {
        fake::lock(&world.fakes.heard).iter().any(|(_, text)| {
            let Ok(Inbound::Render { surface, frame, .. }) = serde_json::from_str(text) else { return false };
            surface.id == "small" && (400..460).contains(&frame.width) && (320..368).contains(&frame.height)
        })
    });
    rig.close(cx);
}
