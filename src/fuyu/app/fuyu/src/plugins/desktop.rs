#[cfg(any(target_os = "macos", test))]
mod mac;
mod menu;
mod save;

use std::{
    rc::{Rc, Weak},
    sync::Arc,
};

use app_shell_core::desktop::settings::Saved;
use app_shell_settings::{Source, widget_target::Place as WidgetPlace};
use app_shell_ui::{
    board::{Piece, WidgetKind},
    desktop::{Desktop, DesktopDeed, DesktopHost, Eyes},
};
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, Entity, IntoElement, ParentElement, Styled, Window, div};

use super::{
    bridge::{At, Bridge},
    faces::{Place, on_desktop},
};

const FIRST: [&str; 2] = ["todos", "today"];

pub(super) struct Desk {
    desktop: Entity<Desktop>,
    write: save::Write,
    state: save::State,
    screens: Vec<(gpui::DisplayId, gpui::Bounds<gpui::Pixels>)>,
    #[cfg(target_os = "macos")]
    work: Option<mac::WorkAreas>,
}

fn screens(cx: &App) -> Vec<(gpui::DisplayId, gpui::Bounds<gpui::Pixels>)> {
    cx.displays().iter().map(|display| (display.id(), display.bounds())).collect()
}

struct Host(Weak<Bridge>);

impl DesktopHost for Host {
    fn widget(&self, piece: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        let inside = self.0.upgrade().and_then(|bridge| bridge.face_of(&on_desktop(&piece.id)));
        div().size_full().overflow_hidden().children(inside).into_any_element()
    }

    fn menu_guard(&self, desktop: gpui::EntityId, plugin: &str, widget: &str, listed: bool) -> Option<app_shell_ui::desktop::MenuGuard> {
        menu::guard(&self.0, desktop, plugin, widget, listed)
    }

    fn told(&self, deed: DesktopDeed, cx: &mut App) {
        if let Some(bridge) = self.0.upgrade() {
            bridge.desktop_told(deed, cx);
        }
    }
}

impl Bridge {
    #[allow(dead_code)]
    pub fn keeps_desktop(&self, eyes: Eyes, save: impl Fn(Saved) + 'static, cx: &mut App) {
        self.attach_desktop(eyes, save::Write::Callback(Rc::new(save)), cx);
    }

    pub fn keeps_desktop_from(&self, eyes: Eyes, source: Arc<dyn Source>, cx: &mut App) {
        self.attach_desktop(eyes, save::Write::Source(source), cx);
    }

    fn attach_desktop(&self, eyes: Eyes, write: save::Write, cx: &mut App) {
        let host = Rc::new(Host(self.me.clone()));
        #[cfg(target_os = "macos")]
        let (eyes, work) = {
            let me = self.me.clone();
            let look = move |cx: &mut App| {
                if let Some(desktop) = me.upgrade().and_then(|bridge| bridge.desktop()) {
                    desktop.update(cx, Desktop::look);
                }
            };
            mac::attach(eyes, app_shell_native::screens, look, cx)
        };
        let desktop = cx.new(|cx| Desktop::new(host, eyes, cx));
        *self.desktop.borrow_mut() = Some(Desk {
            desktop, write, state: save::State::default(), screens: screens(cx),
            #[cfg(target_os = "macos")]
            work,
        });
    }

    pub(super) fn desktop(&self) -> Option<Entity<Desktop>> {
        self.desktop.borrow().as_ref().map(|desk| desk.desktop.clone())
    }

    pub fn set_desktop(&self, saved: Saved, cx: &mut App) {
        let desktop = {
            let mut desk = self.desktop.borrow_mut();
            let Some(desk) = desk.as_mut() else { return };
            if !desk.state.receive(&saved) {
                return;
            }
            desk.desktop.clone()
        };
        self.show_desktop(&desktop, saved, cx);
        self.first_cards(cx);
    }

    fn show_desktop(&self, desktop: &Entity<Desktop>, saved: Saved, cx: &mut App) {
        let before = desktop.read(cx);
        if before.settings() == saved.settings && before.cards() == &saved.cards {
            return;
        }
        let mut redraw = Vec::new();
        for card in &saved.cards.items {
            let Some(old) = before.cards().get(&card.id) else { continue };
            if old.plugin == card.plugin && old.widget == card.widget
                && (old.revision != card.revision || old.settings != card.settings)
            {
                let mut at = At::new(&card.plugin, fuyu_api::Point::Widget, &card.widget);
                at.surface.instance = Some(on_desktop(&card.id).to_string());
                redraw.push(at);
            }
        }
        desktop.update(cx, |desktop, cx| desktop.set(saved.settings, saved.cards, cx));
        for at in redraw {
            self.redraw_widgets(&at, cx);
        }
    }

    fn first_cards(&self, cx: &mut App) {
        let Some(desktop) = self.desktop() else { return };
        desktop.update(cx, |desktop, cx| {
            if !desktop.settings().on || desktop.cards().made > 0 {
                return;
            }
            for (plugin, widget) in FIRST.iter().filter_map(|old| app_migrate::widgets::owner(old)) {
                if desktop.kinds().iter().any(|kind| kind.plugin == plugin && kind.widget == widget) {
                    desktop.add(plugin, widget, None, cx);
                }
            }
        });
    }

    pub(super) fn furnish_desktop(&self, kinds: &[WidgetKind], cx: &mut App) {
        if let Some(desktop) = self.desktop() {
            desktop.update(cx, |desktop, cx| desktop.set_kinds(kinds.to_vec(), cx));
            self.first_cards(cx);
        }
    }

    pub(super) fn desktop_window(&self, card: &str, cx: &App) -> Option<AnyWindowHandle> {
        self.desktop()?.read(cx).window_of(card)
    }

    pub fn desktop_looks(&self, cx: &mut App) {
        let (desktop, changed) = {
            let mut desk = self.desktop.borrow_mut();
            let Some(desk) = desk.as_mut() else { return };
            #[cfg(target_os = "macos")]
            if let Some(work) = &desk.work {
                work.refresh();
            }
            let now = screens(cx);
            let changed = desk.screens != now;
            desk.screens = now;
            (desk.desktop.clone(), changed)
        };
        if changed {
            self.screens_changed(cx);
        }
        desktop.update(cx, Desktop::look);
    }

    pub fn desktop_picked(&self, row: &str, cx: &mut App) -> bool {
        self.desktop().is_some_and(|desktop| desktop.update(cx, |desktop, cx| desktop.picked(row, cx)))
    }

    fn desktop_told(&self, deed: DesktopDeed, cx: &mut App) {
        let Some(desktop) = self.desktop() else { return };
        match deed {
            DesktopDeed::Changed(cards) => {
                self.keep_faces(Place::Desktop, |card| cards.get(card).is_some());
                self.save_desktop(&desktop, cx);
            }
            DesktopDeed::Set(_) => self.save_desktop(&desktop, cx),
            DesktopDeed::Showing(pieces) => {
                let ours = pieces.into_iter().map(|piece| Piece { id: on_desktop(&piece.id), ..piece });
                self.showing(Place::Desktop, ours.collect(), cx);
            }
            DesktopDeed::Retry { plugin } => self.retry(plugin.to_string(), cx),
            DesktopDeed::Settings { id } => self.widget_settings(WidgetPlace::Desktop, &id, cx),
        }
    }
}
