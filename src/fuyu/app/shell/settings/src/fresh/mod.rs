mod switch;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use app_kernel::Preferences;
use app_kit::{Glow, Ground, Theme, scope, stage, unit};
use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Task, TitlebarOptions, Window,
    WindowBounds, WindowControlArea, WindowHandle, WindowOptions, canvas, div, point,
    prelude::FluentBuilder, px, size,
};
use serde::Serialize;
use switch::{Side, Switch};

use crate::{CloseWindow, MinimizeWindow, Word, ZoomWindow};

const USUAL: (f32, f32) = (1120.0, 760.0);
const LEAST: (f32, f32) = (560.0, 420.0);
const LIGHTS_AT: (f32, f32) = (15.0, 14.0);
const TOP: f32 = 42.0;
const SIDE: f32 = 200.0;
const CARD: f32 = 14.0;
const GAP: f32 = 6.0;
const GROUND: &str = "settings-ground";
const SIDEBAR: &str = "settings-sidebar";

pub struct FreshSettings {
    kept: Preferences,
    ground: Ground,
    glow: Option<Glow>,
    switch: Switch,
    saving: Task<()>,
    handle: FocusHandle,
}

impl FreshSettings {
    fn new(kept: Preferences, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = cx.focus_handle();
        window.focus(&handle, cx);
        let ground = kept.get::<String>(GROUND).ok().flatten();
        let side = kept.get::<Side>(SIDEBAR).ok().flatten().unwrap_or_default();
        Self {
            ground: ground
                .and_then(|id| Ground::find(&id))
                .unwrap_or_default(),
            kept,
            glow: None,
            switch: Switch::new(side, cx),
            saving: Task::ready(()),
            handle,
        }
    }

    pub const fn ground(&self) -> Ground {
        self.ground
    }

    pub fn wear(&mut self, ground: Ground, cx: &mut Context<Self>) {
        if self.ground == ground {
            return;
        }
        self.ground = ground;
        self.keep(GROUND, ground.id(), cx);
        cx.notify();
    }

    fn keep(&mut self, part: &'static str, value: impl Serialize + Send + 'static, cx: &Context<Self>) {
        let kept = self.kept.clone();
        let before = std::mem::replace(&mut self.saving, Task::ready(()));
        self.saving = cx.background_spawn(async move {
            before.await;
            if let Err(error) = kept.set(part, &value) {
                log::warn!("{part} was not kept: {error}");
            }
        });
    }
}

fn top() -> impl IntoElement {
    div()
        .id("grip")
        .window_control_area(WindowControlArea::Drag)
        .when(cfg!(target_os = "macos"), |made| {
            made.on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
        })
        .flex_none()
        .w_full()
        .h(unit(TOP))
}

fn sidebar(on_right: bool, shown: f32, theme: &Theme) -> impl IntoElement {
    let inside = div()
        .id(("sidebar", usize::from(on_right)))
        .role(Role::Navigation)
        .aria_label(Word::Pages.shared(theme.lang))
        .absolute()
        .top_0()
        .bottom_0()
        .when(on_right, Styled::right_0)
        .when(!on_right, Styled::left_0)
        .w(unit(SIDE))
        .opacity(shown);
    div()
        .relative()
        .flex_none()
        .w(unit(SIDE * shown))
        .h_full()
        .overflow_hidden()
        .when(shown > 0.0, |made| made.child(inside))
}

fn sheet(theme: Rc<Theme>) -> impl IntoElement {
    let inside = div()
        .id("sheet")
        .role(Role::Main)
        .size_full()
        .rounded(unit(CARD))
        .bg(theme.colors.base)
        .shadow(vec![theme.sheet_rim()])
        .overflow_hidden();
    scope(theme, inside)
}

impl Render for FreshSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let one = f32::from(window.rem_size()) / 16.0;
        Glow::keep(&mut self.glow, self.ground, CARD * one, window, cx);
        let around = Theme::of(cx);
        let theme = Rc::new(around.on(self.ground));
        let inner = Rc::new(around.on_sheet(self.ground));
        let (on_left, on_right) = self.switch.shown(window, cx);
        let margin = |shown: f32| GAP * (1.0 - shown);
        let taken = move |shown: f32| SIDE * shown + margin(shown);
        let paint = self.glow.as_ref().map(Glow::paint);
        let glow = canvas(
            |_, _, _| {},
            move |whole, (), window, _| {
                let Some(paint) = paint else {
                    return;
                };
                let from = whole.origin + point(px(taken(on_left) * one), px(TOP * one));
                let to = whole.bottom_right() - point(px(taken(on_right) * one), px(GAP * one));
                paint(Bounds::from_corners(from, to), window);
            },
        );
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.base)
            .child(glow.absolute().inset_0())
            .child(top())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(sidebar(false, on_left, &theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pl(unit(margin(on_left)))
                            .pr(unit(margin(on_right)))
                            .pb(unit(GAP))
                            .child(sheet(inner)),
                    )
                    .child(sidebar(true, on_right, &theme)),
            )
            .child(self.draw_strip(&theme, window, cx));
        div()
            .id("fresh-settings")
            .track_focus(&self.handle)
            .size_full()
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .child(stage(theme, frame))
    }
}

pub fn open_fresh(
    kept: Preferences,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<FreshSettings>>> {
    let bounds = Bounds::centered(None, size(px(USUAL.0), px(USUAL.1)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(Word::Settings.shared(Theme::of(cx).lang)),
            appears_transparent: cfg!(target_os = "macos"),
            traffic_light_position: Some(point(px(LIGHTS_AT.0), px(LIGHTS_AT.1))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        ..WindowOptions::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| FreshSettings::new(kept, window, cx))
    })
}
