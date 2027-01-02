use std::rc::Rc;

use gpui::{AnyElement, App, ClipboardItem, FocusHandle, Global, InteractiveElement, IntoElement, KeyBinding, ParentElement, RenderOnce, Styled, Window, actions, div, prelude::FluentBuilder};
use gpui_base::{TextSelection, TextSelectionLayer, input::Copy};

use crate::{control::{frame, note_press, watch_pointer}, drag_out, popup::watch_bounds, shortcut, theme::{Area, Scope, Theme, scope}, toast};

actions!(kit, [NextField, PreviousField]);

const CONTEXT: &str = "Stage";
const COPY: &str = if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" };

struct Bound;

impl Global for Bound {}

fn bind(cx: &mut App) {
    if cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    gpui_base::init(cx);
    cx.bind_keys([
        KeyBinding::new("tab", NextField, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PreviousField, Some(CONTEXT)),
        KeyBinding::new("tab", NextField, Some("Stage > Input")),
        KeyBinding::new("shift-tab", PreviousField, Some("Stage > Input")),
        KeyBinding::new(COPY, Copy, Some(CONTEXT)),
    ]);
}

fn copy(_: &Copy, window: &mut Window, cx: &mut App) {
    let words = TextSelection::selected_text(window, cx);
    if words.trim().is_empty() {
        cx.propagate();
    } else {
        cx.write_to_clipboard(ClipboardItem::new_string(words));
    }
}

pub fn install(theme: Theme, cx: &mut App) {
    crate::control::init_clock(cx);
    bind(cx);
    shortcut::install(cx);
    theme.install(cx);
}

pub fn stage(theme: Rc<Theme>, child: impl IntoElement) -> Scope {
    scope(theme, Stage { child: child.into_any_element() })
}

#[derive(IntoElement)]
struct Stage {
    child: AnyElement,
}

impl RenderOnce for Stage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let held = window.use_keyed_state("stage", cx, |window, cx| {
            cx.observe_window_activation(window, |_, window, cx| shortcut::release_keys(window, cx)).detach();
            cx.on_focus_lost(window, |(floor, _): &mut (FocusHandle, Area), window, cx| {
                let back = window.focus_lost_restore_target(cx).unwrap_or_else(|| floor.clone());
                window.focus(&back, cx);
            })
            .detach();
            (cx.focus_handle(), Area::default())
        });
        let (floor, area) = held.read(cx).clone();
        let (theme, watched) = (Theme::of(cx), Rc::clone(&area));
        shortcut::floor(&floor, window, cx);
        if window.focused(cx).is_none() {
            let floor = floor.clone();
            window.defer(cx, move |window, cx| {
                if window.focused(cx).is_none() {
                    window.focus(&floor, cx);
                }
            });
        }
        let popups = crate::theme::popups(cx);
        frame(&theme)
            .key_context(CONTEXT)
            .track_focus(&floor)
            .size_full()
            .relative()
            .capture_any_mouse_down(|event, window, cx| note_press(window, event.position, cx))
            .capture_key_down(shortcut::key_down)
            .capture_key_up(|event, window, cx| shortcut::lifted(&event.keystroke, window, cx))
            .on_key_down(move |event, window, cx| {
                if !popups.as_ref().is_some_and(|stack| stack.is_open()) {
                    shortcut::cancel_confirmation(event, window, cx);
                }
            })
            .on_action(|_: &NextField, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousField, window, cx| window.focus_prev(cx))
            .when(TextSelection::has_selection(window, cx), |made| made.on_action(copy))
            .child(div().absolute().size_full().child(TextSelectionLayer))
            .child(watch_bounds(move |bounds, _| watched.set(bounds)))
            .child(drag_out::watch())
            .child(watch_pointer())
            .child(scope(Rc::clone(&theme), self.child).inside(area))
            .children(toast::over(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, MouseButton, Pixels, Point, Role, TestAppContext, VisualTestContext, point, px};

    use crate::{code::Code, testing::{Seen, show}, text::Text};

    fn may_copy(cx: &mut VisualTestContext) -> bool {
        cx.redraw();
        cx.update(|window, cx| window.is_action_available(&Copy, cx))
    }

    fn edges(role: Role, label: &str, cx: &mut VisualTestContext) -> (Point<Pixels>, Point<Pixels>) {
        let bounds = cx.need(role, label).bounds().expect("a drawn node has bounds");
        let scale = cx.update(|window, _| f64::from(window.scale_factor()));
        let middle = px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32);
        (point(px((bounds.x0 / scale) as f32 + 1.0), middle), point(px((bounds.x1 / scale) as f32 - 1.0), middle))
    }

    fn drag((from, to): (Point<Pixels>, Point<Pixels>), cx: &mut VisualTestContext) {
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }

    fn in_the_clipboard(cx: &mut VisualTestContext) -> Option<String> {
        cx.update(|_, cx| cx.read_from_clipboard()).and_then(|item| item.text())
    }

    #[gpui::test]
    fn chosen_words_of_a_text_or_of_code_can_be_copied_from_the_menu_and_by_key(cx: &mut TestAppContext) {
        let cx = show(cx, |_, _| {
            div().size_full().flex().flex_col().gap(px(20.0)).child(Text::plain("text", "some words").selectable(true)).child(Code::new("code", "  let a = 1")).child(div().h(px(60.0))).into_any_element()
        });
        cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("before".into())));
        assert!(!may_copy(cx), "there is nothing to copy yet");
        cx.keys(COPY);
        assert_eq!(in_the_clipboard(cx).as_deref(), Some("before"));

        let text = edges(Role::Label, "some words", cx);
        drag(text, cx);
        assert!(may_copy(cx));
        cx.dispatch_action(Copy);
        assert_eq!(in_the_clipboard(cx).as_deref(), Some("some words"));

        let (from, to) = edges(Role::Code, "  let a = 1", cx);
        drag((from + point(px(14.0), px(0.0)), to - point(px(60.0), px(0.0))), cx);
        assert!(may_copy(cx));
        cx.keys(COPY);
        assert!(in_the_clipboard(cx).is_some_and(|copied| copied.ends_with("let a = 1") && !copied.contains("words")));

        cx.simulate_click(point(px(180.0), px(390.0)), Modifiers::default());
        assert!(!may_copy(cx), "nothing is chosen any more");
    }
}
