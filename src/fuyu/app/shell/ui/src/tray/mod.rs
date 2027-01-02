mod draw;
mod menu;
mod parts;
mod retry;
mod selection;
mod state;
mod walk;
pub mod words;

#[cfg(test)]
mod tests;

use std::{cell::Cell, rc::Rc, time::Duration, time::Instant};

use app_shell_core::{
    place::Rect,
    popup::Anchor,
    tray::{
        Asker, Click, Deed, Display, KEPT_MS, System, TraySettings, clicked, display_for,
        island_step, mac_icon_in_points, place_card,
    },
};
use app_shell_native::{Pixels, cursor, screens_with_backing};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, IntoElement, SharedString, Size,
    Task, WeakEntity, Window, div, size,
};

pub use menu::menu_rows;
pub use state::{Card, Choice, Feature, Page, Switch, TrayState};
use walk::Walk;
use words::Word;

use crate::{
    NotBack,
    popup::{Fitted, Looked, Popup, PopupDeed, PopupHost, PopupSpec, Stays},
};

const WIDTH: f32 = 344.0;
const FIRST_HEIGHT: f32 = 480.0;
const ROOM_PADDING: f32 = 40.0;
pub const CARD_ROOM: (u32, u32) = (
    (WIDTH - draw::FRAME - ROOM_PADDING) as u32,
    parts::TALLEST_CARD as u32,
);
const SYSTEM: System = if cfg!(target_os = "macos") {
    System::Mac
} else {
    System::Windows
};

pub trait TrayHost {
    fn deed(&self, deed: Deed, cx: &mut App);

    fn card(&self, _plugin: &str, _window: &mut Window, _cx: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn cards_seen(&self, _plugins: &[SharedString], _cx: &mut App) {}

    fn menu_wanted(&self, _cx: &mut App) {}

    fn can_draw(&self) -> bool {
        true
    }
}

#[derive(Clone, Debug, Default)]
struct Sight {
    pointer: (i32, i32),
    displays: Vec<(Display, f64)>,
}

type Sights = Rc<dyn Fn() -> Sight>;
type Target = Rc<Cell<(Option<Rect>, (i32, i32))>>;

fn sight() -> Sight {
    let rect = |area: Pixels| Rect::new(area.left, area.top, area.width(), area.height());
    let mut screens = screens_with_backing();
    screens.sort_by_key(|(screen, _)| !screen.primary);
    let display = |(screen, backing): (app_shell_native::Screen, f64)| {
        (
            Display {
                area: rect(screen.area),
                work: rect(screen.work),
                scale: f64::from(screen.scale),
            },
            backing,
        )
    };
    Sight {
        pointer: cursor().map_or((0, 0), |at| (at.x, at.y)),
        displays: screens.into_iter().map(display).collect(),
    }
}

fn target_icon(system: System, icon: Pixels, seen: &Sight) -> Option<Rect> {
    let told = Rect::new(icon.left, icon.top, icon.width(), icon.height());
    match system {
        System::Windows => Some(told),
        System::Mac => mac_icon_in_points(told, seen.pointer, &seen.displays),
    }
}

pub struct TrayCard {
    host: Rc<dyn TrayHost>,
    state: TrayState,
    retries: retry::Retries,
    settings: TraySettings,
    popup: Entity<Popup>,
    window: Rc<Cell<Option<AnyWindowHandle>>>,
    sights: Sights,
    target: Target,
    closed_at: Option<Instant>,
    walk: Walk,
    seen: Vec<SharedString>,
    selection: selection::Selection,
}

struct DrawnCard {
    card: Card,
    body: Option<AnyElement>,
    retry: Option<retry::Button>,
}

struct Inside {
    card: WeakEntity<TrayCard>,
    window: Rc<Cell<Option<AnyWindowHandle>>>,
}

impl PopupHost for Inside {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.window.set(Some(window.window_handle()));
        let asked = self.card.read_with(cx, |card, _| {
            let cards = card.state.shown_cards(&card.settings)
                .into_iter()
                .map(|shown| DrawnCard {
                    retry: card.retries.button(&shown),
                    card: shown,
                    body: None,
                })
                .collect::<Vec<_>>();
            (Rc::clone(&card.host), cards)
        });
        let Ok((host, mut cards)) = asked else {
            return div().into_any_element();
        };
        for shown in &mut cards {
            if shown.card.standing == crate::Standing::Ready {
                shown.body = Some(host.card(&shown.card.plugin, window, cx));
            }
        }
        let made = self.card.update(cx, |card, cx| card.draw(cards, cx));
        made.unwrap_or_else(|_| div().into_any_element())
    }

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App) {
        let PopupDeed::Seen(on) = deed else { return };
        if on {
            self.window.set(Some(window.window_handle()));
        } else {
            self.window.set(None);
        }
        drop(self.card.update(cx, |card, cx| {
            card.selection.presented = on.then(|| window.window_handle());
            if on {
                card.walk.begin(window, cx);
            } else {
                card.closed_at = Some(cx.background_executor().now());
                card.retries.closed();
            }
            card.tell_seen(cx);
            card.tell_selection(cx);
        }));
    }
}

