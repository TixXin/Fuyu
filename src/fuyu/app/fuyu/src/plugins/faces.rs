use std::collections::{HashMap, HashSet};

use app_render::Page;
use app_shell_core::board::size::WidgetSize;
use app_shell_ui::board::Piece;
use fuyu_api::{Frame, Point};
use fuyu_view::{Node, check};
use gpui::{AnyWindowHandle, App, Entity, SharedString, Window};

use super::{
    bridge::{At, Bridge},
    refresh::Request,
    pages::is_dark,
    takes::Takes,
};

const DESKTOP: &str = "desktop/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Home,
    Desktop,
}

struct Face {
    at: At,
    size: WidgetSize,
    page: Entity<Page>,
    own: Option<AnyWindowHandle>,
}

#[derive(Default)]
pub(super) struct Faces {
    faces: HashMap<SharedString, Face>,
    home: Vec<Piece>,
    desktop: Vec<Piece>,
}

impl Faces {
    fn showing(&self) -> impl Iterator<Item = &Piece> {
        self.home.iter().chain(&self.desktop)
    }

    fn surfaces(&self) -> HashSet<At> {
        self.showing().map(surface_of).collect()
    }
}

fn surface_of(piece: &Piece) -> At {
    let mut at = At::new(&piece.plugin, Point::Widget, &piece.widget);
    at.surface.instance = Some(piece.id.to_string());
    at
}

fn matches_piece(at: &At, piece: &Piece) -> bool {
    piece.plugin == &*at.plugin && piece.widget == at.surface.id.as_str()
        && at.surface.instance.as_deref().is_none_or(|id| piece.id == id)
}

fn same_room(one: &Piece, other: &Piece) -> bool {
    one.id == other.id && one.plugin == other.plugin && one.widget == other.widget && one.room == other.room && one.widget_size == other.widget_size
}

pub(super) fn on_desktop(card: &str) -> SharedString {
    format!("{DESKTOP}{card}").into()
}

impl Bridge {
    pub(super) fn face_of(&self, piece: &str) -> Option<Entity<Page>> {
        self.faces.borrow().faces.get(piece).map(|face| face.page.clone())
    }

    pub(super) fn keep_faces(&self, place: Place, is_there: impl Fn(&str) -> bool) {
        self.faces.borrow_mut().faces.retain(|id, _| match (place, id.strip_prefix(DESKTOP)) {
            (Place::Home, None) => is_there(id),
            (Place::Desktop, Some(card)) => is_there(card),
            _ => true,
        });
    }

    pub(super) fn showing(&self, place: Place, pieces: Vec<Piece>, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let (before, old, new) = {
            let mut faces = self.faces.borrow_mut();
            let old = faces.surfaces();
            let showing = if place == Place::Home { &mut faces.home } else { &mut faces.desktop };
            let before = std::mem::replace(showing, pieces.clone());
            (before, old, faces.surfaces())
        };
        for gone in old.difference(&new) {
            kernel.visible(&gone.plugin, gone.surface.clone(), false);
            self.refresh.borrow_mut().cancel(gone);
            self.unbind(gone, cx);
            self.pictures.forget(gone, cx);
            self.takes.borrow_mut().remove(gone);
            if let Some(id) = gone.surface.instance.as_deref() {
                self.faces.borrow_mut().faces.remove(id);
            }
        }
        for come in new.difference(&old) {
            kernel.visible(&come.plugin, come.surface.clone(), true);
        }
        for piece in pieces.into_iter().filter(|piece| !before.iter().any(|one| same_room(one, piece))) {
            self.render_piece(piece, cx);
        }
    }

    fn render_piece(&self, piece: Piece, cx: &mut App) {
        let at = surface_of(&piece);
        let widget = self.context_for(&piece, cx);
        let frame = Frame { width: piece.room.width as u32, height: piece.room.height as u32, dark: is_dark(cx) };
        self.request(at, Request { frame, widget: Some((piece, Box::new(widget))), escaped: 0, retry: false }, cx);
    }

    fn redraw_pieces(&self, wanted: impl Fn(&Piece) -> bool, cx: &mut App) {
        let shown: Vec<Piece> = self.faces.borrow().showing().filter(|piece| wanted(piece)).cloned().collect();
        for piece in shown {
            self.render_piece(piece, cx);
        }
    }

    pub(super) fn redraw_widgets(&self, at: &At, cx: &mut App) {
        self.redraw_pieces(|piece| matches_piece(at, piece), cx);
    }

    pub(super) fn redraw_all_widgets(&self, cx: &mut App) {
        self.redraw_pieces(|_| true, cx);
    }

