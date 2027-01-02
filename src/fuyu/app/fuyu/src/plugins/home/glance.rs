use std::rc::{Rc, Weak};

use app_kernel::Preferences;
use app_kit::icon::IconSource;
use app_shell_core::{board::layout::Layout, open::session::OpenedBy};
use app_shell_ui::{
    Island, PageEntry, RetryOffer, Standing,
    board::{Board, BoardDeed, BoardHost, EDIT_TOOLS, Piece, WidgetKind},
};
use gpui::{AnyElement, App, AppContext, Context, Entity, EntityId, IntoElement, ParentElement, Pixels, SharedString, Size, Styled, Window, div, px, size};

use super::{Bridge, HOME, Msg, save};
use crate::plugins::faces::{Place, in_glance};

pub(in crate::plugins) const GLANCE: &str = "fuyu#glance";
pub(super) const PART: &str = "glance";
const TALLEST_OF_ONE: f32 = 150.0;

pub(in crate::plugins) struct Glance {
    board: Entity<Board>,
    save: save::State,
    room: Size<f32>,
    kinds: Vec<WidgetKind>,
    arranging: bool,
}

struct Shelf {
    bridge: Weak<Bridge>,
    board: EntityId,
}

impl BoardHost for Shelf {
    fn widget(&self, piece: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        let inside = self.bridge.upgrade().and_then(|bridge| bridge.face_of(&in_glance(&piece.id)));
        div().size_full().overflow_hidden().children(inside).into_any_element()
    }

    fn face_drawn(&self, piece: &Piece, _: &App) -> bool {
        self.bridge.upgrade().is_some_and(|bridge| bridge.face_drawn(&in_glance(&piece.id)))
    }

    fn widget_retry(&self, kind: &WidgetKind, _: &App) -> RetryOffer {
        self.bridge
            .upgrade()
            .filter(|bridge| bridge.glance_board().is_some_and(|board| board.entity_id() == self.board))
            .map_or(RetryOffer::Unavailable, |bridge| bridge.retry_offer(&kind.plugin))
    }

    fn told(&self, deed: BoardDeed, cx: &mut App) {
        if let Some(bridge) = self.bridge.upgrade()
            && bridge.glance_board().is_some_and(|board| board.entity_id() == self.board)
        {
            bridge.glance_told(deed, cx);
        }
    }
}

fn rows(room: Size<f32>) -> usize {
    if room.height < TALLEST_OF_ONE { 1 } else { 2 }
}

fn fitting(kinds: &[WidgetKind], rows: usize) -> Vec<WidgetKind> {
    kinds.iter().filter_map(|kind| {
        let sizes: Vec<_> = kind.offered().iter().copied().filter(|size| size.rows() <= rows).collect();
        (!sizes.is_empty()).then(|| WidgetKind { sizes, settings: false, ..kind.clone() })
    }).collect()
}

impl Bridge {
    pub(super) fn begin_glance(&self, layout: Option<Layout>, store: Preferences, room: Size<f32>, window: &mut Window, cx: &mut App) {
        if self.glance.borrow().is_some() {
            return;
        }
        let me = self.me.clone();
        let layout = layout.unwrap_or_default().within_rows(rows(room));
        let board = cx.new(|cx| {
            let host = Rc::new(Shelf {
                bridge: me,
                board: cx.entity_id(),
            });
            let mut board = Board::new(host, layout, window, cx);
            board.for_glance();
            board.set_shown(false, cx);
            board.set_room(room, cx);
            board
        });
        let mut save = save::State::new(board.entity_id(), PART);
        save.start(store, self, cx);
        *self.glance.borrow_mut() = Some(Glance { board, save, room, kinds: Vec::new(), arranging: false });
        self.count_glance_pages(cx);
    }

    pub(in crate::plugins) fn glance_board(&self) -> Option<Entity<Board>> {
        self.glance.borrow().as_ref().map(|glance| glance.board.clone())
    }