impl TrayCard {
    pub fn new(host: Rc<dyn TrayHost>, cx: &mut Context<Self>) -> Self {
        Self::build(host, Rc::new(sight), None, cx)
    }

    pub fn headless(
        host: Rc<dyn TrayHost>,
        displays: Vec<Display>,
        pointer: (i32, i32),
        cx: &mut Context<Self>,
    ) -> Self {
        let displays: Vec<_> = displays
            .into_iter()
            .map(|display| {
                let scale = display.scale;
                (display, scale)
            })
            .collect();
        let sights = Rc::new(move || Sight {
            pointer,
            displays: displays.clone(),
        });
        Self::build(host, sights, Some(Rc::new(Looked::default)), cx)
    }

    fn build(
        host: Rc<dyn TrayHost>,
        sights: Sights,
        eyes: Option<Rc<dyn Fn() -> Looked>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let target = Target::default();
        let window = Rc::default();
        let (card, seen, aim) = (cx.weak_entity(), Rc::clone(&sights), Rc::clone(&target));
        let fitted = Fitted {
            place: Rc::new(move |size| {
                let (icon, pointer) = aim.get();
                let displays: Vec<_> = seen().displays.into_iter().map(|(one, _)| one).collect();
                let display = display_for(&displays, icon, pointer)?;
                Some(place_card(SYSTEM, icon, pointer, &display, size))
            }),
            failed: Rc::new(move |cx| drop(card.update(cx, |card, cx| card.want_menu(cx)))),
        };
        let spec = PopupSpec {
            stays: Stays::default(),
            name: Word::Card.shared(app_kit::Theme::of(cx).lang),
            size: size(WIDTH, FIRST_HEIGHT),
            anchor: Anchor::Pointer,
            pinned: None,
            keep: Some(Duration::from_secs_f64(KEPT_MS / 1000.0)),
        };
        let inside = Rc::new(Inside {
            card: cx.weak_entity(),
            window: Rc::clone(&window),
        });
        let popup = cx.new(|cx| match eyes {
            Some(eyes) => Popup::seeing(eyes, spec, inside, cx).fitted(fitted, false),
            None => Popup::new(spec, inside, cx).fitted(fitted, true),
        });
        Self {
            host,
            state: TrayState::default(),
            retries: retry::Retries::default(),
            settings: TraySettings::default(),
            popup,
            window,
            sights,
            target,
            closed_at: None,
            walk: Walk::new(cx),
            seen: Vec::new(),
            selection: selection::Selection::default(),
        }
    }

    pub fn state(&self) -> &TrayState {
        &self.state
    }

    pub fn update_state(&mut self, change: impl FnOnce(&mut TrayState), cx: &mut Context<Self>) {
        let mut state = self.state.clone();
        change(&mut state);
        self.set_state(state, cx);
    }

