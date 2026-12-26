use std::rc::Rc;

use app_kernel::Preferences;
use app_kit::{Ground, Opt, Radius, Size, Theme, choice::Choice, scope, stage, unit};
use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Task, TitlebarOptions, Window, WindowBounds,
    WindowControlArea, WindowHandle, WindowOptions, div, point, px, size,
};

use crate::{CloseWindow, MinimizeWindow, Word, ZoomWindow};

const USUAL: (f32, f32) = (1120.0, 760.0);
const LEAST: (f32, f32) = (560.0, 420.0);
const LIGHTS_AT: (f32, f32) = (15.0, 14.0);
const TOP: f32 = 42.0;
const SIDE: f32 = 200.0;
const HAIR: f32 = 0.5;
const GROUND: &str = "settings-ground";

pub struct FreshSettings {
    kept: Preferences,
    ground: Ground,
    saving: Task<()>,
    handle: FocusHandle,
}

const fn named(ground: Ground) -> Word {
    match ground {
        Ground::Dark => Word::GroundDark,
        Ground::SoftDark => Word::GroundSoftDark,
        Ground::SoftLight => Word::GroundSoftLight,
        Ground::Light => Word::GroundLight,
    }
}

impl FreshSettings {
    fn new(kept: Preferences, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = cx.focus_handle();
        window.focus(&handle, cx);
        let ground = kept.get::<String>(GROUND).ok().flatten();
        Self {
            ground: ground
                .and_then(|id| Ground::find(&id))
                .unwrap_or_default(),
            kept,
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
        let (kept, before) = (self.kept.clone(), std::mem::replace(&mut self.saving, Task::ready(())));
        self.saving = cx.background_spawn(async move {
            before.await;
            if let Err(error) = kept.set(GROUND, &ground.id()) {
                log::warn!("the color of the settings window was not kept: {error}");
            }
        });
        cx.notify();
    }

    fn grounds(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let options = Ground::ALL.map(|ground| Opt::new(ground.id(), named(ground).shared(theme.lang)));
        Choice::new("ground", Word::Ground.shared(theme.lang), options)
            .picked([self.ground.id()])
            .on_pick(move |picked, _, cx| {
                let Some(ground) = picked.first().and_then(|id| Ground::find(id)) else {
                    return;
                };
                let _ = this.update(cx, |this, cx| this.wear(ground, cx));
            })
    }

    fn top(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_none()
            .w_full()
            .h(unit(TOP))
            .flex()
            .items_center()
            .child(
                div()
                    .id("grip")
                    .window_control_area(WindowControlArea::Drag)
                    .flex_1()
                    .h_full(),
            )
            .child(
                div()
                    .flex_none()
                    .pr(theme.space(Size::M))
                    .child(self.grounds(theme, cx)),
            )
    }
}

fn sidebar(theme: &Theme) -> impl IntoElement {
    div()
        .id("sidebar")
        .role(Role::Navigation)
        .aria_label(Word::Pages.shared(theme.lang))
        .flex_none()
        .w(unit(SIDE))
        .h_full()
}

fn sheet(theme: Rc<Theme>) -> impl IntoElement {
    let colors = theme.colors;
    let inside = div()
        .id("sheet")
        .role(Role::Main)
        .size_full()
        .rounded(theme.radius(Radius::Large))
        .border(px(HAIR))
        .border_color(colors.line)
        .bg(colors.base)
        .overflow_hidden();
    scope(theme, inside)
}

impl Render for FreshSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let around = Theme::of(cx);
        let theme = Rc::new(around.on(self.ground));
        let inner = Rc::new(around.on_sheet(self.ground));
        let gap = theme.space(Size::S);
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.base)
            .child(self.top(&theme, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(sidebar(&theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pr(gap)
                            .pb(gap)
                            .child(sheet(inner)),
                    ),
            );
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
        window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
        ..WindowOptions::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| FreshSettings::new(kept, window, cx))
    })
}
