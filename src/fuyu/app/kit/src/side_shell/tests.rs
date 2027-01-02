use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext, Modifiers, MouseButton, MouseExitEvent, Pixels, Point, TestAppContext, VisualTestContext, size};

use super::*;
use crate::{button::Button, testing::{Log, Seen, show}};

#[gpui::test]
fn the_sidebar_hides_and_a_hidden_one_opens_on_the_side_it_moves_to(cx: &mut TestAppContext) {
    let log = Log::default();
    let heard = log.clone();
    let sides = cx.update(|cx| {
        let sides = cx.new(|cx| Sides::new(true, false, cx));
        cx.subscribe(&sides, move |_, now: &SidesChanged, _| heard.add((now.open, now.on_right))).detach();
        sides
    });
    let given = sides.clone();
    let drawn = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&drawn);
    let cx = show(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        SideShell::new(&given, Ground::SoftDark).sidebar("页面", move |on_right, _, _| {
            seen.borrow_mut().push(on_right);
            div()
        })
    });
    cx.simulate_resize(size(px(980.0), px(420.0)));
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Button, "收起侧栏").is_expanded(), Some(true));
    cx.press(Role::Button, "收起侧栏");
    cx.wait(1000);
    assert_eq!(cx.need(Role::Button, "展开侧栏").is_expanded(), Some(false));
    drawn.borrow_mut().clear();
    cx.update(|_, cx| sides.update(cx, |sides, cx| sides.put(true, cx)));
    cx.wait(1000);
    cx.redraw();
    assert_eq!(drawn.borrow().iter().find(|on_right| !**on_right), None);
    assert!(!drawn.borrow().is_empty());
    assert_eq!(log.take(), [(false, false), (true, true)]);
}

