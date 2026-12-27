use gpui::{TestAppContext, point, px, size};

use super::*;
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
