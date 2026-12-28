use app_kit::{Radius, Theme, lively, unit};
use gpui::{
    App, BoxShadow, Div, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, Stateful, Styled, Window, div, prelude::FluentBuilder, px,
};

fn width(theme: &Theme) -> f32 {
    if theme.contrast { 3.0 } else { 2.0 }
}

pub(super) fn more(theme: &Theme) -> BoxShadow {
    BoxShadow::new(px(0.0), px(0.0), theme.colors.focus)
        .spread_radius(px(width(theme)))
        .inset()
}

#[derive(IntoElement)]
pub(super) struct Item {
    pub key: SharedString,
    pub button: Stateful<Div>,
    pub vertical: bool,
}

impl RenderOnce for Item {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = (ElementId::from(self.key), "bar-focus");
        let focus = window.use_keyed_state(key, cx, |_, cx| cx.focus_handle().tab_index(0));
        let live = lively(cx);
        let focus = focus.read(cx).clone().tab_stop(live);
        let visible = live && focus.is_focused(window) && window.last_input_was_keyboard();
        self.button.track_focus(&focus).when(visible, |button| {
            let theme = Theme::of(cx);
            let out = if self.vertical { unit(0.0) } else { unit(-4.0) };
            let radius = if self.vertical { Radius::Medium } else { Radius::Small };
            button.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(out)
                    .right(out)
                    .rounded(theme.radius(radius))
                    .border(unit(width(&theme)))
                    .border_color(theme.colors.focus),
            )
        })
    }
}
