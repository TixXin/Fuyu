use app_kit::{Theme, stage};
use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Task, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, div,
    point, px, size,
};

use crate::{CloseWindow, MinimizeWindow, Word, ZoomWindow};

const USUAL: (f32, f32) = (1120.0, 760.0);
const LEAST: (f32, f32) = (560.0, 420.0);
const LIGHTS_AT: (f32, f32) = (14.0, 13.0);

pub struct FreshSettings {
    handle: FocusHandle,
}

impl FreshSettings {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = cx.focus_handle();
        window.focus(&handle, cx);
        Self { handle }
    }
}

impl Render for FreshSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let base = theme.colors.base;
        div()
            .id("fresh-settings")
            .track_focus(&self.handle)
            .size_full()
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .child(stage(theme, div().size_full().bg(base)))
    }
}

pub fn open_fresh(cx: &mut App) -> Task<gpui::Result<WindowHandle<FreshSettings>>> {
    let bounds = Bounds::centered(None, size(px(USUAL.0), px(USUAL.1)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(Word::Settings.shared(Theme::of(cx).lang)),
            appears_transparent: cfg!(target_os = "macos"),
            traffic_light_position: Some(point(px(LIGHTS_AT.0), px(LIGHTS_AT.1))),
        }),
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        ..WindowOptions::default()
    };
    cx.open_window(options, |window, cx| cx.new(|cx| FreshSettings::new(window, cx)))
}
