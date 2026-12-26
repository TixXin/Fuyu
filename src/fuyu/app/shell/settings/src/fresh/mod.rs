mod pages;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{
    Ground, Size, Theme,
    side_nav::{NavState, SideNav},
    side_shell::{SideShell, Sides, SidesChanged},
    stage,
    strip::{Strip, StripSlot},
    text::Text,
    unit,
};
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowOptions, div, point, px, size,
};
use serde::{Deserialize, Serialize};

use crate::{Card, CloseWindow, MinimizeWindow, Source, Word, ZoomWindow};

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

pub struct OpenFresh {
    pub source: Arc<dyn Source>,
    pub kept: Preferences,
}

pub struct FreshSettings {
    source: Arc<dyn Source>,
    kept: Preferences,
    cards: Vec<Card>,
    nav: Entity<NavState>,
    reading: Task<()>,
    ground: Ground,
    sides: Entity<Sides>,
    saving: Task<()>,
    handle: FocusHandle,
    _moved: Subscription,
}

impl FreshSettings {
    fn new(opened: OpenFresh, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let OpenFresh { source, kept } = opened;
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
        let mut made = Self {
            source,
            cards: Vec::new(),
            nav: cx.new(|cx| NavState::new(pages::HOME, cx)),
            reading: Task::ready(()),
            ground: ground
                .and_then(|id| Ground::find(&id))
                .unwrap_or_default(),
            kept,
            sides,
            saving: Task::ready(()),
            handle,
            _moved: moved,
        };
        made.reload(cx);
        made
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let source = Arc::clone(&self.source);
        self.reading = cx.spawn(async move |this, cx| {
            let facts = cx.background_spawn(async move { source.facts() }).await;
            let _ = this.update(cx, |this, cx| {
                this.cards = facts.cards;
                cx.notify();
            });
        });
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
        let sections = pages::sections(&self.cards, theme.lang);
        let about = pages::about(theme.lang);
        let title = pages::title(self.nav.read(cx).picked(), &self.cards, theme.lang);
        let nav = self.nav.clone();
        let shell = SideShell::new(&self.sides, self.ground)
            .strip(strip)
            .sidebar(Word::Pages.shared(theme.lang), move |on_right, _, _| {
                let mut made = SideNav::new(("nav", usize::from(on_right)), &nav).mirrored(on_right);
                for section in &sections {
                    made = made.section(section.clone());
                }
                made.foot(about.clone())
            })
            .sheet(
                div()
                    .px(unit(28.0))
                    .py(unit(24.0))
                    .child(Text::plain("title", title).size(Size::Xl).bold(true)),
            );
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
    opened: OpenFresh,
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
        cx.new(|cx| FreshSettings::new(opened, window, cx))
    })
}
