use std::sync::Arc;

use app_kit::Theme;
use gpui::{
    App, AppContext, Bounds, Task, TitlebarOptions, Window, WindowBounds, WindowHandle,
    WindowOptions, point, px, size,
};

use super::{SettingsWindow, Target};
use crate::{
    Source, Word,
    place::{Area, LEAST, Place, fit},
};

const LIGHTS_AT: (f32, f32) = (14.0, 13.0);

pub struct OpenSettings {
    pub source: Arc<dyn Source>,
    pub target: Target,
}

fn screens(cx: &App) -> Vec<Area> {
    let first = cx.primary_display().map(|display| display.id());
    let mut displays = cx.displays();
    displays.sort_by_key(|display| Some(display.id()) != first);
    displays
        .iter()
        .map(|display| {
            let bounds = display.visible_bounds();
            Area {
                x: bounds.origin.x.into(),
                y: bounds.origin.y.into(),
                width: bounds.size.width.into(),
                height: bounds.size.height.into(),
            }
        })
        .collect()
}

fn now(window: &Window) -> Place {
    let shown = window.window_bounds();
    let bounds = shown.get_bounds();
    Place {
        x: bounds.origin.x.into(),
        y: bounds.origin.y.into(),
        width: bounds.size.width.into(),
        height: bounds.size.height.into(),
        maximized: !matches!(shown, WindowBounds::Windowed(_)),
    }
}

pub fn open(
    settings: OpenSettings,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<SettingsWindow>>> {
    let OpenSettings { source, target } = settings;
    let place = fit(source.place(), &screens(cx));
    let bounds = Bounds::new(
        point(px(place.x), px(place.y)),
        size(px(place.width), px(place.height)),
    );
    let options = WindowOptions {
        window_bounds: Some(if place.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }),
        titlebar: Some(TitlebarOptions {
            title: Some(Word::Settings.shared(Theme::of(cx).lang)),
            appears_transparent: true,
            traffic_light_position: Some(point(px(LIGHTS_AT.0), px(LIGHTS_AT.1))),
        }),
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        ..WindowOptions::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            let kept = Arc::clone(&source);
            cx.observe_window_bounds(window, move |this: &mut SettingsWindow, window, _| {
                this.place = Some(now(window));
            })
            .detach();
            let left = Arc::clone(&source);
            cx.on_release(move |this, _| this.keep_place(kept.as_ref()))
                .detach();
            cx.on_app_quit(move |this, _| {
                this.keep_place(left.as_ref());
                async {}
            })
            .detach();
            SettingsWindow::new(source, target, window, cx)
        })
    })
}
