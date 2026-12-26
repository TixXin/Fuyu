use app_kernel::Why;
use app_shell_core::{bar::peek::WhenEmpty, open::collapse::Trigger, settings::IslandSettings};
use fuyu_api::{Inbound, Outbound, Point, Surface, UserAct, raw};
use fuyu_view::{Action, Hover, Node};
use gpui::{Modifiers, TestAppContext, point, px};
use serde_json::json;

use crate::{
    asks::{Rig, point as manifest_point},
    fake,
    lined::seen,
};

fn hovering() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, .. } => {
                let tree: Node = fuyu_view::text(format!("drawn:{}", surface.id)).into();
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            Inbound::Act { act, .. } => {
                let surface = Surface::new(Point::Hover, "card");
                match act.action.0.as_str() {
                    "put-acted" => {
                        let card = Hover {
                            title: "Song One".into(),
                            body: "Artist".into(),
                            badge: "NEW".into(),
                            buttons: vec![fuyu_view::button("Pause").on("PauseTrack"), fuyu_view::button("Skip").on("SkipTrack")],
                            on: Action("OpenPlayer".into()),
                            ..Hover::default()
                        };
                        out.said.push(Outbound::Put { surface, content: raw(&card).expect("hover") });
                    }
                    "edit-acted" => {
                        let card = Hover {
                            title: "Song Edited".into(),
                            body: "Artist".into(),
                            badge: "NEW".into(),
                            buttons: vec![fuyu_view::button("Pause").on("PauseTrack")],
                            on: Action("OpenPlayer".into()),
                            ..Hover::default()
                        };
                        out.said.push(Outbound::Put { surface, content: raw(&card).expect("hover") });
                    }
                    "put-page" => {
                        let card = Hover { title: "Task Two".into(), body: "Due soon".into(), ..Hover::default() };
                        out.said.push(Outbound::Put { surface, content: raw(&card).expect("hover") });
                    }
                    "clear" => out.said.push(Outbound::Remove { surface }),
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    })
}

fn send(rig: &Rig, plugin: &str, action: &str) {
    rig.world.kernel.act(plugin, Surface::new(Point::IslandPage, "main"), UserAct { action: Action(action.into()), ..UserAct::default() });
}

fn move_pointer(rig: &mut Rig, cx: &mut TestAppContext, x: f32, y: f32) {
    rig.window.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
    rig.frame(cx);
}

#[gpui::test]
fn plugins_put_edit_and_clear_hover_cards_and_receive_visibility_and_presses(cx: &mut TestAppContext) {
    let points = [manifest_point("island.page/v2", "main", ""), manifest_point("island.hover/v2", "card", "")];
    let mut rig = Rig::with(cx, hovering, &[("@a/one", &points), ("@a/two", &points)], |_| {});
    let mut settings = IslandSettings { trigger: Trigger::Preview, ..IslandSettings::default() };
    settings.peek.rotates = false;
    settings.peek.empty = WhenEmpty::Hide;
    rig.island.update(cx, |island, _, cx| island.set_settings(settings, cx)).expect("the island");
    rig.ready(cx);
    move_pointer(&mut rig, cx, 20.0, 680.0);

    send(&rig, "@a/one", "put-acted");
    send(&rig, "@a/two", "put-page");
    rig.see(cx, "both hover cards placed", |_, world| world.kernel.placed(Point::Hover).len() == 2);
    rig.frame(cx);

    move_pointer(&mut rig, cx, 500.0, 10.0);
    rig.see(cx, "the first hover card visible", |frame, world| frame.contains("Song One NEW：Artist") && seen(world, "@a/one", "card", true) == 1);

    rig.press(cx, "Pause");
    rig.see(cx, "the button action delivered without closing the card", |frame, world| world.heard("@a/one", "PauseTrack") == 1 && frame.contains("Song One NEW：Artist"));
    assert_eq!(rig.world.heard("@a/one", "OpenPlayer"), 0);
    assert_eq!(seen(&rig.world, "@a/one", "card", false), 0);

    send(&rig, "@a/one", "edit-acted");
    rig.see(cx, "the edited hover card", |frame, _| frame.contains("Song Edited NEW：Artist") && !frame.contains("Skip"));

    rig.press(cx, "Song Edited NEW：Artist");
    rig.see(cx, "the card action delivered and the card hidden", |frame, world| world.heard("@a/one", "OpenPlayer") == 1 && !frame.contains("Song Edited NEW：Artist") && seen(world, "@a/one", "card", false) == 1);

    send(&rig, "@a/one", "clear");
    rig.see(cx, "the first card cleared", |_, world| world.kernel.placed(Point::Hover).len() == 1);
    move_pointer(&mut rig, cx, 20.0, 680.0);
    move_pointer(&mut rig, cx, 500.0, 10.0);
    rig.see(cx, "the second plugin card shown", |frame, world| frame.contains("Task Two：Due soon") && seen(world, "@a/two", "card", true) == 1);

    rig.press(cx, "Task Two：Due soon");
    rig.see(cx, "the second plugin page opened when card on is empty", |frame, world| frame.contains("drawn:main") && seen(world, "@a/two", "card", false) == 1);
    let active = rig.island.update(cx, |island, _, _| island.active_page().cloned()).expect("the island");
    assert_eq!(active, Some("@a/two#main".into()));

    rig.fold(cx);
    move_pointer(&mut rig, cx, 20.0, 680.0);
    move_pointer(&mut rig, cx, 500.0, 10.0);
    rig.see(cx, "the second card back on hover", |frame, _| frame.contains("Task Two：Due soon"));
    rig.runtime.block_on(rig.world.kernel.turn_off("@a/two", Why::User)).expect("turned off");
    rig.see(cx, "the stopped plugin card removed", |frame, _| !frame.contains("Task Two：Due soon"));
    rig.close(cx);
}
