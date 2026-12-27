use std::rc::Rc;

use gpui::{Task, TestAppContext};

use super::*;
use crate::{image::{Decoded, Frame as ImageFrame, serve_pictures}, testing::{Seen as _, show}};

fn frames() -> Vec<Frame> {
    vec![Frame { column: 1, row: 0, millis: 100 }, Frame { column: 0, row: 0, millis: 50 }]
}

#[test]
fn hidden_time_does_not_advance_the_action_and_reduced_motion_returns_to_the_first_frame() {
    let mut play = Playback { visible: true, ..Playback::default() };
    let steps = frames();
    assert_eq!(play.step(10, false, &steps), (0, Some(Duration::from_millis(100))));
    assert_eq!(play.step(120, false, &steps), (1, Some(Duration::from_millis(40))));
    play.visible = false;
    assert_eq!(play.step(120, false, &steps), (1, None));
    assert_eq!(play.step(5000, false, &steps), (1, None));
    play.visible = true;
    assert_eq!(play.step(5010, false, &steps), (1, Some(Duration::from_millis(40))));
    assert_eq!(play.step(5020, true, &steps), (0, None));
    assert!(fits(&steps[0], (32, 32), 64, 32));
    assert!(!fits(&steps[0], (32, 32), 63, 32));
}

fn serve(cx: &mut TestAppContext) {
    cx.update(|cx| serve_pictures(Rc::new(|_, _| {
        let frame = ImageFrame { width: 64, height: 32, bgra: vec![255; 64 * 32 * 4], delay: Duration::ZERO };
        Task::ready(Ok(Decoded { width: 64, height: 32, frames: vec![frame] }))
    }), 1 << 20, cx));
}

#[gpui::test]
fn the_keyboard_can_pause_and_resume_without_a_plugin_roundtrip(cx: &mut TestAppContext) {
    serve(cx);
    let cx = show(cx, |_, _| Sprite::new("dot", "灯", "light", (32, 32), "idle", frames()));
    cx.keys("tab enter");
    assert_eq!(cx.need(Role::Button, "灯").value(), Some("已暂停，按回车继续"));
    cx.keys("enter");
    assert_eq!(cx.need(Role::Button, "灯").value(), Some("播放中，按回车暂停"));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.need(Role::Image, "灯");
}

#[gpui::test]
fn a_clipped_sprite_schedules_no_more_redraws_and_resumes_in_view(cx: &mut TestAppContext) {
    use std::cell::Cell;
    serve(cx);
    let count = Rc::new(Cell::new(0usize));
    let visible = Rc::new(Cell::new(false));
    let (draws, in_view) = (count.clone(), visible.clone());
    let cx = show(cx, move |_, _| {
        draws.set(draws.get() + 1);
        div().h(px(44.0)).overflow_hidden()
            .child(div().h(px(if in_view.get() { 0.0 } else { 80.0 })))
            .child(Sprite::new("dot", "灯", "light", (32, 32), "idle", frames()))
    });
    cx.wait(200);
    let hidden = count.get();
    cx.wait(1000);
    assert_eq!(count.get(), hidden);
    visible.set(true);
    cx.redraw();
    let shown = count.get();
    cx.wait(120);
    assert!(count.get() > shown);
}