    pub fn set_state(&mut self, state: TrayState, cx: &mut Context<Self>) {
        if self.state.cards != state.cards {
            self.retries.retain(&state);
            self.retries.show(&state, &self.settings);
        }
        self.replace_state(state, false, cx);
    }

    fn replace_state(&mut self, state: TrayState, retries_changed: bool, cx: &mut Context<Self>) {
        if self.state != state {
            self.state = state;
            self.tell_seen(cx);
        } else if !retries_changed {
            return;
        }
        self.refresh(cx);
    }

    pub fn set_settings(&mut self, settings: TraySettings, cx: &mut Context<Self>) {
        let settings = settings.cleaned();
        if self.settings != settings {
            let changed = self.settings.cards != settings.cards;
            self.retries.show(&self.state, &settings);
            self.settings = settings;
            self.tell_seen(cx);
            if changed {
                self.tell_selection(cx);
            }
            self.refresh(cx);
        }
    }

    fn refresh(&self, cx: &mut Context<Self>) {
        cx.notify();
        if let Some(window) = self.window.get().filter(|_| self.is_open(cx)) {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.refresh())));
        }
    }

    pub fn is_open(&self, cx: &App) -> bool {
        self.popup.read(cx).is_open()
    }

    pub fn clicked(&mut self, icon: Pixels, cx: &mut Context<Self>) {
        let seen = (self.sights)();
        let now = cx.background_executor().now();
        let closed_for = self.closed_at.map(|at| now.duration_since(at));
        let closed_for = closed_for.map(|gone| gone.as_secs_f64() * 1000.0);
        let can_draw = self.host.can_draw() && !seen.displays.is_empty();
        match clicked(self.is_open(cx), closed_for, can_draw) {
            Click::Open => {
                let icon = target_icon(SYSTEM, icon, &seen);
                self.target.set((icon, seen.pointer));
                self.popup.update(cx, |popup, cx| popup.open(cx));
            }
            Click::Close => self.close(cx),
            Click::Menu => self.want_menu(cx),
            Click::Nothing => {}
        }
    }

    pub fn hand_back(&mut self, cx: &mut Context<Self>) -> Task<Result<(), NotBack>> {
        self.popup.update(cx, |popup, cx| {
            if popup.is_open() && popup.in_front() {
                popup.leave(cx)
            } else {
                Task::ready(Ok(()))
            }
        })
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.popup.update(cx, |popup, cx| popup.close(cx));
    }

    pub fn warm(&mut self, cx: &mut Context<Self>) {
        self.popup.update(cx, |popup, cx| popup.warm(cx));
    }

    pub fn size(&self, cx: &App) -> Size<f32> {
        self.popup.read(cx).size()
    }

    fn want_menu(&self, cx: &mut Context<Self>) {
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| host.menu_wanted(cx));
    }

    fn tell_seen(&mut self, cx: &mut Context<Self>) {
        let mut seen = Vec::new();
        if self.is_open(cx) {
            let shown = self.state.shown_cards(&self.settings).into_iter();
            seen.extend(shown.map(|card| card.plugin));
        }
        if self.seen != seen {
            self.seen.clone_from(&seen);
            let host = Rc::clone(&self.host);
            cx.defer(move |cx| host.cards_seen(&seen, cx));
        }
    }

    fn press_island(&mut self, cx: &mut Context<Self>) {
        self.act(
            Deed::Island(island_step(self.state.island, Asker::Card)),
            cx,
        );
    }

    fn act(&mut self, deed: Deed, cx: &mut Context<Self>) {
        let host = Rc::clone(&self.host);
        if deed.keeps_card() {
            self.state.expect(&deed);
            self.refresh(cx);
            cx.defer(move |cx| host.deed(deed, cx));
            return;
        }
        let gone = self.popup.update(cx, |popup, cx| popup.leave(cx));
        if deed.needs_clear_screen() {
            cx.spawn(async move |_, cx| {
                _ = gone.await;
                cx.update(|cx| host.deed(deed, cx));
            })
            .detach();
        } else {
            gone.detach();
            cx.defer(move |cx| host.deed(deed, cx));
        }
    }
}
