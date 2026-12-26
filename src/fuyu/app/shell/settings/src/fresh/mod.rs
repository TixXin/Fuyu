#[cfg(test)]
mod tests;

use app_kernel::Preferences;
use app_kit::{
    Ground, Theme,
    side_shell::{SideShell, Sides, SidesChanged},
    stage,
    strip::{Strip, StripSlot},
};
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowOptions, div, point, px, size,
};
use serde::{Deserialize, Serialize};

use crate::{CloseWindow, MinimizeWindow, Word, ZoomWindow};

const USUAL: (f32, f32) = (1120.0, 760.0);
const LEAST: (f32, f32) = (560.0, 420.0);
const GROUND: &str = "settings-ground";
const SIDEBAR: &str = "settings-sidebar";

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Side {
    open: bool,
    on_right: bool,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            open: true,
            on_right: false,
        }
    }
}

pub struct FreshSettings {
    kept: Preferences,
    ground: Ground,
    sides: Entity<Sides>,
    saving: Task<()>,
    handle: FocusHandle,
    _moved: Subscription,
}

impl FreshSettings {
    fn new(kept: Preferences, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = cx.focus_handle();
        window.focus(&handle, cx);
        let ground = kept.get::<String>(GROUND).ok().flatten();
        let side = kept.get::<Side>(SIDEBAR).ok().flatten().unwrap_or_default();
        let sides = cx.new(|cx| Sides::new(side.open, side.on_right, cx));
        let moved = cx.subscribe(&sides, |this, _, now: &SidesChanged, cx| {
            let side = Side {
                open: now.open,
                on_right: now.on_right,
            };
            this.keep(SIDEBAR, side, cx);
        });
        Self {
            ground: ground
                .and_then(|id| Ground::find(&id))
                .unwrap_or_default(),
            kept,
            sides,
            saving: Task::ready(()),
            handle,
            _moved: moved,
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

    fn keep(
        &mut self,
        part: &'static str,
        value: impl Serialize + Send + 'static,
        cx: &Context<Self>,
    ) {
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

impl Render for FreshSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let strip = Strip::new()
            .left(StripSlot)
            .left(StripSlot)
            .left(StripSlot)
            .right(StripSlot)
            .right(StripSlot);
        let shell = SideShell::new(&self.sides, self.ground)
            .strip(strip)
            .sidebar(Word::Pages.shared(theme.lang), |_, _, _| div());
        div()
            .id("fresh-settings")
            .track_focus(&self.handle)
            .size_full()
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .child(stage(theme, shell))
    }
}

pub fn open_fresh(
    kept: Preferences,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<FreshSettings>>> {
    let bounds = Bounds::centered(None, size(px(USUAL.0), px(USUAL.1)), cx);
    let (x, y) = Strip::LIGHTS_AT;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(Word::Settings.shared(Theme::of(cx).lang)),
            appears_transparent: cfg!(target_os = "macos"),
            traffic_light_position: Some(point(px(x), px(y))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        ..WindowOptions::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| FreshSettings::new(kept, window, cx))
    })
}
