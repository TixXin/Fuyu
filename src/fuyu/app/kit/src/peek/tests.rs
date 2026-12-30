use std::{rc::Rc, time::Duration};

use gpui::{Modifiers, ParentElement, Role, Styled, Task, TestAppContext, VisualTestContext, div, point, px};

use super::*;
use crate::testing::{Log, Seen, show};

const ON: gpui::Point<Pixels> = point(px(40.0), px(20.0));
const AWAY: gpui::Point<Pixels> = point(px(340.0), px(390.0));

fn shot(width: u32, height: u32) -> Shot {
    Shot { key: format!("{width}x{height}").into(), name: format!("shot {width}").into(), width, height }
}

fn picture() -> Decoded {
    let frame = crate::image::Frame { width: 4, height: 2, bgra: vec![255; 32], delay: Duration::ZERO };
    Decoded { width: 4, height: 2, frames: vec![frame] }
}

fn opened(cx: &mut TestAppContext, answers: bool) -> (Log<usize>, &mut VisualTestContext) {
    let log = Log::default();
    let asked = log.clone();
    let cx = show(cx, move |_, _| {
        let asked = asked.clone();
        let load: LoadShot = Rc::new(move |at, _, _| {
            asked.add(at);
            Task::ready(answers.then(picture))
        });
        div().w_full().child(Peek::new("one", "Pictures", vec![shot(640, 320), shot(320, 320)], load, div().h(px(40.0)).w_full()))
    });
    (log, cx)
}

#[test]
fn what_is_shown_never_outgrows_its_room() {
    for ratios in [&[1.6][..], &[1.6, 1.6], &[0.4, 3.0, 1.0]] {
        for (wide, tall) in [(420.0, 2000.0), (420.0, 260.0), (200.0, 180.0)] {
            let made = sizes(ratios, wide, tall, 8.0);
            if made.is_empty() {
                continue;
            }
            let row = made.iter().skip(1).map(|size| size.1).fold(0.0, f32::max);
            let gap = if made.len() > 1 { 8.0 } else { 0.0 };
            assert!(made[0].1 + row + gap <= tall + 0.5, "{ratios:?} {wide} {tall}");
            assert!(made.iter().all(|size| size.0 <= wide));
        }
    }
    assert!(sizes(&[1.0], 420.0, 60.0, 8.0).is_empty());
}

#[gpui::test]
fn pictures_are_asked_for_only_after_a_rest_and_again_after_leaving(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, true);
    cx.simulate_mouse_move(ON, None, Modifiers::default());
    assert!(log.take().is_empty());
    cx.wait(300);
    cx.wait(33);
    assert_eq!(log.take(), [0, 1]);
    assert!(cx.node(Role::Image, "shot 640").is_some() && cx.node(Role::Image, "shot 320").is_some());
    cx.simulate_mouse_move(AWAY, None, Modifiers::default());
    cx.wait(33);
    assert!(cx.node(Role::Image, "shot 640").is_none());
    cx.simulate_mouse_move(ON, None, Modifiers::default());
    cx.wait(300);
    cx.wait(33);
    assert_eq!(log.take(), [0, 1]);
}

#[gpui::test]
fn what_does_not_come_shows_nothing(cx: &mut TestAppContext) {
    let (log, cx) = opened(cx, false);
    cx.simulate_mouse_move(ON, None, Modifiers::default());
    cx.wait(300);
    cx.wait(33);
    assert_eq!(log.take(), [0, 1]);
    assert!(cx.node(Role::Tooltip, "Pictures").is_none());
}

#[gpui::test]
fn the_keyboard_opens_it_and_escape_or_a_press_puts_it_away(cx: &mut TestAppContext) {
    let (log, cx) = focusable(cx);
    cx.keys("tab");
    cx.wait(300);
    cx.wait(33);
    assert_eq!(log.take(), [0]);
    assert!(cx.node(Role::Image, "shot 640").is_some());
    cx.keys("escape");
    cx.wait(33);
    assert!(cx.node(Role::Image, "shot 640").is_none());
    cx.simulate_mouse_move(ON, None, Modifiers::default());
    cx.wait(300);
    cx.wait(33);
    assert!(cx.node(Role::Image, "shot 640").is_some());
    cx.simulate_click(ON, Modifiers::default());
    cx.wait(300);
    cx.wait(33);
    assert!(cx.node(Role::Image, "shot 640").is_none());
}

fn focusable(cx: &mut TestAppContext) -> (Log<usize>, &mut VisualTestContext) {
    let log = Log::default();
    let asked = log.clone();
    let cx = show(cx, move |_, _| {
        let asked = asked.clone();
        let load: LoadShot = Rc::new(move |at, _, _| {
            asked.add(at);
            Task::ready(Some(picture()))
        });
        let button = crate::button::Button::new("go", "Go");
        div().w_full().child(Peek::new("one", "Pictures", vec![shot(640, 320)], load, div().h(px(40.0)).w_full().child(button)))
    });
    (log, cx)
}
