use std::{collections::{HashMap, HashSet}, sync::Arc};

use app_kernel::{Kernel, PluginState};

#[cfg(test)]
use app_kit::{Lang, Theme, smaller};
#[cfg(test)]
use gpui::IntoElement;
use app_render::{Page, PagePicture};
use app_shell_core::board::{layout::Layout, size::WidgetSize};
use app_shell_ui::board::Piece;
use fuyu_api::{Frame, Point};
use fuyu_view::Node;
use gpui::{AnyElement, AnyWindowHandle, App, Entity, SharedString, Window, WindowId};

mod history;
mod preview_owner;

use history::Preview;
use preview_owner::{Requested, Source};

use super::{
    bridge::{At, Bridge},
    refresh::Request,
    pages::is_dark,
    takes::Takes,
};

const DESKTOP: &str = "desktop/";
pub(super) const GLANCE: &str = "glance/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Home,
    Glance,
    Desktop,
}

impl Place {
    pub(super) fn of(id: &str) -> (Self, &str) {
        if let Some(card) = id.strip_prefix(DESKTOP) {
            (Self::Desktop, card)
        } else if let Some(item) = id.strip_prefix(GLANCE) {
            (Self::Glance, item)
        } else {
            (Self::Home, id)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DesktopFace {
    Empty,
    Page(gpui::EntityId, WindowId),
}

struct Face {
    at: At,
    size: WidgetSize,
    preview: Option<Source>,
    page: Entity<Page>,
    own: Option<AnyWindowHandle>,
}

struct Last {
    size: WidgetSize,
    source: Source,
    picture: PagePicture,
}

#[derive(Default)]
pub(super) struct Faces {
    faces: HashMap<SharedString, Face>,
    home: Vec<Piece>,
    glance: Vec<Piece>,
    desktop: Vec<Piece>,
    reported_desktop: Option<gpui::EntityId>,
    last: HashMap<At, Last>,
    requested: HashMap<At, Requested>,
    pub(super) previews: HashSet<WindowId>,
}

impl Faces {
    pub(super) fn desktop_face(&self, desktop: gpui::EntityId, at: &At) -> Option<DesktopFace> {
        let id = at.surface.instance.as_deref()?;
        let mut pieces = self.desktop.iter().filter(|piece| piece.id == id);
        let shown = pieces.next();
        if pieces.next().is_some() || shown.is_some_and(|piece| !matches_piece(at, piece))
            || self.reported_desktop.is_some_and(|current| current != desktop || shown.is_none())
        {
            return None;
        }
        let Some(face) = self.faces.get(id) else { return Some(DesktopFace::Empty) };
        if shown.is_none() || face.at != *at {
            return None;
        }
        Some(DesktopFace::Page(face.page.entity_id(), face.own?.window_id()))
    }

    pub(super) fn showing(&self) -> impl Iterator<Item = &Piece> {
        self.home.iter().chain(&self.glance).chain(&self.desktop)
    }

    fn surfaces(&self) -> HashSet<At> {
        self.showing().map(surface_of).collect()
    }

    pub(super) fn clear_previews(&mut self) {
        self.last.clear();
    }

    pub(super) fn forget_previews(&mut self, plugin: &str, keep_last: bool, cx: &mut App) {
        self.last.retain(|at, _| keep_last || &*at.plugin != plugin);
        self.requested.retain(|at, _| &*at.plugin != plugin);
        for face in self.faces.values_mut().filter(|face| face.own.is_none() && &*face.at.plugin == plugin) {
            face.preview = None;
            face.page.update(cx, Page::forget_picture);
        }
    }

    fn home_face(&self, piece: &Piece, at: &At, revision: u64, kernel: Option<&Arc<Kernel>>) -> Option<Entity<Page>> {
        let face = self.faces.get(&piece.id)?;
        let source = face.preview.as_ref()?;
        (face.at == *at && face.own.is_none() && face.size == piece.widget_size && source.revision == revision
            && self.home.iter().any(|shown| same_room(shown, piece)) && source.current(kernel, at)).then(|| face.page.clone())
    }

    fn preview(&self, piece: &Piece, at: &At, revision: u64, kernel: Option<&Arc<Kernel>>) -> Option<Preview> {
        if self.home.iter().any(|shown| shown.id == piece.id) {
            return self.home_face(piece, at, revision, kernel).map(Preview::Current);
        }
        let last = self.last.get(at)?;
        (last.size == piece.widget_size && last.source.revision == revision && last.source.current(kernel, at))
            .then(|| Preview::Last(last.picture.clone()))
    }

    fn drawn_request(&mut self, layout: &Layout, at: &At, size: WidgetSize) -> Option<Requested> {
        let request = self.requested.remove(at)?;
        (request.size == size && revision(layout, at, size) == Some(request.revision)).then_some(request)
    }
}

pub(super) fn surface_of(piece: &Piece) -> At {
    let mut at = At::new(&piece.plugin, Point::Widget, &piece.widget);
    at.surface.instance = Some(piece.id.to_string());
    at
}

fn revision(layout: &Layout, at: &At, size: WidgetSize) -> Option<u64> {
    let id = at.surface.instance.as_deref()?;
    if Place::of(id).0 != Place::Home || at.surface.point != Point::Widget {
        return None;
    }
    let item = layout.item(id)?;
    (item.plugin == at.plugin.as_ref() && item.widget == at.surface.id && item.size == size).then_some(item.revision)
}

fn matches_piece(at: &At, piece: &Piece) -> bool {
    piece.plugin == *at.plugin && piece.widget == at.surface.id.as_str()
        && at.surface.instance.as_deref().is_none_or(|id| piece.id == id)
}

fn same_room(one: &Piece, other: &Piece) -> bool {
    one.id == other.id && one.plugin == other.plugin && one.widget == other.widget && one.room == other.room && one.widget_size == other.widget_size
}

pub(super) fn in_glance(item: &str) -> SharedString {
    format!("{GLANCE}{item}").into()
}

pub(super) fn on_desktop(card: &str) -> SharedString {
    format!("{DESKTOP}{card}").into()
}

impl Bridge {
    pub(super) fn retain_previews(&self, layout: &Layout) {
        let mut faces = self.faces.borrow_mut();
        faces.last.retain(|at, last| revision(layout, at, last.size) == Some(last.source.revision));
        faces.requested.retain(|at, request| revision(layout, at, request.size) == Some(request.revision));
        for face in faces.faces.values_mut().filter(|face| face.own.is_none()) {
            if face.preview.as_ref().is_some_and(|source| revision(layout, &face.at, face.size) != Some(source.revision)) {
                face.preview = None;
            }
        }
    }

    fn keep_preview(&self, at: &At, cx: &App) {
        let Some(id) = at.surface.instance.as_deref() else { return };
        let Some(board) = self.board() else { return };
        let mut faces = self.faces.borrow_mut();
        faces.last.remove(at);
        let Some(face) = faces.faces.get(id) else { return };
        let Some(source) = &face.preview else { return };
        if face.at != *at || face.own.is_some() || !self.preview_ready(at)
            || revision(board.read(cx).layout(), at, face.size) != Some(source.revision)
            || !source.current(self.kernel().as_ref(), at)
        {
            return;
        }
        if let Some(picture) = PagePicture::of(&face.page, cx) {
            let last = Last { size: face.size, source: source.clone(), picture };
            faces.last.insert(at.clone(), last);
        }
    }

    pub(super) fn widget_picture(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let at = surface_of(piece);
        if Place::of(&piece.id).0 != Place::Home || !self.preview_ready(&at) {
            return None;
        }
        let board = self.board()?;
        let revision = revision(board.read(cx).layout(), &at, piece.widget_size)?;
        let preview = self.faces.borrow().preview(piece, &at, revision, self.kernel().as_ref())?;
        preview.element(window, cx)
    }

    pub(super) fn face_of(&self, piece: &str) -> Option<Entity<Page>> {
        self.faces.borrow().faces.get(piece).map(|face| face.page.clone())
    }

    pub(super) fn face_drawn(&self, piece: &str) -> bool {
        let at = self.face_at(piece);
        at.is_some_and(|at| !self.failed.borrow().contains(&at))
    }

    pub(super) fn face_at(&self, piece: &str) -> Option<At> {
        self.faces.borrow().faces.get(piece).map(|face| face.at.clone())
    }

    pub(super) fn keep_faces(&self, place: Place, is_there: impl Fn(&str) -> bool) {
        self.faces.borrow_mut().faces.retain(|id, face| {
            let (own, item) = Place::of(id);
            let keep = own != place || is_there(item);
            if !keep {
                let mut refresh = self.refresh.borrow_mut();
                refresh.cancel(&face.at);
                if own == Place::Desktop { refresh.forget(&face.at); }
            }
            keep
        });
    }

    pub(super) fn showing(&self, place: Place, pieces: Vec<Piece>, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let (before, old, new) = {
            let mut faces = self.faces.borrow_mut();
            let old = faces.surfaces();
            let showing = match place {
                Place::Home => &mut faces.home,
                Place::Glance => &mut faces.glance,
                Place::Desktop => {
                    faces.reported_desktop = self.desktop().map(|desk| desk.entity_id());
                    &mut faces.desktop
                }
            };
            let before = std::mem::replace(showing, pieces.clone());
            (before, old, faces.surfaces())
        };
        for gone in old.difference(&new) {
            if place == Place::Home {
                self.faces.borrow_mut().requested.remove(gone);
                self.keep_preview(gone, cx);
            }
            kernel.visible(&gone.plugin, gone.surface.clone(), false);
            self.refresh.borrow_mut().cancel(gone);
            if place == Place::Desktop { self.refresh.borrow_mut().forget(gone); }
            self.failed.borrow_mut().remove(gone);
            self.unbind(gone, cx);
            self.pictures.forget(gone, cx);
            self.takes.borrow_mut().remove(gone);
            if let Some(id) = gone.surface.instance.as_deref() {
                self.faces.borrow_mut().faces.remove(id);
            }
        }
        for come in new.difference(&old) {
            self.faces.borrow_mut().last.remove(come);
            kernel.visible(&come.plugin, come.surface.clone(), true);
        }
        for piece in pieces.into_iter().filter(|piece| !before.iter().any(|one| same_room(one, piece))) {
            self.render_piece(piece, cx);
        }
    }

    fn render_piece(&self, piece: Piece, cx: &mut App) {
        let at = surface_of(&piece);
        let request = self.piece_request(&at, piece, cx);
        self.request(at, request, cx);
    }

    pub(super) fn retry_piece(&self, at: &At, cx: &mut App) -> Option<Request> {
        let piece = self.faces.borrow().showing().find(|piece| surface_of(piece) == *at)?.clone();
        Some(self.piece_request(at, piece, cx))
    }

    fn piece_request(&self, at: &At, piece: Piece, cx: &mut App) -> Request {
        let widget = self.context_for(&piece, cx);
        if Place::of(&piece.id).0 == Place::Home && let Some(kernel) = self.kernel() {
            let request = Requested { size: piece.widget_size, revision: widget.revision, kernel: Arc::downgrade(&kernel) };
            self.faces.borrow_mut().requested.insert(at.clone(), request);
        }
        let frame = Frame::new(piece.room.width as u32, piece.room.height as u32, is_dark(cx));
        Request { frame, widget: Some((piece, Box::new(widget))), escaped: 0, retry: false }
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

    #[cfg(test)]
    pub(super) fn drew_widget(&self, piece: &Piece, tree: Node, owner: Option<Arc<PluginState>>, window: &mut Window, cx: &mut App) {
        self.install_widget(piece, Ok(tree), owner, window, cx);
    }

    pub(super) fn install_widget(
        &self, piece: &Piece, tree: Result<Node, super::failed::Issue>, owner: Option<Arc<PluginState>>, window: &mut Window, cx: &mut App,
    ) {
        let at = surface_of(piece);
        let is_wanted = self.faces.borrow().showing().any(|one| same_room(one, piece));
        let Some(kernel) = self.kernel().filter(|_| is_wanted) else { return };
        let (place, item) = Place::of(&piece.id);
        let (own, desktop) = if place == Place::Desktop {
            let Some(desk) = self.desktop() else { return };
            let Some(window) = desk.read(cx).window_of(item) else { return };
            (Some(window), Some(desk.entity_id()))
        } else {
            (None, None)
        };
        let request = if place == Place::Home {
            self.board().and_then(|board| self.faces.borrow_mut().drawn_request(board.read(cx).layout(), &at, piece.widget_size))
        } else {
            None
        };
        let there = self.faces.borrow().faces.get(&piece.id)
            .filter(|face| face.at == at && face.size == piece.widget_size && face.own == own)
            .map(|face| face.page.clone());

        let failed = tree.is_err();
        let tree = tree.unwrap_or_else(|issue| self.failure_node(&at, issue));
        let takes = Takes::of(&tree);
        self.in_face(&at, own, window, cx, |window, cx| {
            let page = there.filter(|page| {
                desktop.is_none() || owner.as_ref().is_none_or(|owner| !self.replaced_page(&at, page.entity_id(), owner))
            }).unwrap_or_else(|| {
                if desktop.is_some() { self.unbind(&at, cx); }
                let page = self.page_for(&kernel, &at, Some(piece.room.height), cx);
                let face = Face { at: at.clone(), size: piece.widget_size, preview: None, page: page.clone(), own };
                self.faces.borrow_mut().faces.insert(piece.id.clone(), face);
                page
            });
            self.pictures.renew(&at, None, cx);
            let is_plain = self.is_plain(&at.plugin);
            page.update(cx, |view, cx| {
                view.set_plain(is_plain, cx);
                view.set(tree, window, cx);
                let preview = request.filter(|_| !failed)
                    .and_then(|saved| saved.installed(&kernel, &at, owner.as_deref()?));
                self.record_page(&at, page.entity_id(), owner, failed, desktop);
                if place == Place::Home && let Some(face) = self.faces.borrow_mut().faces.get_mut(&piece.id)
                    && face.page.entity_id() == page.entity_id()
                {
                    face.preview = preview.filter(|_| self.refresh.borrow().page_input(&at).is_some());
                }
            });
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
        let mut faces = self.faces.borrow_mut();
        faces.faces.retain(|_, face| &*face.at.plugin != plugin);
        faces.last.retain(|at, _| &*at.plugin != plugin);
        faces.requested.retain(|at, _| &*at.plugin != plugin);
    }
}

#[cfg(test)]
mod preview_tests;

#[cfg(test)]
mod tests {
    use gpui::{AppContext, TestAppContext, size};
    use super::*;

    #[gpui::test]
    fn a_picture_only_uses_the_matching_home_instance_and_configuration(cx: &mut TestAppContext) {
        let mut faces = Faces::default();
        let first = Piece {
            id: "1".into(), plugin: "one".into(), widget: "city".into(), widget_size: WidgetSize::S,
            room: size(96.0, 98.0), scale: 1.0,
        };
        let second = Piece { id: "2".into(), ..first.clone() };
        for piece in [&first, &second] {
            let page = cx.new(|_| Page::new(|_| {}));
            faces.home.push(piece.clone());
            let face = Face { at: surface_of(piece), size: piece.widget_size, preview: Some(Source::example(1)), page, own: None };
            faces.faces.insert(piece.id.clone(), face);
        }
        let lookup = |piece: &Piece, revision| faces.home_face(piece, &surface_of(piece), revision, None);
        let one = lookup(&first, 1).unwrap();
        let two = lookup(&second, 1).unwrap();
        assert_ne!(one.entity_id(), two.entity_id());
        assert!(lookup(&Piece { plugin: "other".into(), ..first.clone() }, 1).is_none());
        assert!(lookup(&Piece { widget: "other".into(), ..first.clone() }, 1).is_none());
        assert!(lookup(&Piece { widget_size: WidgetSize::L, ..first.clone() }, 1).is_none());
        assert!(lookup(&first, 2).is_none());
        assert!(lookup(&Piece { id: "desktop/1".into(), ..first }, 1).is_none());
    }

    #[gpui::test]
    fn two_equal_cards_have_independent_edit_and_paging_targets(cx: &mut TestAppContext) {
        let (bridge, _) = Bridge::new(false);
        let piece = |id: &'static str| Piece {
            id: id.into(), plugin: "one".into(), widget: "city".into(), widget_size: WidgetSize::S,
            room: size(96.0, 98.0), scale: 1.0,
        };
        let face = |piece: &Piece, page| Face { at: surface_of(piece), size: piece.widget_size, preview: Some(Source::example(0)), page, own: None };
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
