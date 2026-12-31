use std::cell::Cell;

use app_kit::{Motion, Spec, Theme};
use app_shell_core::settings::{IslandSettings, PowerMode};
use app_shell_ui::{Host, Room};
use gpui::{Focusable, Render, Role, TestAppContext, VisualTestContext, WindowHandle, px, size};

use super::*;

fn host(cx: &mut TestAppContext) -> Rc<Bridge> {
    cx.update(|cx| {
        app_kit::install(Theme::new(&Spec::default()), cx);
        cx.set_reduce_motion(false);
    });
    Bridge::new(true).0
}

fn owner(bridge: &Rc<Bridge>, settings: IslandSettings, cx: &mut TestAppContext) -> WindowHandle<Island> {
    let host = bridge.clone();
    cx.add_window(move |_, _| {
        Island::new(host, settings, Default::default(), Room { width: 1000.0, height: 700.0 })
    })
}

fn saver() -> IslandSettings {
    IslandSettings { power_mode: PowerMode::Saver, ..Default::default() }
}

fn kept(bridge: &Bridge, island: WindowHandle<Island>, store: &Preferences, layout: Option<Layout>, cx: &mut TestAppContext) {
    let kept = Kept { glance: None, layout, old: None, done: Default::default(), store: store.clone() };
    island.update(cx, |island, window, cx| {
        bridge.take(Msg::Kept(Box::new(kept)), island, window, cx);
    }).unwrap();
}

fn changes(board: &Entity<Board>, cx: &mut TestAppContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    cx.update(|cx| cx.observe(board, move |_, _| seen.set(seen.get() + 1)).detach());
    count
}

#[gpui::test]
fn welcome_follows_effective_motion_before_loading_and_replaces_the_old_board(cx: &mut TestAppContext) {
    let bridge = host(cx);
    let mut reduced = IslandSettings::default();
    reduced.motion.reduced = true;
    let island = owner(&bridge, reduced.clone(), cx);
    let begin = |cx: &mut TestAppContext| {
        island.update(cx, |island, window, cx| bridge.begin_home(|_| {}, island, window, cx)).unwrap();
        bridge.board().unwrap()
    };
    let old = begin(cx);
    let prior = changes(&old, cx);
    island.update(cx, |island, _, cx| island.set_settings(saver(), cx)).unwrap();
    assert_eq!(prior.get(), 0);
    island.update(cx, |island, _, cx| island.set_settings(Default::default(), cx)).unwrap();
    assert_eq!(prior.get(), 1);
    let current = begin(cx);
    assert_ne!(old.entity_id(), current.entity_id());
    let live = changes(&current, cx);
    island.update(cx, |island, _, cx| island.set_settings(reduced, cx)).unwrap();
    assert_eq!((prior.get(), live.get()), (1, 1));
}

struct Page {
    bridge: Rc<Bridge>,
    picture: bool,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entry = self.bridge.home_entry();
        let room = size(px(760.0), px(200.0));
        if self.picture {
            self.bridge.page_picture(&entry, room, window, cx)
        } else {
            self.bridge.page(&entry, room, window, cx)
        }
    }
}

#[gpui::test]
fn kept_alone_binds_the_board_and_only_its_latest_island_can_update_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let store = Preferences::open(folder.path().join("board.json")).0;
    let bridge = host(cx);
    let old = owner(&bridge, Default::default(), cx);
    kept(&bridge, old, &store, None, cx);
    let board = bridge.board().unwrap();
    let notices = changes(&board, cx);
    old.update(cx, |island, _, cx| island.set_settings(saver(), cx)).unwrap();
    assert_eq!(notices.get(), 1);

    let current = owner(&bridge, Default::default(), cx);
    kept(&bridge, current, &store, Some(Layout::default()), cx);
    assert_eq!(bridge.board().unwrap().entity_id(), board.entity_id());
    assert_eq!(notices.get(), 2);
    kept(&bridge, current, &store, None, cx);
    assert_eq!(notices.get(), 2);
    let picture = Page { bridge: bridge.clone(), picture: true };
    let preview = cx.add_window(move |_, _| picture);
    cx.run_until_parked();
    assert!(bridge.faces.borrow().previews.contains(&preview.window_id()));
    old.update(cx, |island, _, cx| island.set_settings(Default::default(), cx)).unwrap();
    assert_eq!(notices.get(), 2);
    old.update(cx, |_, window, _| window.remove_window()).unwrap();
    current.update(cx, |island, _, cx| island.set_settings(saver(), cx)).unwrap();
    assert_eq!(notices.get(), 3);
}

