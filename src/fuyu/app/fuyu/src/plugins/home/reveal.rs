use app_shell_core::{open::session::OpenedBy, pages::layout::Dock};
use gpui::{App, Context, Window, WindowHandle};

use super::{Bridge, HOME, Island, Welcome};

impl Bridge {
    pub(crate) fn receive_welcome(&self, card: Welcome, target: Option<WindowHandle<Island>>, cx: &mut App) {
        let reveal = matches!(card, Welcome::Hello | Welcome::Changes(_)) && self.take_welcome_open();
        self.welcome(card, cx);
        if reveal && let Some(target) = target {
            drop(target.update(cx, |island, window, cx| self.open_welcome(island, window, cx)));
        }
    }

    pub(super) fn take_welcome_open(&self) -> bool {
        self.home.borrow_mut().as_mut().is_some_and(|home| std::mem::take(&mut home.may_open_welcome))
    }

    fn open_welcome(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        if island.is_open() || island.is_hidden() || island.is_behind() || !self.home_available(cx) {
            return;
        }
        island.open_at(Some(HOME), OpenedBy::Plugin, window, cx);
    }

    fn home_available(&self, cx: &App) -> bool {
        if self.home.borrow().as_ref().is_none_or(|home| home.seen || home.board.read(cx).is_editing()) {
            return false;
        }
        let layout = self.tray_layout.borrow();
        if layout.is_hidden(HOME) {
            return false;
        }
        let sides = self.wing_sides();
        let dock = layout.dock(HOME, sides);
        dock == Dock::Top || !self.owners.borrow().keys().any(|at| {
            self.wings.window_of(at).is_some() && layout.dock(&at.name(), sides) == dock
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use app_shell_core::board::size::WidgetSize;
    use app_shell_ui::{Deed, Host, PageEntry, Room, board::welcome::Stage};
    use gpui::{AnyElement, AppContext, IntoElement, Pixels, Size, TestAppContext, div};

    use super::*;

    struct Routes {
        beside: bool,
        home: RefCell<Vec<bool>>,
    }

    impl Host for Routes {
        fn opens_beside(&self, page: &str, by_user: bool, _: &mut App) -> bool {
            if page != HOME {
                return false;
            }
            self.home.borrow_mut().push(by_user);
            self.beside
        }

        fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement { div().into_any_element() }
        fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement { div().into_any_element() }
        fn told(&self, _: Deed, _: &mut App) {}
        fn utc_offset_minutes(&self) -> i32 { 0 }
    }

    fn start(cx: &mut TestAppContext, beside: bool) -> (Rc<Bridge>, WindowHandle<Island>, Rc<Routes>) {
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (bridge, _) = Bridge::new(true);
        let routes = Rc::new(Routes { beside, home: RefCell::default() });
        let host = routes.clone();
        let owner = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        owner.update(cx, |island, window, cx| bridge.begin_home(|_| {}, island, window, cx)).unwrap();
        (bridge, owner, routes)
    }

    #[gpui::test]
    fn hello_opens_passively_once_and_the_tray_can_reopen_it(cx: &mut TestAppContext) {
        let (bridge, owner, routes) = start(cx, false);
        cx.update(|cx| bridge.receive_welcome(Welcome::Hello, Some(owner), cx));
        owner.update(cx, |island, window, cx| {
            assert!(island.is_open());
            assert_eq!(island.active_page().unwrap().as_ref(), HOME);
            island.fold(window, cx);
        }).unwrap();
        cx.update(|cx| bridge.receive_welcome(Welcome::Hello, Some(owner), cx));
        owner.update(cx, |island, window, cx| {
            assert!(!island.is_open());
            bridge.open_home(island, window, cx);
            assert!(island.is_open());
        }).unwrap();
        cx.update(|cx| bridge.receive_welcome(Welcome::Hello, Some(owner), cx));
        assert_eq!(routes.home.take(), [false, true]);
    }

    #[gpui::test]
    fn a_guide_click_in_a_wing_is_not_followed_by_a_second_open(cx: &mut TestAppContext) {
        let (bridge, owner, routes) = start(cx, true);
        owner.update(cx, |island, window, cx| bridge.open_home(island, window, cx)).unwrap();
        cx.update(|cx| bridge.receive_welcome(Welcome::Hello, Some(owner), cx));
        assert_eq!(routes.home.take(), [true]);
        assert!(!owner.update(cx, |island, _, _| island.is_open()).unwrap());
    }

    #[gpui::test]
    fn translated_notes_update_the_board_without_reopening_the_wing(cx: &mut TestAppContext) {
        let (bridge, owner, routes) = start(cx, true);
        let notes = |line: &str| Welcome::Changes(vec![line.to_owned()]);
        cx.update(|cx| bridge.receive_welcome(notes("更新"), Some(owner), cx));
        let board = bridge.board().unwrap();
        let changed = cx.new(|cx| {
            cx.observe(&board, |changed: &mut bool, _, _| *changed = true).detach();
            false
        });
        cx.update(|cx| bridge.receive_welcome(notes("Update"), Some(owner), cx));
        cx.run_until_parked();
        cx.update(|cx| assert!(*changed.read(cx)));
        assert_eq!(routes.home.take(), [false]);
    }

    #[gpui::test]
    fn a_first_card_cannot_replace_the_page_opened_by_a_shortcut(cx: &mut TestAppContext) {
        let (bridge, owner, routes) = start(cx, false);
        owner.update(cx, |island, window, cx| {
            let mut other = bridge.home_entry();
            other.key = "two#page".into();
            island.set_pages(vec![bridge.home_entry(), other], cx);
            island.open_at(Some("two#page"), OpenedBy::Shortcut, window, cx);
        }).unwrap();
        cx.update(|cx| bridge.receive_welcome(Welcome::Changes(vec!["更新".into()]), Some(owner), cx));
        owner.update(cx, |island, _, _| {
            assert!(island.is_open());
            assert_eq!(island.active_page().unwrap().as_ref(), "two#page");
        }).unwrap();
        assert!(routes.home.take().is_empty());
    }

    #[gpui::test]
    fn hiding_home_only_blocks_automatic_opening(cx: &mut TestAppContext) {
        let (bridge, owner, routes) = start(cx, false);
        bridge.tray_layout.borrow_mut().set_hidden(HOME, true);
        cx.update(|cx| bridge.receive_welcome(Welcome::Hello, Some(owner), cx));
        owner.update(cx, |island, window, cx| bridge.open_home(island, window, cx)).unwrap();
        assert_eq!(routes.home.take(), [true]);
    }

    #[gpui::test]
    fn an_edit_in_the_wing_keeps_its_undo_history(cx: &mut TestAppContext) {
        let (bridge, owner, routes) = start(cx, true);
        let board = bridge.board().unwrap();
        cx.update(|cx| {
            board.update(cx, |board, cx| {
                board.set_shown(true, cx);
                board.edit(true, cx);
                board.add("clock", "time", Some(WidgetSize::S), cx).unwrap();
            });
            bridge.receive_welcome(Welcome::Hello, Some(owner), cx);
            board.update(cx, |board, cx| {
                assert!(board.is_editing());
                assert_eq!(board.layout().items.len(), 1);
                board.undo(cx);
                assert!(board.layout().items.is_empty());
            });
        });
        assert!(routes.home.take().is_empty());
    }

    #[gpui::test]
    fn status_updates_and_a_missed_reveal_never_schedule_an_open(cx: &mut TestAppContext) {
        let (bridge, owner, routes) = start(cx, false);
        let pending = |names| Welcome::Pending { stage: Stage::Offline, names, total: 2, details: false };
        for card in [
            Welcome::Failed, Welcome::Safe, Welcome::Storage, Welcome::Idle,
            pending(vec!["one".into(), "two".into()]), pending(vec!["two".into()]),
        ] {
            cx.update(|cx| bridge.receive_welcome(card, Some(owner), cx));
        }
        cx.update(|cx| bridge.receive_welcome(Welcome::Hello, None, cx));
        cx.update(|cx| bridge.receive_welcome(Welcome::Hello, Some(owner), cx));
        assert!(routes.home.take().is_empty());
    }
}
