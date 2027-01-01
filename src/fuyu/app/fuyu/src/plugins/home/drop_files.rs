use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use app_render::{ListGeneration, Page, PagePicture};
use app_shell_core::board::layout::Layout;
use app_shell_ui::board::{Piece, WidgetSource};
use fuyu_api::Point;
use gpui::{AnyWindowHandle, App, Entity, EntityId, SharedString, WeakEntity, Window};

use super::{At, Bridge, HOME, Home, Island, Shelf, menu_source};
use crate::plugins::{faces::on_desktop, preview, takes::Takes};

#[cfg(test)]
mod tests;

type Check = Rc<dyn Fn(&str, &str, bool) -> WidgetSource>;

#[derive(Default)]
pub(super) struct Cards(RefCell<HashMap<SharedString, Card>>);

struct Card {
    piece: Piece,
    revision: u64,
    check: Check,
    painted: Option<Painted>,
}

struct Painted {
    window: AnyWindowHandle,
    island: Option<WeakEntity<Island>>,
    frame: Frame,
}

#[derive(PartialEq)]
struct Frame {
    page: EntityId,
    version: u64,
    list: String,
    generation: ListGeneration,
    takes: Takes,
}

fn revision(layout: &Layout, piece: &Piece) -> Option<u64> {
    if piece.id.trim().is_empty() || piece.id.starts_with(&*on_desktop("")) {
        return None;
    }
    let mut items = layout.items.iter().filter(|item| piece.id == item.id.as_str());
    let item = items.next()?;
    (items.next().is_none() && piece.plugin == item.plugin.as_str()
        && piece.widget == item.widget.as_str() && piece.widget_size == item.size)
        .then_some(item.revision)
}

fn address(piece: &Piece) -> At {
    let mut at = At::new(&piece.plugin, Point::Widget, &piece.widget);
    at.surface.instance = Some(piece.id.to_string());
    at
}

impl Cards {
    pub(super) fn showing(&self, bridge: &Bridge, pieces: &[Piece], cx: &App) {
        let mut cards = self.0.borrow_mut();
        let board = bridge.board();
        cards.retain(|id, card| {
            let Some(piece) = pieces.iter().find(|piece| piece.id == *id) else { return false };
            board.as_ref().is_some_and(|board| card.follow(piece, board.read(cx).layout()))
        });
        if pieces.is_empty() {
            return;
        }
        let (Some(board), Some(kernel)) = (board, bridge.kernel()) else {
            cards.clear();
            return;
        };
        let before = bridge.widgets_shown();
        let mut batch: Option<Check> = None;
        for piece in pieces {
            let Some(revision) = revision(board.read(cx).layout(), piece) else { continue };
            if cards.contains_key(&piece.id) || bridge.face_at(&piece.id).is_some()
                || before.contains(&address(piece))
            {
                continue;
            }
            let check = batch.get_or_insert_with(|| {
                Rc::new(menu_source::check(&bridge.me, board.entity_id(), &kernel, &kernel.plugins()))
            });
            cards.insert(piece.id.clone(), Card {
                piece: piece.clone(), revision, check: check.clone(), painted: None,
            });
        }
    }

    pub(super) fn paint(&self, bridge: &Bridge, piece: &Piece, window: &Window, cx: &App) {
        let mut cards = self.0.borrow_mut();
        let Some(card) = cards.get_mut(&piece.id) else { return };
        card.paint(piece, window, cx, || Frame::current(bridge, piece, cx));
    }
}

impl Card {
    fn follow(&mut self, piece: &Piece, layout: &Layout) -> bool {
        if self.piece == *piece {
            return true;
        }
        if self.piece.plugin != piece.plugin || self.piece.widget != piece.widget {
            return false;
        }
        if self.piece.widget_size != piece.widget_size {
            let Some(revision) = revision(layout, piece) else { return false };
            self.revision = revision;
        }
        self.piece = piece.clone();
        self.painted = None;
        true
    }

