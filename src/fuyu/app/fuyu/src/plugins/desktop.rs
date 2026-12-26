#[cfg(any(target_os = "macos", test))]
mod mac;

use std::rc::{Rc, Weak};

use app_shell_core::desktop::settings::Saved;
use app_shell_ui::{
    board::{Piece, WidgetKind},
    desktop::{Desktop, DesktopDeed, DesktopHost, Eyes},
};
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, Entity, IntoElement, ParentElement, Styled, Window, div};

use super::{
    bridge::Bridge,
    faces::{Place, on_desktop},
};

const FIRST: [&str; 2] = ["todos", "today"];

pub(super) struct Desk {
    desktop: Entity<Desktop>,
    save: Rc<dyn Fn(Saved)>,
    saving: Vec<Saved>,
    seen: Option<Saved>,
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

    fn told(&self, deed: DesktopDeed, cx: &mut App) {
        if let Some(bridge) = self.0.upgrade() {
            bridge.desktop_told(deed, cx);
        }
    }
}

impl Bridge {
    pub fn keeps_desktop(&self, eyes: Eyes, save: impl Fn(Saved) + 'static, cx: &mut App) {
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
            desktop, save: Rc::new(save), saving: Vec::new(), seen: None, screens: screens(cx),
            #[cfg(target_os = "macos")]
            work,
        });
    }

    pub(super) fn desktop(&self) -> Option<Entity<Desktop>> {
        self.desktop.borrow().as_ref().map(|desk| desk.desktop.clone())
    }

    pub fn set_desktop(&self, saved: Saved, cx: &mut App) {
        if self.is_echo(&saved) {
            return;
        }
        let Some(desktop) = self.desktop() else { return };
        desktop.update(cx, |desktop, cx| desktop.set(saved.settings, saved.cards, cx));
        self.first_cards(cx);
    }

    fn is_echo(&self, saved: &Saved) -> bool {
        let mut desk = self.desktop.borrow_mut();
        let Some(desk) = desk.as_mut() else { return false };
        let known = desk.saving.iter().position(|one| one == saved);
        let is_seen = desk.seen.replace(saved.clone()).as_ref() == Some(saved);
        match known {
            Some(at) => drop(desk.saving.drain(..=at)),
            None if !is_seen => desk.saving.clear(),
            None => {}
        }
        known.is_some() || is_seen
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
            DesktopDeed::Settings { id } => {
                let plugin = desktop.read(cx).cards().get(&id).map(|card| card.plugin.clone());
                if let (Some(plugin), Some(open)) = (plugin, self.settings.borrow().as_ref()) {
                    open(&plugin);
                }
            }
        }
    }

    pub(super) fn save_desktop(&self, desktop: &Entity<Desktop>, cx: &App) {
        let now = desktop.read(cx);
        let saved = Saved { settings: now.settings(), cards: now.cards().clone() };
        let save = self.desktop.borrow_mut().as_mut().map(|desk| {
            desk.saving.push(saved.clone());
            Rc::clone(&desk.save)
        });
        if let Some(save) = save {
            save(saved);
        }
    }
}
