use std::collections::{HashMap, HashSet};

use app_render::Page;
use app_shell_core::board::size::WidgetSize;
use app_shell_ui::board::Piece;
use fuyu_api::{Frame, Point};
use fuyu_view::{Node, check};
use gpui::{AnyWindowHandle, App, Entity, SharedString, Window};

use super::{
    bridge::{At, Bridge, Msg},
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
    At::new(&piece.plugin, Point::Widget, &piece.widget)
}

fn same_room(one: &Piece, other: &Piece) -> bool {
    one.id == other.id && one.plugin == other.plugin && one.widget == other.widget && one.room == other.room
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
        }
        for come in new.difference(&old) {
            kernel.visible(&come.plugin, come.surface.clone(), true);
        }
        for piece in pieces.into_iter().filter(|piece| !before.iter().any(|one| same_room(one, piece))) {
            self.render_piece(piece, cx);
        }
    }

    fn render_piece(&self, piece: Piece, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let inbox = self.inbox.clone();
        let at = surface_of(&piece);
        let frame = Frame { width: piece.room.width as u32, height: piece.room.height as u32, dark: is_dark(cx) };
        cx.spawn(async move |_| {
            let answer = kernel.render(&at.plugin, at.surface.clone(), frame).await;
            match answer.map(|bytes| serde_json::from_slice::<Node>(&bytes)) {
                Ok(Ok(tree)) => drop(inbox.unbounded_send(Msg::Widget { piece, tree: Box::new(tree) })),
                other => log::warn!("plugins: {} drew nothing: {other:?}", at.plugin),
            }
        })
        .detach();
    }

    fn redraw_pieces(&self, wanted: impl Fn(&Piece) -> bool, cx: &mut App) {
        let shown: Vec<Piece> = self.faces.borrow().showing().filter(|piece| wanted(piece)).cloned().collect();
        for piece in shown {
            self.render_piece(piece, cx);
        }
    }

    pub(super) fn redraw_widgets(&self, at: &At, cx: &mut App) {
        self.redraw_pieces(|piece| surface_of(piece) == *at, cx);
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
            page.update(cx, |page, cx| page.set(tree, window, cx));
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

    pub(super) fn faces(&self, at: &At) -> Vec<(Entity<Page>, Option<AnyWindowHandle>)> {
        if at.surface.point != Point::Widget {
            return self.element(at).into_iter().map(|page| (page, None)).collect();
        }
        let faces = self.faces.borrow();
        let ours = faces.faces.values().filter(|face| face.at == *at);
        ours.map(|face| (face.page.clone(), face.own)).collect()
    }

    pub(super) fn faces_gone(&self, plugin: &str) {
        self.faces.borrow_mut().faces.retain(|_, face| &*face.at.plugin != plugin);
    }
}
