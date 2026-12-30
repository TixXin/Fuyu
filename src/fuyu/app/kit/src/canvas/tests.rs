use super::*;
use crate::testing::{Log, Seen as _, show};
use gpui::TestAppContext;

#[test]
fn coordinates_stay_in_the_original_system_when_scaled_and_dragged_outside() {
    let bounds = Bounds::new(point(px(20.0), px(5.0)), size(px(100.0), px(50.0)));
    assert_eq!(local(bounds, point(px(45.0), px(30.0)), (400.0, 200.0)), (100.0, 100.0));
    assert_eq!(local(bounds, point(px(-1.0), px(70.0)), (400.0, 200.0)), (0.0, 200.0));
    assert_eq!(travel((10.0, 20.0), (20.0, 0.0), 0.5), (15.0, 10.0));
}

#[gpui::test]
fn keys_can_click_and_drag_without_a_mouse(cx: &mut TestAppContext) {
    let got = Log::default();
    let log = got.clone();
    let cx = show(cx, move |_, _| {
        let log = log.clone();
        Canvas::new("sky", "日出", 200, 100, vec![]).on_point(move |p, _, _| log.add(p))
    });
    cx.need(Role::Button, "日出");
    cx.keys("tab right enter shift-down");
    assert_eq!(got.take(), [
        (Phase::Click, (101.0, 50.0)), (Phase::Start, (101.0, 50.0)),
        (Phase::Drag, (101.0, 51.0)), (Phase::End, (101.0, 51.0)),
    ]);
}

#[gpui::test]
fn releasing_outside_ends_a_drag_at_the_edge_without_an_extra_click(cx: &mut TestAppContext) {
    use gpui::Modifiers;
    let got = Log::default();
    let log = got.clone();
    let cx = show(cx, move |_, _| {
        let log = log.clone();
        Canvas::new("board", "画布", 600, 200, vec![]).on_point(move |p, _, _| log.add(p))
    });
    let bounds = cx.need(Role::Button, "画布").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((bounds.x0 + bounds.x1) / (scale * 2.0)) as f32), px(((bounds.y0 + bounds.y1) / (scale * 2.0)) as f32));
    let outside = point(px(-10.0), middle.y);
    cx.simulate_click(middle, Modifiers::default());
    cx.run_until_parked();
    let clicks = got.take();
    assert_eq!(clicks.len(), 1);
    let (phase, (x, y)) = clicks[0];
    assert_eq!(phase, Phase::Click);
    assert!((x - 300.0).abs() < 3.0 && (y - 100.0).abs() < 3.0);
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let drag = got.take();
    assert_eq!(drag.iter().map(|(phase, _)| *phase).collect::<Vec<_>>(), [Phase::Start, Phase::Drag, Phase::End]);
    assert_eq!(drag.last().map(|(_, (x, _))| *x), Some(0.0));
}

#[gpui::test]
fn escape_cancels_a_drag_without_sending_click(cx: &mut TestAppContext) {
    use gpui::Modifiers;
    let got = Log::default();
    let log = got.clone();
    let cx = show(cx, move |_, _| {
        let log = log.clone();
        Canvas::new("board", "画布", 600, 200, vec![]).on_point(move |p, _, _| log.add(p))
    });
    let bounds = cx.need(Role::Button, "画布").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((bounds.x0 + bounds.x1) / (scale * 2.0)) as f32), px(((bounds.y0 + bounds.y1) / (scale * 2.0)) as f32));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(point(middle.x + px(20.0), middle.y), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.keys("escape");
    cx.simulate_mouse_up(point(middle.x + px(20.0), middle.y), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let phases: Vec<_> = got.take().into_iter().map(|(phase, _)| phase).collect();
    assert_eq!(phases, [Phase::Start, Phase::Drag, Phase::Cancel]);
}

#[gpui::test]
fn a_canvas_that_goes_away_while_pressed_lets_go_of_its_handler(cx: &mut TestAppContext) {
    use gpui::Modifiers;
    use std::cell::Cell;
    let (held, there) = (Rc::new(()), Rc::new(Cell::new(true)));
    let (kept, shown) = (held.clone(), there.clone());
    let cx = show(cx, move |_, _| {
        div().children(shown.get().then(|| {
            let kept = kept.clone();
            Canvas::new("board", "画布", 600, 200, vec![]).on_point(move |_, _, _| drop(kept.clone()))
        }))
    });
    let bounds = cx.need(Role::Button, "画布").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((bounds.x0 + bounds.x1) / (scale * 2.0)) as f32), px(((bounds.y0 + bounds.y1) / (scale * 2.0)) as f32));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert!(Rc::strong_count(&held) > 2);
    there.set(false);
    cx.redraw();
    cx.redraw();
    assert_eq!(Rc::strong_count(&held), 2);
}

#[gpui::test]
fn enter_clicks_again_after_a_drag_cancelled_and_let_go_elsewhere(cx: &mut TestAppContext) {
    use gpui::Modifiers;
    let got = Log::default();
    let log = got.clone();
    let cx = show(cx, move |_, _| {
        let log = log.clone();
        Canvas::new("board", "画布", 600, 200, vec![]).on_point(move |p, _, _| log.add(p))
    });
    let bounds = cx.need(Role::Button, "画布").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((bounds.x0 + bounds.x1) / (scale * 2.0)) as f32), px(((bounds.y0 + bounds.y1) / (scale * 2.0)) as f32));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(point(middle.x + px(20.0), middle.y), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.keys("escape");
    cx.simulate_mouse_up(point(px(-10.0), middle.y), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    got.take();
    cx.keys("enter");
    assert_eq!(got.take().iter().map(|(phase, _)| *phase).collect::<Vec<_>>(), [Phase::Click]);
}
