use gpui::TestAppContext;

use super::*;
use crate::{button::Button, testing::{Log, Seen, show}, toggle::Toggle};

fn seen(cx: &mut gpui::VisualTestContext, role: Role, name: &str) -> (f64, f64) {
    let bounds = cx.need(role, name).bounds().expect("it has a place");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    ((bounds.x1 - bounds.x0) / scale, (bounds.y1 - bounds.y0) / scale)
}

fn block() -> AnyElement {
    div().id("half").role(Role::Group).aria_label("一半").w(unit(300.0)).h(unit(100.0)).into_any_element()
}

#[gpui::test]
fn what_is_inside_shrinks_with_the_place(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div().w(px(300.0)).child(Preview::new("p", "预览", (600.0, 200.0), |_, _| block())));
    let near = |(wide, tall): (f64, f64), want: (f64, f64)| assert!((wide - want.0).abs() < 1.0 && (tall - want.1).abs() < 1.0, "{wide} {tall}");
    near(seen(cx, Role::Image, "预览"), (300.0, 100.0));
    near(seen(cx, Role::Group, "一半"), (150.0, 50.0));
}

#[gpui::test]
fn it_never_grows_past_its_own_size(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div().w(px(380.0)).child(Preview::new("p", "预览", (200.0, 100.0), |_, _| div().into_any_element()).most(0.5)));
    let (wide, tall) = seen(cx, Role::Image, "预览");
    assert!((wide - 100.0).abs() < 1.0 && (tall - 50.0).abs() < 1.0, "{wide} {tall}");
}

#[gpui::test]
fn nothing_inside_can_be_pressed_or_reached(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (inside, outside) = (given.clone(), given.clone());
        div()
            .w(px(300.0))
            .child(Preview::new("p", "预览", (300.0, 80.0), move |_, _| {
                let (press, turn) = (inside.clone(), inside.clone());
                div().child(Button::new("in", "里面").on_press(move |_, _| press.add("in"))).child(Toggle::new("t", "开关", false).on_change(move |_, _, _| turn.add("turn"))).into_any_element()
            }))
            .child(Button::new("out", "外面").on_press(move |_, _| outside.add("out")))
    });
    assert!(cx.node(Role::Button, "里面").is_none());
    assert!(cx.node(Role::Switch, "开关").is_none());
    cx.press(Role::Image, "预览");
    assert!(log.take().is_empty());
    cx.keys("tab enter");
    assert_eq!(log.take(), ["out"]);
}

#[gpui::test]
fn the_image_hides_even_a_custom_accessibility_subtree(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Preview::new("p", "预览", (300.0, 100.0), |_, _| block()));
    cx.redraw();
    cx.update(|window, _| {
        let nodes = &window.last_a11y_tree_update().unwrap().nodes;
        let (_, image) = nodes.iter().find(|(_, node)| node.label() == Some("预览")).unwrap();
        assert!(!image.is_hidden());
        let (half, _) = nodes.iter().find(|(_, node)| node.label() == Some("一半")).unwrap();
        assert!(nodes.iter().any(|(id, node)| image.children().contains(id) && node.is_hidden() && node.children().contains(half)));
    });
}

#[gpui::test]
fn a_preview_cannot_claim_a_real_shortcut_or_focus(cx: &mut TestAppContext) {
    use crate::input::{Input, InputSpec};
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (inside, outside) = (given.clone(), given.clone());
        div()
            .child(Preview::new("p", "预览", (300.0, 80.0), move |window, cx| {
                let press = inside.clone();
                let input = window.use_keyed_state("dummy", cx, |window, cx| Input::new(InputSpec { autofocus: true, ..InputSpec::default() }, window, cx));
                div().child(input).child(Button::new("in", "里面").shortcut("F5").on_press(move |_, _| press.add("in"))).into_any_element()
            }))
            .child(Button::new("out", "外面").shortcut("F5").repeats().on_press(move |_, _| outside.add("out")))
    });
    cx.keys("f5 tab enter");
    assert_eq!(log.take(), ["out", "out"]);
}