fn second_card(view: &mut VisualTestContext) -> (f64, f64) {
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    view.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, card) = tree.nodes.iter().find(|(_, node)| {
            node.role() == Role::ListItem && node.label().is_some_and(|label| label.starts_with("second"))
        }).unwrap();
        let bounds = card.bounds().unwrap();
        (bounds.x0, bounds.y0)
    })
}

#[gpui::test]
fn repeated_kept_preserves_the_edit_and_undo_uses_the_owning_islands_motion(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let store = Preferences::open(folder.path().join("board.json")).0;
    let bridge = host(cx);
    let island = owner(&bridge, saver(), cx);
    island.update(cx, |island, window, cx| bridge.begin_home(|_| {}, island, window, cx)).unwrap();
    let board = bridge.board().unwrap();
    kept(&bridge, island, &store, None, cx);
    assert_eq!(bridge.board().unwrap().entity_id(), board.entity_id());
    let mut initial = Layout::default();
    let first = initial.add("one", "first", WidgetSize::S).unwrap();
    initial.add("two", "second", WidgetSize::S).unwrap();
    cx.update(|cx| {
        bridge.home_seen(true, cx);
        board.update(cx, |board, cx| {
            board.set_layout(initial.clone(), cx);
            board.set_kinds(Vec::new(), cx);
            board.inventory(Inventory::Active, false, cx);
            board.welcome(Welcome::Idle, cx);
        });
    });
    let page = Page { bridge: bridge.clone(), picture: false };
    let handle = cx.add_window(move |_, _| page);
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.simulate_resize(size(px(1000.0), px(700.0)));
    view.simulate_accessibility_activation();
    view.run_until_parked();
    view.executor().advance_clock(Motion::STANDARD.base);
    view.update(|window, cx| {
        board.update(cx, |board, cx| board.edit(true, cx));
        window.focus(&board.read(cx).focus_handle(cx), cx);
    });
    let original = second_card(&mut view);
    kept(&bridge, island, &store, None, cx);
    assert_eq!(cx.update(|cx| board.read(cx).layout().clone()), initial);
    cx.update(|cx| board.update(cx, |board, cx| board.remove(&first, cx)));
    assert!(bridge.home_save_pending());
    kept(&bridge, island, &store, Some(initial.clone()), cx);
    assert_eq!(bridge.board().unwrap().entity_id(), board.entity_id());
    assert!(bridge.home_save_pending());
    let shifted = second_card(&mut view);
    assert_ne!(shifted, original);
    assert_eq!(store.get::<Layout>(PART).unwrap().unwrap().items.len(), 1);
    view.update(|window, cx| {
        assert!(board.read(cx).is_editing());
        assert!(board.read(cx).focus_handle(cx).is_focused(window));
        board.update(cx, Board::undo);
        assert_eq!(board.read(cx).layout(), &initial);
    });
    assert_eq!(second_card(&mut view), original);
    cx.update(|cx| board.update(cx, |board, cx| board.remove(&first, cx)));
    assert_eq!(second_card(&mut view), shifted);
    island.update(cx, |island, _, cx| island.set_settings(Default::default(), cx)).unwrap();
    cx.update(|cx| board.update(cx, Board::undo));
    assert_ne!(second_card(&mut view), original);
    island.update(cx, |island, _, cx| island.set_settings(saver(), cx)).unwrap();
    assert_eq!(second_card(&mut view), original);
    assert_eq!(store.get::<Layout>(PART).unwrap().as_ref(), Some(&initial));
}