    pub(super) fn glance_save(&self, owner: EntityId) -> Option<std::cell::RefMut<'_, save::State>> {
        std::cell::RefMut::filter_map(self.glance.borrow_mut(), |glance| {
            glance.as_mut().filter(|glance| glance.board.entity_id() == owner).map(|glance| &mut glance.save)
        }).ok()
    }

    fn count_glance_pages(&self, cx: &App) {
        let Some(board) = self.glance_board() else { return };
        let board = board.read(cx);
        let own = if board.layout().items.is_empty() { 0 } else { board.pages() };
        drop(self.inbox.unbounded_send(Msg::GlancePages(own)));
    }

    pub(super) fn furnish_glance(&self, kinds: &[WidgetKind], cx: &mut App) {
        let found = self.glance.borrow_mut().as_mut().map(|glance| {
            glance.kinds = kinds.to_vec();
            (glance.board.clone(), glance.room)
        });
        if let Some((board, room)) = found {
            board.update(cx, |board, cx| board.set_kinds(fitting(kinds, rows(room)), cx));
        }
    }

    pub(super) fn glance_entry(&self) -> Option<PageEntry> {
        self.glance.borrow().as_ref().filter(|glance| glance.arranging)?;
        Some(PageEntry {
            key: GLANCE.into(),
            plugin: SharedString::default(),
            title: if self.chinese.get() { "浮笺" } else { "Glance" }.into(),
            icon: IconSource::Name("layout-grid".into()),
            rank: Some(i32::MIN),
            height: None,
            takes_files: false,
            standing: Standing::Ready,
        })
    }

    pub(in crate::plugins) fn glance_editor(&self, room: Size<Pixels>, cx: &mut App) -> AnyElement {
        let found = self.glance.borrow().as_ref().map(|glance| (glance.board.clone(), glance.room));
        let board = found.map(|(board, own)| {
            board.update(cx, |board, cx| board.set_room(size(own.width, own.height + EDIT_TOOLS), cx));
            board
        });
        div().w(room.width).h(room.height).flex().items_center().justify_center().children(board).into_any_element()
    }

    pub(in crate::plugins) fn glance_view(&self, page: usize, cx: &mut App) -> AnyElement {
        let found = self.glance.borrow().as_ref().filter(|glance| !glance.arranging).map(|glance| (glance.board.clone(), glance.room));
        let Some((board, room)) = found else { return div().into_any_element() };
        board.update(cx, |board, cx| {
            board.set_room(room, cx);
            board.turn_to(page, cx);
        });
        div().w(px(room.width)).h(px(room.height)).child(board).into_any_element()
    }

    pub(in crate::plugins) fn glance_shown(&self, page: Option<usize>, cx: &mut App) {
        let found = self.glance.borrow().as_ref().filter(|glance| !glance.arranging).map(|glance| (glance.board.clone(), glance.room));
        if let Some((board, room)) = found {
            board.update(cx, |board, cx| {
                board.set_room(room, cx);
                if let Some(page) = page {
                    board.turn_to(page, cx);
                }
                board.set_shown(page.is_some(), cx);
            });
        }
    }

    pub(in crate::plugins) fn glance_resized(&self, room: Size<f32>, cx: &mut App) {
        let (board, kinds) = {
            let mut glance = self.glance.borrow_mut();
            let Some(glance) = glance.as_mut().filter(|glance| glance.room != room) else { return };
            glance.room = room;
            (glance.board.clone(), fitting(&glance.kinds, rows(room)))
        };
        let before = board.read(cx).layout().clone();
        let after = before.clone().within_rows(rows(room));
        board.update(cx, |board, cx| {
            board.set_room(room, cx);
            board.set_layout(after.clone(), cx);
            board.set_kinds(kinds, cx);
        });
        if before != after {
            self.glance_told(BoardDeed::Changed(after), cx);
        }
        self.count_glance_pages(cx);
    }

    pub fn arrange_glance(&self) {
        drop(self.inbox.unbounded_send(Msg::ArrangeGlance));
    }

    pub(in crate::plugins) fn begin_arranging(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        {
            let mut glance = self.glance.borrow_mut();
            let Some(glance) = glance.as_mut() else { return };
            glance.arranging = true;
            glance.save.retry(&self.inbox, cx);
        }
        self.book(island, cx);
        island.open_at(Some(GLANCE), OpenedBy::Click, window, cx);
        if !island.is_open() || island.active_page().map(|page| page.as_ref()) != Some(GLANCE) {
            if let Some(glance) = self.glance.borrow_mut().as_mut() {
                glance.arranging = false;
            }
            self.book(island, cx);
        }
    }

    pub(in crate::plugins) fn arranging_seen(&self, seen: bool, cx: &mut App) {
        if let Some(board) = self.glance_board() {
            board.update(cx, |board, cx| {
                board.set_shown(seen, cx);
                board.edit(seen, cx);
            });
        }
    }

    pub(in crate::plugins) fn glance_edited(&self, editing: bool, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        island.hold_page(GLANCE, editing, cx);
        if editing || !self.glance.borrow_mut().as_mut().is_some_and(|glance| std::mem::take(&mut glance.arranging)) {
            return;
        }
        if island.is_open() && island.active_page().map(|page| page.as_ref()) == Some(GLANCE) {
            island.fold(window, cx);
        }
        self.glance_shown(None, cx);
        self.count_glance_pages(cx);
        self.book(island, cx);
    }

    pub(in crate::plugins) fn stops_editing(&self, page: &str, cx: &mut App) -> bool {
        let board = match page {
            HOME => self.board(),
            GLANCE => self.glance_board(),
            _ => None,
        }.filter(|board| board.read(cx).is_editing());
        if let Some(board) = &board {
            board.update(cx, |board, cx| board.edit(false, cx));
        }
        board.is_some()
    }

    pub(in crate::plugins) fn glance_told(&self, deed: BoardDeed, cx: &mut App) {
        match deed {
            BoardDeed::Changed(layout) => {
                self.keep_faces(Place::Glance, |id| layout.item(id).is_some());
                if let Some(glance) = self.glance.borrow_mut().as_mut() {
                    glance.save.change(layout, &self.inbox, cx);
                }
                self.count_glance_pages(cx);
            }
            BoardDeed::Showing(pieces) => {
                let ours = pieces.into_iter().map(|piece| Piece { id: in_glance(&piece.id), ..piece });
                self.showing(Place::Glance, ours.collect(), cx);
            }
            BoardDeed::Editing(editing) => drop(self.inbox.unbounded_send(Msg::GlanceEdited(editing))),
            BoardDeed::Retry { plugin } => self.retry(plugin.to_string(), cx),
            BoardDeed::Settings { .. } | BoardDeed::StepDone { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use app_shell_core::board::size::WidgetSize::{L, M, S};

    use super::*;

    fn kind(widget: &str, sizes: Vec<app_shell_core::board::size::WidgetSize>) -> WidgetKind {
        WidgetKind {
            plugin: "a".into(),
            widget: widget.to_owned().into(),
            title: widget.to_owned().into(),
            maker: "a".into(),
            icon: IconSource::Name("house".into()),
            sizes,
            standing: Standing::Ready,
            settings: true,
        }
    }

    #[test]
    fn one_row_offers_no_tall_widgets_and_no_widget_settings() {
        let kinds = [kind("both", vec![S, L]), kind("tall", vec![L]), kind("wide", vec![M])];
        let one = fitting(&kinds, 1);
        assert_eq!(one.iter().map(|kind| kind.widget.as_ref()).collect::<Vec<_>>(), ["both", "wide"]);
        assert_eq!(one[0].sizes, [S]);
        assert!(one.iter().all(|kind| !kind.settings));
        assert_eq!(fitting(&kinds, 2).len(), 3);
    }
}
