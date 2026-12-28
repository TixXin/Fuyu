use app_kit::{Paint, Theme, Tone, stage};
use app_shell_core::wing::WingEdge;
use gpui::{
    Context, DragMoveEvent, Entity, ExternalPaths, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, px, transparent_black,
};

use super::{SideWing, words::handle_name};

const DOT: f32 = 6.0;

pub struct Handle {
    wing: WeakEntity<SideWing>,
}

impl Handle {
    pub fn new(wing: &Entity<SideWing>, cx: &mut Context<Self>) -> Self {
        cx.observe(wing, |_, _, cx| cx.notify()).detach();
        Self {
            wing: wing.downgrade(),
        }
    }

    fn ask(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut SideWing, &mut Context<SideWing>),
    ) {
        drop(self.wing.update(cx, work));
    }
}

impl Render for Handle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let Some(wing) = self.wing.upgrade() else {
            return div().into_any_element();
        };
        let wing = wing.read(cx);
        let (edge, settings, held) = (wing.edge, &wing.settings, wing.grab.is_some());
        let (width, height) = (settings.handle_width as f32, settings.handle_height as f32);
        let faint = (settings.handle_opacity / 100.0) as f32;
        let mark = theme.paint(Paint::from(wing.mark().unwrap_or(Tone::Accent)));
        let dot = settings.handle_dot.then(|| {
            div()
                .size(px(DOT.min(width - 2.0)))
                .rounded_full()
                .bg(mark)
        });
        let round = px(width / 2.0);
        let over = theme.colors.edge_over;
        let focus = theme.colors.focus;
        let bar = div()
            .w(px(width))
            .h(px(height))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.colors.base)
            .border_1()
            .border_color(theme.colors.line_strong)
            .map(|bar| match edge {
                WingEdge::Left => bar.rounded_r(round),
                WingEdge::Right => bar.rounded_l(round),
            })
            .opacity(if held { 1.0 } else { faint })
            .group_hover("handle", move |bar| bar.opacity(1.0).border_color(over))
            .children(dot);
        let accessible = self.wing.clone();
        let handle = div()
            .id("side-handle")
            .group("handle")
            .role(Role::Button)
            .aria_label(handle_name(edge, theme.lang))
            .aria_expanded(false)
            .tab_index(0)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(focus))
            .size_full()
            .flex()
            .items_center()
            .when(edge == WingEdge::Right, |made| made.justify_end())
            .cursor_pointer()
            .on_hover(cx.listener(|handle, over: &bool, _, cx| {
                let over = *over;
                handle.ask(cx, |wing, cx| wing.pointer(over, cx));
            }))
            .on_click(cx.listener(|handle, click: &gpui::ClickEvent, _, cx| {
                if click.is_keyboard() {
                    cx.stop_propagation();
                    handle.ask(cx, SideWing::press);
                }
            }))
            .on_a11y_action(gpui::accesskit::Action::Click, move |_, _, cx| {
                drop(accessible.update(cx, SideWing::press));
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|handle, _, _, cx| handle.ask(cx, SideWing::grab)),
            )
            .on_mouse_move(cx.listener(|handle, _, _, cx| {
                handle.ask(cx, |wing, cx| {
                    wing.pointer(true, cx);
                    wing.drag(cx);
                });
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|handle, _, _, cx| handle.ask(cx, SideWing::let_go)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|handle, _, _, cx| handle.ask(cx, SideWing::let_go)),
            )
            .on_drag_move(
                cx.listener(|handle, _: &DragMoveEvent<ExternalPaths>, _, cx| {
                    handle.ask(cx, SideWing::files_over);
                }),
            )
            .child(bar);
        stage(theme, handle).into_any_element()
    }
}
