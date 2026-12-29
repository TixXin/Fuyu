use gpui::{App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, StatefulInteractiveElement, Styled, Window, WindowControlArea, accesskit, div, prelude::FluentBuilder};

use crate::{icon::Icon, theme::{Size, Theme, Tone, unit}, words::Word};

const WIDE: f32 = 46.0;
const HIGH: f32 = 32.0;

#[derive(IntoElement)]
pub(super) struct Captions;

impl Captions {
    pub(super) const TAKEN: f32 = WIDE * 3.0;
}

fn act(area: WindowControlArea, window: &mut Window) {
    match area {
        WindowControlArea::Min => window.minimize_window(),
        WindowControlArea::Max => window.zoom_window(),
        WindowControlArea::Close => window.remove_window(),
        WindowControlArea::Drag => {}
    }
}

impl RenderOnce for Captions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let (resize, shape) = if window.is_maximized() { (Word::WindowRestore, "copy") } else { (Word::WindowMaximize, "square") };
        let buttons = [
            ("window-minimize", Word::WindowMinimize, "minus", WindowControlArea::Min),
            ("window-maximize", resize, shape, WindowControlArea::Max),
            ("window-close", Word::WindowClose, "x", WindowControlArea::Close),
        ];
        div().absolute().top_0().right_0().flex().children(buttons.map(|(id, word, icon, area)| {
            let is_close = area == WindowControlArea::Close;
            let (over, pressed) = if is_close { (colors.danger, colors.danger.opacity(0.85)) } else { (colors.hover, colors.press) };
            let glyph = || div().absolute().inset_0().flex().items_center().justify_center();
            div()
                .id(id)
                .group(id)
                .role(Role::Button)
                .aria_label(word.shared(theme.lang))
                .window_control_area(area)
                .on_a11y_action(accesskit::Action::Click, move |_, window, _| act(area, window))
                .occlude()
                .relative()
                .flex_none()
                .w(unit(WIDE))
                .h(unit(HIGH))
                .hover(move |style| style.bg(over))
                .active(move |style| style.bg(pressed))
                .child(glyph().when(is_close, |made| made.group_hover(id, |style| style.opacity(0.0))).child(Icon::new(icon).size(Size::S).paint(Tone::Plain)))
                .when(is_close, |made| {
                    made.child(glyph().opacity(0.0).group_hover(id, |style| style.opacity(1.0)).text_color(colors.on_danger).child(Icon::new(icon).size(Size::S)))
                })
        }))
    }
}