    pub(super) fn drew_widget(&self, piece: &Piece, tree: Node, window: &mut Window, cx: &mut App) {
        let at = surface_of(piece);
        let is_wanted = self.faces.borrow().showing().any(|one| same_room(one, piece));
        let Some(kernel) = self.kernel().filter(|_| is_wanted) else { return };
        if let Err(broken) = check(&tree) {
            log::warn!("plugins: {} drew {} wrongly: {broken}", at.plugin, at.surface.id);
            return;
        }
        let card = piece.id.strip_prefix(DESKTOP);
        let own = card.and_then(|card| self.desktop_window(card, cx));
        if card.is_some() && own.is_none() {
            return;
        }
        let there = {
            let faces = self.faces.borrow();
            let face = faces.faces.get(&piece.id).filter(|face| face.at == at && face.size == piece.widget_size && face.own == own);
            face.map(|face| face.page.clone())
        };
        let page = there.unwrap_or_else(|| {
            let page = self.page_for(&kernel, &at, Some(piece.room.height), cx);
            let face = Face { at: at.clone(), size: piece.widget_size, page: page.clone(), own };
            self.faces.borrow_mut().faces.insert(piece.id.clone(), face);
            page
        });
        let takes = Takes::of(&tree);
        self.in_face(&at, own, window, cx, |window, cx| {
            self.pictures.renew(&at, None, cx);
            page.update(cx, |page, cx| page.set(tree, window, cx));
            self.bind(&at, &page, cx);
            window.refresh();
        });
        self.takes_now(&at, takes);
    }

    pub(super) fn in_face(&self, at: &At, own: Option<AnyWindowHandle>, window: &mut Window, cx: &mut App, work: impl FnOnce(&mut Window, &mut App)) {
        match own {
            Some(own) => drop(own.update(cx, |_, window, cx| work(window, cx))),
            None => self.in_window(at, window, cx, work),
        }
    }

    pub(super) fn widgets_shown(&self) -> Vec<At> {
        self.faces.borrow().home.iter().map(surface_of).collect()
    }

    pub(super) fn has_widget(&self, at: &At) -> bool {
        self.faces.borrow().showing().any(|piece| matches_piece(at, piece) && self.face_of(&piece.id).is_some())
    }

    pub(super) fn target(&self, at: &At) -> Option<(At, Entity<Page>, Option<AnyWindowHandle>)> {
        let target = if at.surface.point == Point::Widget && at.surface.instance.is_none() {
            let faces = self.faces.borrow();
            let mut matches = faces.showing().filter(|piece| matches_piece(at, piece));
            let one = surface_of(matches.next()?);
            if matches.next().is_some() {
                return None;
            }
            one
        } else {
            at.clone()
        };
        let (view, own) = self.face(&target)?;
        Some((target, view, own))
    }

    pub(super) fn face(&self, at: &At) -> Option<(Entity<Page>, Option<AnyWindowHandle>)> {
        if at.surface.point != Point::Widget {
            return self.element(at).map(|page| (page, None));
        }
        let faces = self.faces.borrow();
        let id = at.surface.instance.as_deref()?;
        let face = faces.faces.get(id)?;
        (face.at == *at && faces.showing().any(|piece| matches_piece(at, piece))).then(|| (face.page.clone(), face.own))
    }

    pub(super) fn faces_gone(&self, plugin: &str) {
        self.faces.borrow_mut().faces.retain(|_, face| &*face.at.plugin != plugin);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext, TestAppContext, size};
    use super::*;

    #[gpui::test]
    fn two_equal_cards_have_independent_edit_and_paging_targets(cx: &mut TestAppContext) {
        let (bridge, _) = Bridge::new(false);
        let piece = |id: &'static str| Piece {
            id: id.into(), plugin: "one".into(), widget: "city".into(), widget_size: WidgetSize::S,
            room: size(96.0, 98.0), scale: 1.0,
        };
        let face = |piece: &Piece, page| Face { at: surface_of(piece), size: piece.widget_size, page, own: None };
        let (one, two) = (piece("1"), piece("desktop/1"));
        let first = cx.new(|_| Page::new(|_| {}));
        let second = cx.new(|_| Page::new(|_| {}));
        {
            let mut all = bridge.faces.borrow_mut();
            all.home.push(one.clone());
            all.desktop.push(two.clone());
            all.faces.insert(one.id.clone(), face(&one, first.clone()));
            all.faces.insert(two.id.clone(), face(&two, second.clone()));
        }
        let plain = At::new("one", Point::Widget, "city");
        assert!(bridge.target(&plain).is_none());
        assert_eq!(bridge.target(&surface_of(&one)).unwrap().1.entity_id(), first.entity_id());
        assert_eq!(bridge.target(&surface_of(&two)).unwrap().1.entity_id(), second.entity_id());
        bridge.faces.borrow_mut().home.clear();
        assert!(bridge.target(&surface_of(&one)).is_none());
        assert_eq!(bridge.target(&plain).unwrap().1.entity_id(), second.entity_id());
    }
}
