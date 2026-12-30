use gpui::{TestAppContext, point, px, size};

use super::{*, grips::Edge};
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn the_picture_knows_how_much_room_it_has_and_the_dock_switches(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, cx| {
        let (drawn, picks, presses) = (given.clone(), given.clone(), given.clone());
        DeskCard::new("desk", "岛的样子", 300.0)
            .picture(Theme::of(cx), move |size, _, _| {
                drawn.add(format!("tall {}", f32::from(size.height)));
                div().into_any_element()
            })
            .spot(Bounds::new(point(px(40.0), px(0.0)), size(px(120.0), px(38.0))), "点一下展开", move |_, _| presses.add("press".to_owned()))
            .option("closed", "收起")
            .option("open", "展开")
            .picked("closed")
            .on_pick(move |id, _, _| picks.add(id.to_string()))
    });
    cx.redraw();
    assert!(log.take().contains(&"tall 300".to_owned()));
    cx.press(Role::Tab, "展开");
    assert!(log.take().contains(&"open".to_owned()));
    cx.press(Role::Button, "点一下展开");
    assert!(log.take().contains(&"press".to_owned()));
}

#[gpui::test]
fn the_picture_gets_its_new_room_without_another_reason_to_draw(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, cx| {
        let drawn = given.clone();
        DeskCard::new("desk", "岛的样子", 300.0).picture(Theme::of(cx), move |size, _, _| {
            drawn.add(format!("wide {}", f32::from(size.width)));
            div().into_any_element()
        })
    });
    cx.redraw();
    let before = log.take().last().cloned();
    cx.simulate_resize(size(px(420.0), px(500.0)));
    cx.run_until_parked();
    let after = log.take().last().cloned();
    assert_ne!(after, before);
    cx.redraw();
    assert_eq!(log.take().last().cloned(), after);
}

#[test]
fn a_side_moves_twice_as_far_because_the_picture_stays_in_the_middle() {
    let (from, to) = (point(px(100.0), px(50.0)), point(px(110.0), px(70.0)));
    assert_eq!(Edge::Right.pulled(from, to), Pull::By { wide: 20.0, tall: 0.0 });
    assert_eq!(Edge::Left.pulled(from, to), Pull::By { wide: -20.0, tall: 0.0 });
    assert_eq!(Edge::Bottom.pulled(from, to), Pull::By { wide: 0.0, tall: 20.0 });
}

#[gpui::test]
fn grips_ignore_modified_escape_and_cancel_on_plain_escape(cx: &mut TestAppContext) {
    let log = Log::default();
    let got = log.clone();
    let cx = show(cx, move |_, _| {
        let got = got.clone();
        DeskCard::new("desk", "岛", 240.0)
            .pulls(Bounds::new(point(px(60.0), px(20.0)), size(px(160.0), px(40.0))), move |pull, _, _| got.add(pull))
    });
    cx.redraw();
    let right = point(px(220.0), px(40.0));
    cx.simulate_mouse_down(right, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    cx.keys("ctrl-escape");
    cx.simulate_mouse_move(point(px(240.0), px(40.0)), gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.run_until_parked();
    cx.keys("escape");
    let events = log.take();
    assert_eq!(events.first(), Some(&Pull::Start));
    assert_eq!(events.last(), Some(&Pull::Cancel));
}

#[gpui::test]
fn the_dock_takes_plain_arrows_and_leaves_the_ones_with_alt(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let picks = given.clone();
        DeskCard::new("desk", "岛的样子", 300.0).option("closed", "收起").option("open", "展开").picked("closed").on_pick(move |id, _, _| picks.add(id.to_string()))
    });
    cx.keys("tab alt-right alt-left");
    assert!(log.take().is_empty());
    cx.keys("right");
    assert_eq!(log.take(), ["open"]);
}
