use app_kit::input::{EditorFocus, editor_focus};
use gpui::{
    AccessibleAction, ClickEvent, Context, Div, InteractiveElement, KeyboardButton, MouseButton,
    Stateful, StatefulInteractiveElement,
};

use crate::island::{Island, trail::{Drawn, Press, accessible_press}};

pub(super) fn button(
    item: Stateful<Div>,
    drawn: Drawn,
    cx: &Context<Island>,
) -> Stateful<Div> {
    let mouse = drawn.clone();
    let keyboard = drawn.clone();
    let accessible = accessible_press(cx.weak_entity(), drawn.clone());
    item.on_mouse_down(MouseButton::Left, cx.listener(move |island, event: &gpui::MouseDownEvent, window, cx| {
        island.hold_trail(&mouse, Press::Mouse, Some(event.position), window, cx);
    }))
    .capture_key_down(cx.listener(move |island, event: &gpui::KeyDownEvent, window, cx| {
        if event.is_held || event.keystroke.modifiers.modified() {
            return;
        }
        let press = match event.keystroke.key.as_str() {
            "enter" => Press::Enter,
            "space" => Press::Space,
            _ => return,
        };
        if matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control) {
            island.hold_trail(&keyboard, press, None, window, cx);
        }
    }))
    .on_click(cx.listener(move |island, click: &ClickEvent, window, cx| {
        cx.stop_propagation();
        let source = match click {
            ClickEvent::Mouse(mouse) if mouse.up.button == MouseButton::Left => Press::Mouse,
            ClickEvent::Keyboard(key) => match key.button {
                KeyboardButton::Enter => Press::Enter,
                KeyboardButton::Space => Press::Space,
            },
            _ => return,
        };
        island.release_trail(&drawn, source, click.mouse_position(), window, cx);
    }))
    .on_a11y_action(AccessibleAction::Click, accessible)
}