    fn paint(&mut self, piece: &Piece, window: &Window, cx: &App, read: impl FnOnce() -> Option<Frame>) {
        if !window.is_visible() || preview::in_settings(window) || self.piece != *piece {
            self.painted = None;
            return;
        }
        let handle = window.window_handle();
        if self.painted.as_ref().is_some_and(|old| old.window != handle) {
            self.painted = None;
        }
        if cx.has_active_drag() {
            return;
        }
        let Some(frame) = read() else {
            self.painted = None;
            return;
        };
        if self.painted.as_ref().is_some_and(|old| old.frame.version == frame.version) {
            return;
        }
        self.painted = Some(Painted {
            window: handle,
            island: window.root::<Island>().flatten().map(|island| island.downgrade()),
            frame,
        });
    }

    fn accepts(&self, piece: &Piece, layout: &Layout, frame: &Frame) -> bool {
        self.piece == *piece && revision(layout, piece) == Some(self.revision)
            && self.painted.as_ref().is_some_and(|painted| painted.frame == *frame)
            && (self.check)(&piece.plugin, &piece.widget, false) == WidgetSource::SamePackage
    }
}

impl Frame {
    fn current(bridge: &Bridge, piece: &Piece, cx: &App) -> Option<Self> {
        let at = address(piece);
        let (page, own) = bridge.face(&at)?;
        if own.is_some() || bridge.failed.borrow().contains(&at) || !bridge.card_takes(&piece.id) {
            return None;
        }
        let takes = bridge.takes.borrow().get(&at)?.clone();
        Self::read(&page, takes, cx, |list| {
            bridge.refresh.borrow().row_version(&at, page.entity_id(), list)
        })
    }

    fn read(page: &Entity<Page>, takes: Takes, cx: &App, version: impl FnOnce(&str) -> Option<u64>) -> Option<Self> {
        let lists = page.read(cx).list_ends()?;
        let [list] = lists.as_slice() else { return None };
        if list.id.trim().is_empty() {
            return None;
        }
        Some(Self {
            page: page.entity_id(),
            version: version(&list.id)?,
            list: list.id.clone(),
            generation: list.generation,
            takes,
        })
    }
}

impl Painted {
    fn visible(&self, bridge: &Bridge, cx: &App) -> bool {
        if !cx.windows().contains(&self.window) || bridge.faces.borrow().previews.contains(&self.window.window_id()) {
            return false;
        }
        let Some(home) = At::of(Point::IslandPage, HOME) else { return false };
        if let Some(wing) = bridge.wings.window_of(&home) {
            return self.island.is_none() && self.window == wing && bridge.owners.borrow().get(&home) == Some(&wing)
                && bridge.wings.all().iter().any(|side| {
                    let side = side.read(cx);
                    side.is_open() && side.has(HOME) && side.active().is_some_and(|page| page.key == HOME)
                });
        }
        self.island.as_ref().and_then(WeakEntity::upgrade).is_some_and(|root| {
            let island = root.read(cx);
            island.is_open() && !island.is_hidden() && !island.is_behind() && island.active_page().map(|key| key.as_ref()) == Some(HOME)
        })
    }
}

impl Shelf {
    fn owns(&self, home: &Home) -> bool {
        home.board.entity_id() == self.board && self.owner.ptr_eq(&Arc::downgrade(&home._owner))
    }

    pub(super) fn accepts(&self, bridge: &Bridge, piece: &Piece, cx: &App) -> bool {
        let home = bridge.home.borrow();
        let Some(home) = home.as_ref() else { return false };
        if !self.owns(home) || !home.seen || !home.save.ready() || bridge.recovery.closed() {
            return false;
        }
        let cards = self.cards.0.borrow();
        let Some(card) = cards.get(&piece.id) else { return false };
        let board = home.board.read(cx);
        if board.is_editing() || !card.painted.as_ref().is_some_and(|painted| painted.visible(bridge, cx))
            || !bridge.widgets_shown().contains(&address(piece))
            || !bridge.faces.borrow().showing().any(|shown| shown == piece)
        {
            return false;
        }
        let Some(frame) = Frame::current(bridge, piece, cx) else { return false };
        bridge.face_of(&piece.id).is_some_and(|page| PagePicture::of(&page, cx).is_some())
            && card.accepts(piece, board.layout(), &frame)
    }
}
