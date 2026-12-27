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
                        let card = Hover::new()
                            .with_title("Song One".into())
                            .with_body("Artist".into())
                            .with_badge("NEW".into())
                            .with_buttons(vec![fuyu_view::button("Pause").on("PauseTrack"), fuyu_view::button("Skip").on("SkipTrack")])
                            .with_on(Action::new("OpenPlayer".into()));
                        out.said.push(Outbound::Put { surface, content: raw(&card).expect("hover") });
                    }
                    "edit-acted" => {
                        let card = Hover::new()
                            .with_title("Song Edited".into())
                            .with_body("Artist".into())
                            .with_badge("NEW".into())
                            .with_buttons(vec![fuyu_view::button("Pause").on("PauseTrack")])
                            .with_on(Action::new("OpenPlayer".into()));
                        out.said.push(Outbound::Put { surface, content: raw(&card).expect("hover") });
                    }
                    "put-page" => {
                        let card = Hover::new().with_title("Task Two".into()).with_body("Due soon".into());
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
    rig.world.kernel.act(plugin, Surface::new(Point::IslandPage, "main"), UserAct::new(Action::new(action.into())));
}

fn move_pointer(rig: &mut Rig, cx: &mut TestAppContext, x: f32, y: f32) {
    rig.window.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
    rig.frame(cx);
}

fn card(rig: &mut Rig, label: &str, body: &str) -> bool {
    rig.window.update(|window, _| {
        window.last_a11y_tree_update().is_some_and(|tree| tree.nodes.iter().any(|(_, node)| {
            node.role() == gpui::Role::Button
                && node.label() == Some(label)
                && node.description() == Some(body)
                && node.supports_action(gpui::accesskit::Action::Click)
        }))
    })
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

    let first = "@a/one：Song One NEW";
    let edited = "@a/one：Song Edited NEW";
    let second = "@a/two：Task Two";
    move_pointer(&mut rig, cx, 500.0, 10.0);
    rig.see_in(cx, "the first hover card visible", |_, rig| card(rig, first, "Artist") && seen(&rig.world, "@a/one", "card", true) == 1);

    rig.press(cx, "Pause");
    rig.see_in(cx, "the button action delivered without closing the card", |_, rig| rig.world.heard("@a/one", "PauseTrack") == 1 && card(rig, first, "Artist"));
    assert_eq!(rig.world.heard("@a/one", "OpenPlayer"), 0);
    assert_eq!(seen(&rig.world, "@a/one", "card", false), 0);

    send(&rig, "@a/one", "edit-acted");
    rig.see_in(cx, "the edited hover card", |frame, rig| card(rig, edited, "Artist") && !frame.contains("Skip"));

    rig.press(cx, edited);
    rig.see(cx, "the card action delivered and the card hidden", |frame, world| {
        world.heard("@a/one", "OpenPlayer") == 1 && !frame.contains("Song Edited") && !frame.contains("Artist") && seen(world, "@a/one", "card", false) == 1
    });

    send(&rig, "@a/one", "clear");
    rig.see(cx, "the first card cleared", |_, world| world.kernel.placed(Point::Hover).len() == 1);
    move_pointer(&mut rig, cx, 20.0, 680.0);
    move_pointer(&mut rig, cx, 500.0, 10.0);
    rig.see_in(cx, "the second plugin card shown", |_, rig| card(rig, second, "Due soon") && seen(&rig.world, "@a/two", "card", true) == 1);

    rig.press(cx, second);
    rig.see(cx, "the second plugin page opened when card on is empty", |frame, world| frame.contains("drawn:main") && seen(world, "@a/two", "card", false) == 1);
    let active = rig.island.update(cx, |island, _, _| island.active_page().cloned()).expect("the island");
    assert_eq!(active, Some("@a/two#main".into()));

    rig.fold(cx);
    move_pointer(&mut rig, cx, 20.0, 680.0);
    move_pointer(&mut rig, cx, 500.0, 10.0);
    rig.see_in(cx, "the second card back on hover", |_, rig| card(rig, second, "Due soon"));
    rig.runtime.block_on(rig.world.kernel.turn_off("@a/two", Why::User)).expect("turned off");
    rig.see(cx, "the stopped plugin card removed", |frame, _| !frame.contains("Task Two") && !frame.contains("Due soon"));
    rig.close(cx);
}