#[gpui::test]
fn a_shortcut_in_the_sidebar_works_once_while_it_changes_sides(cx: &mut TestAppContext) {
    let log = Log::default();
    let heard = log.clone();
    let painted = Log::default();
    let painting = painted.clone();
    let sides = cx.update(|cx| cx.new(|cx| Sides::new(true, false, cx)));
    let given = sides.clone();
    let cx = show(cx, move |_, _| {
        let heard = heard.clone();
        let painting = painting.clone();
        SideShell::new(&given, Ground::SoftDark).sidebar("页面", move |on_right, _, _| {
            painting.add(on_right);
            let heard = heard.clone();
            Button::undo("undo", "撤销", "Ctrl+Z").on_press(move |_, _| heard.add(on_right))
        })
    });
    cx.simulate_resize(size(px(980.0), px(420.0)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    for on_right in [true, false] {
        cx.update(|_, cx| sides.update(cx, |sides, cx| sides.put(on_right, cx)));
        cx.wait(40);
        painted.take();
        cx.redraw();
        let drawn = painted.take();
        assert!(drawn.contains(&false) && drawn.contains(&true), "{drawn:?}");
        cx.keys("secondary-z");
        assert_eq!(log.take(), [on_right]);
        cx.wait(1000);
    }
}

fn embedded(cx: &mut TestAppContext, open: bool) -> (Log<(bool, bool)>, &mut VisualTestContext) {
    let log = Log::default();
    let heard = log.clone();
    let sides = cx.update(|cx| {
        let sides = cx.new(|cx| Sides::new(open, false, cx));
        cx.subscribe(&sides, move |_, now: &SidesChanged, _| heard.add((now.open, now.on_right))).detach();
        sides
    });
    let cx = show(cx, move |_, _| {
        div().absolute().left(px(48.0)).top(px(32.0)).w(px(380.0)).h(px(260.0)).child(SideShell::new(&sides, Ground::SoftLight))
    });
    cx.simulate_resize(size(px(980.0), px(420.0)));
    cx.update(|window, _| window.activate_window());
    (log, cx)
}

fn button_center(cx: &mut VisualTestContext, name: &str) -> Point<Pixels> {
    let bounds = cx.need(Role::Button, name).bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = |from, to| px((f64::midpoint(from, to) / scale) as f32);
    point(middle(bounds.x0, bounds.x1), middle(bounds.y0, bounds.y1))
}

#[gpui::test]
fn a_drop_uses_the_shell_center_and_only_saves_on_release(cx: &mut TestAppContext) {
    let (log, cx) = embedded(cx, false);
    let start = button_center(cx, "展开侧栏");
    let left = MouseButton::Left;
    let none = Modifiers::none();
    cx.simulate_mouse_down(start, left, none);
    cx.simulate_mouse_move(start + point(px(2.0), px(1.0)), left, none);
    cx.wait(400);
    for x in [392.0, 237.0, 239.0, 236.0] {
        cx.simulate_mouse_move(point(px(x), px(140.0)), left, none);
    }
    assert!(log.take().is_empty());
    cx.simulate_mouse_up(point(px(236.0), px(140.0)), left, none);
    assert_eq!(log.take(), [(true, true)]);
    cx.wait(1000);
    let right = button_center(cx, "收起侧栏");
    assert!(right.x > px(238.0));
    cx.simulate_mouse_down(right, left, none);
    cx.wait(400);
    cx.simulate_mouse_move(start, left, none);
    cx.simulate_mouse_up(start, left, none);
    assert_eq!(log.take(), [(true, false)]);
    cx.wait(1000);
    cx.keys("left right");
    assert_eq!(log.take(), [(true, true)]);
    cx.wait(1000);
    cx.keys("space");
    assert_eq!(log.take(), [(false, true)]);
    cx.wait(1000);
    let right = button_center(cx, "展开侧栏");
    cx.simulate_mouse_down(right, MouseButton::Right, none);
    cx.simulate_mouse_up(right, MouseButton::Right, none);
    assert_eq!(log.take(), [(true, false)]);
}

#[gpui::test]
fn a_cancelled_hold_cannot_turn_into_a_click_or_a_late_drop(cx: &mut TestAppContext) {
    let (log, cx) = embedded(cx, true);
    let start = button_center(cx, "收起侧栏");
    let right = point(px(370.0), px(156.0));
    let left = MouseButton::Left;
    let none = Modifiers::none();
    let down = |cx: &mut VisualTestContext| cx.simulate_mouse_down(start, left, none);
    let drag = |cx: &mut VisualTestContext| {
        down(cx);
        cx.wait(400);
        cx.simulate_mouse_move(right, left, none);
    };
    down(cx);
    cx.wait(400);
    cx.simulate_mouse_up(start, left, none);
    down(cx);
    cx.simulate_mouse_move(right, left, none);
    cx.wait(400);
    cx.simulate_mouse_up(right, left, none);
    drag(cx);
    cx.simulate_mouse_move(start, left, none);
    cx.simulate_mouse_up(start, left, none);
    down(cx);
    cx.keys("escape");
    cx.simulate_mouse_up(start, left, none);
    drag(cx);
    cx.keys("escape");
    cx.simulate_mouse_up(right, left, none);
    drag(cx);
    cx.simulate_mouse_move(point(px(460.0), right.y), left, none);
    cx.simulate_mouse_up(right, left, none);
    drag(cx);
    cx.simulate_event(MouseExitEvent::default());
    cx.simulate_mouse_up(right, left, none);
    drag(cx);
    cx.update(|window, cx| window.blur(cx));
    cx.redraw();
    cx.simulate_mouse_up(right, left, none);
    assert!(log.take().is_empty());
    cx.simulate_click(start, none);
    assert_eq!(log.take(), [(false, false)]);
    drag(cx);
    cx.deactivate_window();
    cx.simulate_mouse_up(right, left, none);
    assert!(log.take().is_empty());
}

fn near(one: gpui::Hsla, other: gpui::Hsla) -> bool {
    let (one, other) = (gpui::Rgba::from(one), gpui::Rgba::from(other));
    [one.r - other.r, one.g - other.g, one.b - other.b, one.a - other.a].into_iter().all(|gap| gap.abs() < 0.01)
}

#[gpui::test]
fn turning_back_half_way_starts_from_the_colours_on_screen(cx: &mut TestAppContext) {
    let (theme, style) = (Theme::new(&crate::theme::Spec::default()), ShellStyle::default());
    let mut shift = Shift::new(Ground::SoftDark);
    cx.update(|cx| shift.turn(Ground::Light, &theme, style, cx));
    cx.executor().advance_clock(crate::theme::Motion::STANDARD.slide / 3);
    cx.update(|cx| {
        let colors = |shift: &Shift| shift.worn(&theme, style, shift.along.seen(cx)).map(|worn| (worn.colors.base, worn.colors.text));
        let (before, glow) = (colors(&shift), shift.glow(shift.along.seen(cx)));
        assert_ne!(before[0].0, theme.on(Ground::SoftDark).colors.base);
        assert_ne!(before[0].0, theme.on(Ground::Light).colors.base);
        shift.turn(Ground::SoftDark, &theme, style, cx);
        for ((base, text), (base_before, text_before)) in colors(&shift).into_iter().zip(before) {
            assert!(near(base, base_before) && near(text, text_before));
        }
        let now = shift.glow(shift.along.seen(cx));
        assert!(now.0 == glow.0 && (now.1 - glow.1).abs() < 0.01, "{now:?} {glow:?}");
    });
    cx.executor().advance_clock(crate::theme::Motion::STANDARD.slide);
    let [rested, _] = cx.update(|cx| shift.worn(&theme, style, shift.along.seen(cx)));
    assert_eq!(rested.colors, theme.on(Ground::SoftDark).colors);
}

#[test]
fn shell_style_clamps_and_sanitizes_font_scale() {
    let base = Theme::new(&crate::theme::Spec::default());
    let scaled = |font_scale| ShellStyle { font_scale: Some(font_scale), ..ShellStyle::default() }.apply(base.clone(), false).font_scale;
    assert_eq!(scaled(0.0), 0.85);
    assert_eq!(scaled(5.0), 1.25);
    assert_eq!(scaled(f32::NAN), 1.0);
    assert_eq!(scaled(f32::INFINITY), 1.0);
    assert_eq!(scaled(1.1), 1.1);
}
