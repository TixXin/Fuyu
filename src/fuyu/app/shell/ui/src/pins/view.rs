use app_kit::{Radius, Size, Theme, Tone, stage};
use gpui::{
    BoxShadow, Context, DispatchPhase, Div, InteractiveElement, IntoElement, MouseButton,
    MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement, Pixels, Render, Role, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img, point,
    prelude::FluentBuilder, px,
};

use super::Pin;
use crate::letters::lettered;

const EDGE: f32 = 0.55;

struct Spot {
    left: Pixels,
    top: Pixels,
    width: Pixels,
    height: Pixels,
}

impl Spot {
    fn lay<E: Styled>(&self, made: E) -> E {
        made.absolute()
            .left(self.left)
            .top(self.top)
            .w(self.width)
            .h(self.height)
    }
}

impl Pin {
    fn spot(&self, area: app_shell_native::Pixels, window: &Window) -> Spot {
        let (frame, per) = (self.frame(), self.per(window));
        let part = |value: i32| px(value as f32 / per);
        Spot {
            left: part(area.left - frame.left),
            top: part(area.top - frame.top),
            width: part(area.width()),
            height: part(area.height()),
        }
    }

    fn picture(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let corner = self.folded.then(|| theme.radius(Radius::Large));
        let fit = if self.folded {
            ObjectFit::Cover
        } else {
            ObjectFit::Fill
        };
        let spot = self.spot(self.shown(), window);
        spot.lay(div())
            .id("picture")
            .role(Role::Image)
            .aria_label(self.name.clone())
            .opacity(self.opacity)
            .shadow(vec![BoxShadow {
                color: theme.colors.shadow,
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(8.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .when_some(corner, |made, corner| made.rounded(corner))
            .children(self.texture.clone().map(|texture| {
                img(texture)
                    .size_full()
                    .object_fit(fit)
                    .when_some(corner, |made, corner| made.rounded(corner))
            }))
            .child(
                div()
                    .absolute()
                    .top(px(-1.0))
                    .left(px(-1.0))
                    .right(px(-1.0))
                    .bottom(px(-1.0))
                    .border_1()
                    .border_color(theme.tone(Tone::Accent).opacity(EDGE))
                    .when_some(corner, |made, corner| made.rounded(corner)),
            )
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::ask_menu))
            .on_scroll(cx.listener(Self::wheel))
    }

    fn line(&self, theme: &Theme, window: &Window) -> Option<Div> {
        let (text, _) = self.said.as_ref()?;
        let spot = self.spot(self.shown(), window);
        let bubble = lettered(theme)
            .max_w_full()
            .truncate()
            .px(theme.space(Size::M))
            .py(theme.space(Size::Xs))
            .rounded(theme.radius(Radius::Small))
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line_strong)
            .child(text.clone());
        Some(
            spot.lay(div())
                .flex()
                .items_end()
                .justify_center()
                .p(theme.space(Size::Xs))
                .child(
                    div()
                        .id("said")
                        .role(Role::Status)
                        .aria_label(text.clone())
                        .max_w_full()
                        .child(bubble),
                ),
        )
    }
}

fn followed(cx: &mut Context<Pin>) -> impl IntoElement {
    let (moving, ending) = (cx.weak_entity(), cx.weak_entity());
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    drop(moving.update(cx, |pin, cx| pin.drag_on(event, window, cx)));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    drop(ending.update(cx, |pin, cx| pin.release(window, cx)));
                }
            });
        },
    )
    .absolute()
    .size_full()
}

impl Render for Pin {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.watch_backing(window, cx);
        let theme = Theme::of(cx);
        let inking = self.inking();
        let picture = inking.is_none().then(|| self.picture(&theme, window, cx));
        let marking = inking.map(|view| {
            let inside = app_shell_native::Pixels {
                left: self.frame().left + self.margin(),
                top: self.frame().top + self.margin(),
                right: self.frame().right - self.margin(),
                bottom: self.frame().bottom - self.margin(),
            };
            self.spot(inside, window).lay(div()).child(view)
        });
        let sheet = div()
            .size_full()
            .relative()
            .children(picture)
            .children(marking)
            .children(self.line(&theme, window))
            .child(self.menu.clone());
        div()
            .size_full()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::back_out))
            .on_key_down(cx.listener(Self::key))
            .child(stage(theme, sheet))
            .child(followed(cx))
    }
}
