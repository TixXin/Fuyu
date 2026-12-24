use std::rc::Rc;

use gpui::{AnyElement, App, Global, InteractiveElement, IntoElement, KeyBinding, ParentElement, RenderOnce, Styled, Window, actions, div};
use gpui_base::TextSelectionLayer;

use crate::{control::frame, drag_out, popup::watch_bounds, shortcut, theme::{Area, Scope, Theme, scope}};

actions!(kit, [NextField, PreviousField]);

const CONTEXT: &str = "Stage";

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
    ]);
}

pub fn install(theme: Theme, cx: &mut App) {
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
        let (floor, area) = window.use_keyed_state("stage", cx, |_, cx| (cx.focus_handle(), Area::default())).read(cx).clone();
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
        frame(&theme)
            .key_context(CONTEXT)
            .track_focus(&floor)
            .size_full()
            .relative()
            .capture_key_up(|_, window, cx| shortcut::lifted(window, cx))
            .on_action(|_: &NextField, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousField, window, cx| window.focus_prev(cx))
            .child(div().absolute().size_full().child(TextSelectionLayer))
            .child(watch_bounds(move |bounds, _| watched.set(bounds)))
            .child(drag_out::watch())
            .child(scope(Rc::clone(&theme), self.child).inside(area))
    }
}
