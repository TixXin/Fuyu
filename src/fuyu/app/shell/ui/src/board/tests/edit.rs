use app_kit::{Lang, Theme};
use app_shell_core::board::{
    UNDO_MOST,
    layout::{Layout, Setting},
    size::WidgetSize,
};
use gpui::{
    KeyDownEvent, Keystroke, PlatformInput, Role, ScrollDelta, ScrollEvent, TestAppContext, point,
    px, size,
};

use super::{Bench, bench, kind, layout};
use crate::board::{BoardDeed, words::Word};

const THREE: &[(&str, &str)] = &[("a", "m"), ("b", "m"), ("c", "m")];

fn selected(bench: &mut Bench<'_>, id: &str, page: usize) {
    let position = bench.ask(|board, _| {
        assert_eq!(board.page(), page);
        assert_eq!(board.at.as_deref(), Some(id));
        board.layout().index(id).unwrap()
    });
    assert!(bench.nodes().iter().any(|node| {
        node.role() == Role::ListItem
            && node.position_in_set() == Some(position)
            && node.is_selected() == Some(true)
    }));
}

fn repeat(bench: &mut Bench<'_>, key: &'static str) {
    let event = KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: true,
        prefer_character_input: false,
    };
    let propagated = bench.cx.update(|window, cx| {
        window
            .dispatch_event(PlatformInput::KeyDown(event), cx)
            .propagate
    });
    assert!(!propagated);
    bench.redraw();
}

#[gpui::test]
fn holding_delete_or_backspace_never_reaches_the_next_copy(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "m"); 3]);
    bench.edit();
    bench.deeds();
    repeat(&mut bench, "down");
    selected(&mut bench, "2", 0);
    for (key, next) in [("delete", "3"), ("backspace", "1")] {
        bench.keys(key);
        assert_eq!(bench.saved().len(), 1);
        repeat(&mut bench, key);
        repeat(&mut bench, key);
        selected(&mut bench, next, 0);
        assert!(bench.deeds().is_empty());
    }
    bench.keys("delete");
    assert!(bench.order().is_empty());
    assert_eq!(bench.saved().len(), 1);
    repeat(&mut bench, "delete");
    assert!(bench.deeds().is_empty());
    for id in ["1", "3", "2"] {
        bench.keys("secondary-z");
        selected(&mut bench, id, 0);
    }
    assert_eq!(bench.order(), "aaa");
}

const STACK: &[(&str, &str)] = &[("a", "l"), ("b", "m"), ("b", "m")];

fn short_board(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx, STACK);
    bench.ask(|board, cx| board.set_room(size(524.0, 162.0), cx));
    bench.edit();
    bench.deeds();
    bench
}

fn scroll_between_cards(bench: &mut Bench<'_>, down: f32) {
    let middle = bench.ask(|board, _| board.room.width as f32 / 2.0);
    bench.cx.simulate_event(ScrollEvent {
        position: point(px(middle), px(70.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-down))),
        ..ScrollEvent::default()
    });
    bench.redraw();
}

fn visible_top(bench: &mut Bench<'_>, id: &str) {
    selected(bench, id, 0);
    bench.ask(|board, cx| {
        let scene = board.scene(cx);
        let card = scene.cells.iter().find(|cell| cell.id == id).unwrap();
        assert!(card.top >= -0.5);
        assert!(card.top + card.height.min(board.view_height()) <= board.view_height() + 0.5);
    });
}

#[gpui::test]
fn the_first_delete_brings_back_the_scrolled_out_copy_without_saving(cx: &mut TestAppContext) {
    let mut bench = short_board(cx);
    bench.keys("right pagedown");
    bench.ask(|board, cx| {
        assert_eq!(board.at.as_deref(), Some("2"));
        let scene = board.scene(cx);
        let card = scene.cells.iter().find(|cell| cell.id == "2").unwrap();
        assert!(card.top + card.height <= 0.0);
    });
    bench.keys("delete");
    repeat(&mut bench, "delete");
    visible_top(&mut bench, "2");
    assert!(bench.nodes().iter().any(|node| {
        node.role() == Role::Status && node.label() == Some("The b, 2 of 3, 2 by 1")
    }));
    bench.keys("secondary-z");
    assert!(bench.deeds().is_empty());
    update(&mut bench, |next| city(next, "3", "Paris", 2));
    bench.keys("delete");
    repeat(&mut bench, "delete");
    let mut expected = layout(STACK);
    city(&mut expected, "3", "Paris", 2);
    let mut removed = expected.clone();
    removed.remove("2");
    assert_eq!(bench.saved(), [removed]);
    bench.keys("secondary-z");
    visible_top(&mut bench, "2");
    assert_eq!(bench.saved(), [expected]);
}

#[gpui::test]
fn backspace_after_page_up_reveals_the_restored_lower_copy(cx: &mut TestAppContext) {
    let mut bench = short_board(cx);
    bench.keys("right down delete secondary-z");
    visible_top(&mut bench, "3");
    bench.deeds();
    bench.keys("pageup backspace");
    repeat(&mut bench, "backspace");
    visible_top(&mut bench, "3");
    assert!(bench.deeds().is_empty());
    bench.keys("backspace");
    let mut expected = layout(STACK);
    expected.remove("3");
    assert_eq!(bench.saved(), [expected]);
}

#[gpui::test]
fn rolling_back_to_the_card_needs_no_extra_key_but_a_sliver_does(cx: &mut TestAppContext) {
    let mut bench = short_board(cx);
    bench.keys("right");
    scroll_between_cards(&mut bench, 121.0);
    bench.ask(|board, cx| {
        let scene = board.scene(cx);
        let card = scene.cells.iter().find(|cell| cell.id == "2").unwrap();
        assert!((0.0..5.0).contains(&(card.top + card.height)));
    });
    bench.keys("delete");
    visible_top(&mut bench, "2");
    assert!(bench.deeds().is_empty());
    scroll_between_cards(&mut bench, 400.0);
    scroll_between_cards(&mut bench, -400.0);
    bench.keys("delete");
    assert_eq!(bench.saved().len(), 1);
}

#[gpui::test]
fn a_tall_card_scrolled_before_editing_can_be_removed_after_its_name_returns(cx: &mut TestAppContext) {
    let mut bench = short_board(cx);
    bench.keys("escape");
    scroll_between_cards(&mut bench, 400.0);
    bench.keys("f2");
    bench.deeds();
    bench.keys("backspace");
    visible_top(&mut bench, "1");
    assert!(bench.deeds().is_empty());
    bench.keys("backspace");
    let mut expected = layout(STACK);
    expected.remove("1");
    assert_eq!(bench.saved(), [expected]);
}

#[gpui::test]
fn the_keyboard_menu_reveals_the_current_copy_even_after_a_swap(cx: &mut TestAppContext) {
    let mut bench = short_board(cx);
    bench.keys("right");
    update(&mut bench, |next| next.items.swap(1, 2));
    bench.keys("shift-f10");
    assert!(bench.shows("Remove"));
    bench.keys("escape");
    visible_top(&mut bench, "2");
    assert!(bench.deeds().is_empty());
    update(&mut bench, |next| {
        next.remove("2");
    });
    bench.deeds();
    bench.keys("delete");
    assert_eq!(bench.order(), "ab");
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn everything_the_mouse_does_can_be_done_from_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    assert_eq!(bench.here().as_deref(), Some("a"));
    bench.keys("down");
    assert_eq!(bench.here().as_deref(), Some("b"));
    bench.keys("alt-left");
    assert_eq!(
        (bench.order(), bench.here()),
        ("bac".into(), Some("b".into()))
    );
    bench.keys("space");
    assert_eq!(bench.sizes(), "lmm");
    bench.wait(1000);
    bench.keys("delete");
    assert_eq!(
        (bench.order(), bench.here()),
        ("ac".into(), Some("a".into()))
    );
    bench.keys("secondary-z");
    assert_eq!(bench.order(), "bac");
    bench.keys("secondary-z secondary-z secondary-z");
    assert_eq!((bench.order(), bench.sizes()), ("abc".into(), "mmm".into()));
    bench.keys("escape");
    assert!(!bench.ask(|board, _| board.is_editing()));
}

#[gpui::test]
fn a_widget_is_sent_to_a_page_of_its_own_and_back_from_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.keys("alt-pagedown");
    assert_eq!((bench.page(), bench.order()), (1, "bca".into()));
    bench.keys("alt-pageup");
    assert_eq!(bench.page(), 0);
    assert_eq!(bench.ask(|board, _| board.pages()), 1);
}

#[gpui::test]
fn enter_opens_the_menu_of_the_widget_the_arrows_are_on(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.keys("right enter");
    assert!(bench.shows("Remove") && bench.shows("2×2"));
    bench.press("2×2");
    assert_eq!(bench.sizes(), "mml");
}

#[gpui::test]
fn every_change_is_handed_out_to_be_saved(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.keys("space");
    bench.wait(1000);
    bench.keys("delete secondary-z");
    let saved = bench.saved();
    assert_eq!(saved.len(), 3);
    let last = bench.ask(|board, _| board.layout().clone());
    assert_eq!(saved.last(), Some(&last));
}

fn city(layout: &mut Layout, id: &str, name: &str, revision: u64) {
    let at = layout.index(id).unwrap();
    layout.items[at].settings = [("city".into(), Setting::Text(name.into()))].into();
    layout.items[at].revision = revision;
}

fn update(bench: &mut Bench<'_>, change: impl FnOnce(&mut Layout)) {
    bench.ask(|board, cx| {
        let mut next = board.layout().clone();
        change(&mut next);
        board.set_layout(next, cx);
    });
}

#[gpui::test]
fn undo_follows_the_copy_back_even_when_both_pages_survive(cx: &mut TestAppContext) {
    let items = &[("a", "m"), ("a", "m"), ("b", "s"), ("c", "s"), ("d", "m")];
    let mut bench = bench(cx, items);
    let mut original = layout(items);
    original.items[4].new_page = true;
    city(&mut original, "2", "Oslo", 1);
    bench.ask(|board, cx| board.set_layout(original.clone(), cx));
    bench.edit();
    bench.keys("down alt-pagedown");
    selected(&mut bench, "2", 1);
    assert_eq!(bench.ask(|board, _| board.pages()), 2);
    assert_eq!(bench.saved().len(), 1);
    update(&mut bench, |next| city(next, "1", "Kyoto", 2));
    assert!(bench.deeds().is_empty());
    bench.keys("secondary-z");
    selected(&mut bench, "2", 0);
    assert_eq!(bench.ask(|board, _| board.pages()), 2);
    city(&mut original, "1", "Kyoto", 2);
    let deeds = bench.deeds();
    let [BoardDeed::Changed(saved), BoardDeed::Showing(shown)] = deeds.as_slice() else {
        panic!("{deeds:?}");
    };
    assert_eq!(saved, &original);
    let ids: Vec<_> = shown.iter().map(|piece| piece.id.as_ref()).collect();
    assert_eq!(ids, ["1", "2", "3", "4"]);
    bench.keys("up secondary-z");
    selected(&mut bench, "1", 0);
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn undoing_a_resize_finds_the_copy_in_the_current_grid(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "m"); 8]);
    bench.edit();
    bench.keys("right right down");
    selected(&mut bench, "6", 0);
    bench.keys("space");
    selected(&mut bench, "6", 1);
    bench.ask(|board, cx| board.set_room(size(504.0, 250.0), cx));
    bench.keys("pageup");
    selected(&mut bench, "1", 0);
    bench.keys("secondary-z");
    selected(&mut bench, "6", 1);
    assert_eq!(bench.sizes(), "mmmmmmmm");
    bench.ask(|board, cx| board.set_room(size(760.0, 250.0), cx));
    selected(&mut bench, "6", 0);
    assert_eq!(bench.saved().len(), 2);
}

#[gpui::test]
fn undo_reveals_the_restored_row_after_leaving_the_page(cx: &mut TestAppContext) {
    let items = &[("a", "l"), ("b", "m"), ("b", "m"), ("c", "s"), ("d", "m")];
    let mut bench = bench(cx, items);
    update(&mut bench, |layout| layout.items[4].new_page = true);
    bench.ask(|board, cx| board.set_room(size(560.0, 190.0), cx));
    bench.edit();
    bench.keys("right down delete");
    bench.ask(|board, cx| board.turn_to(1, cx));
    selected(&mut bench, "5", 1);
    update(&mut bench, |next| city(next, "2", "Lima", 1));
    bench.cx.update(|_, cx| {
        Theme::new(&app_kit::Spec {
            lang: Lang::En,
            font_scale: 1.25,
            ..Default::default()
        })
        .install(cx);
    });
    bench.deeds();
    bench.keys("secondary-z");
    selected(&mut bench, "3", 0);
    bench.ask(|board, cx| {
        let scene = board.scene(cx);
        let card = scene.cells.iter().find(|cell| cell.id == "3").unwrap();
        assert!(board.down > 0.0 && card.top >= 0.0);
        assert!(card.top + card.height <= board.view_height() + 0.5);
    });
    let saved = bench.saved();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].item("2").unwrap().revision, 1);
}

#[gpui::test]
fn a_reorder_and_its_undo_do_not_change_which_widgets_are_showing(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.deeds();
    bench.keys("down alt-right home secondary-z");
    selected(&mut bench, "2", 0);
    let mut moved = layout(THREE);
    moved.items.swap(1, 2);
    assert_eq!(
        bench.deeds(),
        [BoardDeed::Changed(moved), BoardDeed::Changed(layout(THREE))]
    );
}

#[gpui::test]
fn two_undos_keep_updates_to_each_copy_even_between_undos(cx: &mut TestAppContext) {
    let copies = &[("a", "m"), ("a", "m")];
    let mut bench = bench(cx, copies);
    bench.edit();
    bench.keys("alt-right space");
    assert_eq!(bench.sizes(), "ml");
    assert_eq!(bench.saved().len(), 2);
    update(&mut bench, |next| city(next, "1", "Oslo", 1));
    update(&mut bench, |next| city(next, "2", "Tokyo", 1));
    assert!(bench.deeds().is_empty());
    bench.keys("secondary-z");
    let mut expected = layout(copies);
    city(&mut expected, "1", "Oslo", 1);
    city(&mut expected, "2", "Tokyo", 1);
    expected.items.swap(0, 1);
    assert_eq!(bench.saved(), [expected.clone()]);
    update(&mut bench, |next| city(next, "1", "Rome", 2));
    update(&mut bench, |next| city(next, "2", "Tokyo", 2));
    assert!(bench.deeds().is_empty());
    bench.keys("secondary-z secondary-z");
    expected.items.swap(0, 1);
    city(&mut expected, "1", "Rome", 2);
    city(&mut expected, "2", "Tokyo", 2);
    assert_eq!(bench.saved(), [expected]);
    bench.keys("delete");
    assert_eq!(bench.saved()[0].items[0].id, "2");
}

#[gpui::test]
fn restoring_a_removed_copy_keeps_the_page_break_and_the_other_update(cx: &mut TestAppContext) {
    let copies = &[("a", "m"), ("a", "m")];
    let mut bench = bench(cx, copies);
    bench.edit();
    bench.keys("alt-pagedown");
    assert_eq!(bench.page(), 1);
    update(&mut bench, |next| city(next, "1", "Lima", 1));
    bench.wait(1000);
    bench.keys("delete");
    assert_eq!(bench.saved().len(), 2);
    update(&mut bench, |next| city(next, "2", "Kyoto", 1));
    bench.ask(|board, cx| board.set_kinds(Vec::new(), cx));
    assert_eq!(bench.showing(), Some(Vec::new()));
    bench.keys("secondary-z");
    let mut expected = layout(copies);
    city(&mut expected, "1", "Lima", 1);
    city(&mut expected, "2", "Kyoto", 1);
    let mut split = expected.clone();
    split.items.swap(0, 1);
    split.items[1].new_page = true;
    assert_eq!(bench.deeds(), [BoardDeed::Changed(split)]);
    selected(&mut bench, "1", 1);
    bench.ask(|board, cx| board.set_kinds(vec![kind("a", &["m"])], cx));
    assert_eq!(bench.showing().unwrap()[0].id, "1");
    assert!(bench.shows("The a, 2 of 2, 2 by 1"));
    bench.keys("pageup");
    assert_eq!(bench.showing().unwrap()[0].id, "2");
    assert!(bench.shows("The a, 1 of 2, 2 by 1"));
    bench.keys("secondary-z");
    selected(&mut bench, "1", 0);
    assert_eq!(bench.saved(), [expected]);
}

#[gpui::test]
fn undo_add_returns_to_the_previous_copy_or_its_neighbour(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.keys("down");
    let add = |bench: &mut Bench<'_>| bench.ask(|board, cx| board.add("maker", "a", None, cx));
    assert_eq!(add(&mut bench).as_deref(), Some("4"));
    bench.keys("home secondary-z");
    selected(&mut bench, "2", 0);
    update(&mut bench, |layout| {
        layout.remove("2");
    });
    assert_eq!(add(&mut bench).as_deref(), Some("5"));
    bench.keys("secondary-z");
    selected(&mut bench, "3", 0);
    update(&mut bench, |layout| layout.items.clear());
    assert_eq!(add(&mut bench).as_deref(), Some("6"));
    bench.keys("secondary-z");
    assert!(bench.order().is_empty());
    assert_eq!(bench.page(), 0);
    assert!(bench.ask(|board, _| board.at.is_none()));
    assert_eq!(bench.saved().len(), 6);
    bench.keys("secondary-z");
    assert!(bench.deeds().is_empty());
}

#[gpui::test]
fn undoing_an_addition_does_not_reuse_the_id_or_restore_a_cleared_setting(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "s")]);
    bench.edit();
    update(&mut bench, |next| city(next, "1", "Lima", 1));
    let add = |bench: &mut Bench<'_>| bench.ask(|board, cx| board.add("maker", "a", None, cx));
    assert_eq!(add(&mut bench).as_deref(), Some("2"));
    update(&mut bench, |next| {
        next.items[0].settings.clear();
        next.items[0].revision = 2;
        city(next, "2", "Oslo", 1);
    });
    bench.keys("secondary-z");
    let mut expected = layout(&[("a", "s")]);
    expected.made = 2;
    expected.items[0].revision = 2;
    assert_eq!(bench.saved().last(), Some(&expected));
    assert_eq!(add(&mut bench).as_deref(), Some("3"));
    assert!(bench.saved()[0].items[1].settings.is_empty());
}

#[gpui::test]
fn an_old_or_conflicting_revision_cannot_replace_a_new_setting(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    update(&mut bench, |next| city(next, "1", "Tokyo", 2));
    for revision in [1, 2] {
        bench.keys("space");
        let saved = bench.saved().pop().unwrap();
        update(&mut bench, |next| city(next, "1", "Oslo", revision));
        bench.keys("secondary-z");
        assert!(bench.deeds().is_empty());
        assert_eq!(bench.ask(|board, _| board.layout().clone()), saved);
    }
}

#[gpui::test]
fn replacing_a_layout_or_an_instance_retires_its_undo_history(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    let changes: [fn(&mut Layout); 5] = [
        |next| next.items.swap(0, 1),
        |next| next.items[1].new_page = true,
        |next| next.items[0].size = WidgetSize::S,
        |next| next.made += 1,
        |next| next.items.clear(),
    ];
    for replace in changes {
        bench.ask(|board, cx| board.set_layout(layout(THREE), cx));
        bench.keys("home alt-right");
        let mut replaced = bench.saved().pop().unwrap();
        replace(&mut replaced);
        bench.ask(|board, cx| board.set_layout(replaced.clone(), cx));
        bench.keys("secondary-z");
        assert!(bench.saved().is_empty());
        assert_eq!(bench.ask(|board, _| board.layout().clone()), replaced);
    }
}

#[gpui::test]
fn replacing_any_part_of_the_identity_cannot_inherit_settings(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    for (id, plugin, widget) in [("2", "other", "b"), ("2", "maker", "d"), ("x", "maker", "b")] {
        let mut start = layout(THREE);
        city(&mut start, "2", "Oslo", 3);
        bench.ask(|board, cx| board.set_layout(start, cx));
        bench.keys("home alt-right");
        let mut replaced = layout(THREE);
        replaced.items.swap(0, 1);
        let item = &mut replaced.items[0];
        item.id = id.into();
        item.plugin = plugin.into();
        item.widget = widget.into();
        bench.ask(|board, cx| board.set_layout(replaced.clone(), cx));
        bench.keys("secondary-z");
        assert_eq!(bench.saved().len(), 1);
        assert_eq!(bench.ask(|board, _| board.layout().clone()), replaced);
    }
}

#[gpui::test]
fn a_repaired_id_never_claims_the_settings_of_an_existing_copy(cx: &mut TestAppContext) {
    let copies = &[("a", "m"), ("a", "m")];
    let mut bench = bench(cx, copies);
    bench.edit();
    update(&mut bench, |next| city(next, "2", "Oslo", 3));
    bench.keys("space");
    update(&mut bench, |next| {
        next.made = 1;
        next.items[1] = next.items[0].clone();
    });
    bench.keys("secondary-z");
    assert_eq!(bench.saved().len(), 1);
    let repaired = bench.ask(|board, _| board.layout().clone());
    assert_eq!(repaired.items[1].id, "3");
    assert!(repaired.items[1].settings.is_empty());
}

#[gpui::test]
fn updates_neither_extend_the_undo_limit_nor_carry_history_into_the_next_edit(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.ask(|board, cx| {
        for _ in 0..=UNDO_MOST {
            board.next_size("1", cx);
        }
    });
    assert_eq!(bench.saved().len(), UNDO_MOST + 1);
    update(&mut bench, |next| city(next, "1", "Paris", 1));
    bench.ask(|board, cx| {
        for _ in 0..=UNDO_MOST {
            board.undo(cx);
        }
    });
    let saved = bench.saved();
    assert_eq!(saved.len(), UNDO_MOST);
    assert!(saved.iter().all(|layout| layout.items[0].revision == 1));
    bench.keys("space escape f2 secondary-z");
    assert_eq!(bench.saved().len(), 1);
}

#[gpui::test]
fn adding_uses_the_kind_that_was_shown_even_after_the_catalog_changes(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[]);
    bench.edit();
    bench.press("Add widget");
    bench.ask(|board, cx| board.set_kinds(vec![kind("b", &["s"]), kind("a", &["s"])], cx));
    bench.press("The a");
    assert_eq!(bench.order(), "a");
    bench.press("Add widget");
    let other = super::WidgetKind { plugin: "other".into(), ..kind("b", &["s"]) };
    bench.ask(|board, cx| board.set_kinds(vec![other], cx));
    bench.press("The b");
    assert_eq!(bench.order(), "a");
}

#[gpui::test]
fn the_same_widget_can_be_added_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "s")]);
    bench.edit();
    bench.press("Add widget");
    let at = bench.middle_for("The a", Some(gpui::Role::MenuItem));
    bench.cx.simulate_click(at, gpui::Modifiers::default());
    bench.redraw();
    assert_eq!((bench.order(), bench.sizes()), ("aa".into(), "sm".into()));
    let ids = bench.ask(|board, _| {
        let items = board.layout().items.iter();
        items.map(|item| item.id.clone()).collect::<Vec<_>>()
    });
    assert_eq!(ids, ["1", "2"]);
    assert_eq!(bench.here().as_deref(), Some("a"));
    selected(&mut bench, "2", 0);
    bench.ask(|board, cx| board.set_room(size(504.0, 162.0), cx));
    bench.keys("shift-f10");
    bench.keys("a right");
    assert!(bench.nodes().iter().any(|node| {
        node.role() == Role::MenuItem && node.label() == Some("The a")
    }));
    bench.keys("enter");
    assert_eq!((bench.order(), bench.sizes()), ("aaa".into(), "smm".into()));
    selected(&mut bench, "3", 1);
    bench.keys("secondary-z");
    selected(&mut bench, "2", 0);
    bench.keys("space");
    assert_eq!(bench.sizes(), "sl");
}

#[gpui::test]
fn the_buttons_on_a_widget_move_resize_and_remove_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.press("Move later: The a");
    assert_eq!(bench.order(), "bac");
    bench.press("Size: The a");
    assert_eq!(bench.sizes(), "mlm");
    bench.press("Remove: The b");
    assert_eq!(bench.order(), "ac");
    assert!(bench.shows("Removed The b"));
    bench.press("Undo");
    assert_eq!(bench.order(), "bac");
    selected(&mut bench, "2", 0);
    bench.keys("secondary-z");
    selected(&mut bench, "1", 0);
    assert_eq!(bench.sizes(), "mmm");
}

#[gpui::test]
fn a_widget_with_one_size_stays_at_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "m")]);
    bench.ask(|board, cx| board.set_kinds(vec![kind("a", &["m"])], cx));
    bench.edit();
    bench.keys("space");
    assert_eq!(bench.sizes(), "m");
    assert!(bench.saved().is_empty());
}

#[gpui::test]
fn the_grid_keeps_its_columns_while_being_edited(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    let before = bench.ask(|board, _| board.grid());
    bench.edit();
    let after = bench.ask(|board, _| board.grid());
    assert_eq!((after.columns, after.rows), (before.columns, before.rows));
    assert!(after.scale < before.scale);
}

#[gpui::test]
fn leaving_the_window_or_hiding_the_board_ends_the_editing(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.deeds();
    bench.ask(|board, cx| board.set_shown(false, cx));
    assert!(bench.deeds().contains(&BoardDeed::Editing(false)));
    bench.ask(|board, cx| board.edit(true, cx));
    assert!(!bench.ask(|board, _| board.is_editing()));
    bench.ask(|board, cx| board.set_shown(true, cx));
    bench.cx.update(|window, _| window.activate_window());
    bench.edit();
    bench.keys("down delete");
    assert_eq!(bench.saved().len(), 1);
    bench.cx.deactivate_window();
    bench.redraw();
    assert!(!bench.ask(|board, _| board.is_editing()));
    bench.ask(|board, cx| board.undo(cx));
    assert_eq!(bench.order(), "ac");
    assert!(bench.saved().is_empty());
}

#[gpui::test]
fn the_settings_of_one_copy_are_asked_for_by_its_id(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[("a", "m"), ("a", "m")]);
    let able = super::WidgetKind {
        settings: true,
        ..kind("a", &["m"])
    };
    bench.ask(|board, cx| board.set_kinds(vec![able], cx));
    bench.edit();
    bench.keys("down enter");
    bench.press("Widget settings");
    assert!(
        bench
            .deeds()
            .contains(&BoardDeed::Settings { id: "2".into() })
    );
}

#[gpui::test]
fn an_empty_board_being_edited_has_one_way_to_add_and_no_word_on_dragging(cx: &mut TestAppContext) {
    let mut bench = bench(cx, &[]);
    bench.edit();
    let adding = bench
        .labels()
        .iter()
        .filter(|label| *label == "Add widget")
        .count();
    assert_eq!(adding, 1);
    let hint = Word::EditHint.text(Lang::En);
    let theme = bench.cx.update(|_, cx| Theme::of(cx));
    let said = bench.ask(move |board, cx| {
        let scene = board.scene(cx);
        board.status(&scene, &theme)
    });
    assert_ne!(said.as_ref(), hint);
}

#[gpui::test]
fn the_menu_and_the_help_name_the_keys_of_this_system(cx: &mut TestAppContext) {
    let mut bench = bench(cx, THREE);
    bench.edit();
    bench.keys("right enter");
    let mac = cfg!(target_os = "macos");
    let nodes = bench.nodes();
    let drawn = |label: &str| {
        let node = nodes.iter().find(|node| node.label() == Some(label));
        node.and_then(|node| node.keyboard_shortcut())
    };
    assert_eq!(
        [drawn("Move earlier"), drawn("Remove")],
        [
            Some(if mac { "⌥←" } else { "Alt+Left" }),
            Some(if mac { "⌦" } else { "Delete" })
        ]
    );
    let told = |lang| crate::board::words::keys(lang);
    assert!(told(app_kit::Lang::En).contains(if mac { "⌘ with Z" } else { "Ctrl with Z" }));
    assert!(told(app_kit::Lang::Zh).contains(if mac { "⌥ 加方向键" } else { "Alt 加方向键" }));
}

struct HostedBoard {
    board: gpui::Entity<crate::board::Board>,
    input: gpui::Entity<app_kit::input::Input>,
}

impl gpui::Render for HostedBoard {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement, Styled, div};
        let board = self.board.clone();
        let adjust = app_kit::button::Button::new("adjust", "Adjust layout").on_press(move |_, cx| {
            board.update(cx, |board, cx| board.edit(true, cx));
        });
        app_kit::stage(
            Theme::of(cx),
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(div().flex().child(adjust).child(self.input.clone()))
                .child(self.board.clone()),
        )
    }
}

fn hosted_board<'a>(cx: &'a mut TestAppContext, items: &[(&str, &str)]) -> (gpui::Entity<HostedBoard>, &'a mut gpui::VisualTestContext) {
    use gpui::{AppContext, Focusable};
    cx.update(|cx| {
        app_kit::install(Theme::new(&app_kit::Spec { lang: Lang::En, ..Default::default() }), cx);
    });
    let layout = layout(items);
    let (hosted, view) = cx.add_window_view(move |window, cx| {
        let host = std::rc::Rc::new(super::Told::default());
        let board = cx.new(|cx| {
            let mut board = crate::board::Board::new(host, layout, window, cx);
            board.set_room(size(760.0, 250.0), cx);
            board.set_kinds(["a", "b"].map(|name| kind(name, &["s", "m"])).into(), cx);
            board
        });
        let input = cx.new(|cx| {
            let spec = app_kit::input::InputSpec { name: "Search".into(), ..Default::default() };
            app_kit::input::Input::new(spec, window, cx)
        });
        let _ = board.focus_handle(cx);
        HostedBoard { board, input }
    });
    view.simulate_resize(size(px(1000.0), px(700.0)));
    view.simulate_accessibility_activation();
    view.executor().advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    (hosted, view)
}

fn middle_node(view: &mut gpui::VisualTestContext, label: &str, role: Option<Role>) -> gpui::Point<gpui::Pixels> {
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    view.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, node) = tree.nodes.iter().find(|(_, node)| {
            node.label() == Some(label) && role.is_none_or(|role| node.role() == role)
        }).unwrap();
        let bounds = node.bounds().unwrap();
        let scale = f64::from(window.scale_factor());
        point(
            px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
            px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
        )
    })
}

#[gpui::test]
fn removing_from_the_context_menu_returns_focus_for_first_undo(cx: &mut TestAppContext) {
    let (hosted, view) = hosted_board(cx, &[("a", "m")]);
    let board = hosted.read_with(view, |hosted, _| hosted.board.clone());

    let adjust = middle_node(view, "Adjust layout", Some(Role::Button));
    view.simulate_click(adjust, gpui::Modifiers::default());
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.is_editing()));
    assert!(!view.update(|window, cx| board.read(cx).focus.is_focused(window)));

    let card = middle_node(view, "The a, 1 of 1, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(card, gpui::MouseButton::Right, gpui::Modifiers::default());
    view.run_until_parked();
    let remove = middle_node(view, "Remove", Some(Role::MenuItem));
    view.simulate_click(remove, gpui::Modifiers::default());
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.layout().items.is_empty()));
    assert!(view.update(|window, cx| board.read(cx).focus.is_focused(window)));

    view.simulate_keystrokes("secondary-z");
    view.run_until_parked();
    assert_eq!(board.read_with(view, |board, _| board.layout().items.len()), 1);

    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    let card = middle_node(view, "The a, 1 of 1, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(card, gpui::MouseButton::Right, gpui::Modifiers::default());
    view.run_until_parked();
    let remove = middle_node(view, "Remove", Some(Role::MenuItem));
    view.simulate_click(remove, gpui::Modifiers::default());
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.layout().items.is_empty()));
    view.simulate_keystrokes("secondary-z");
    view.run_until_parked();
    assert_eq!(board.read_with(view, |board, _| board.layout().items.len()), 1);
}

#[gpui::test]
fn removing_from_the_context_menu_does_not_steal_focus_from_an_input(cx: &mut TestAppContext) {
    use gpui::Focusable;
    let (hosted, view) = hosted_board(cx, &[("a", "m"), ("b", "m")]);
    let (board, input) = hosted.read_with(view, |hosted, _| (hosted.board.clone(), hosted.input.clone()));
    view.update(|_, cx| board.update(cx, |board, cx| board.edit(true, cx)));
    view.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    view.run_until_parked();
    assert!(view.update(|window, cx| input.focus_handle(cx).is_focused(window)));

    let card = middle_node(view, "The a, 1 of 2, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(card, gpui::MouseButton::Right, gpui::Modifiers::default());
    view.run_until_parked();
    let remove = middle_node(view, "Remove", Some(Role::MenuItem));
    view.simulate_click(remove, gpui::Modifiers::default());
    view.run_until_parked();
    assert_eq!(board.read_with(view, |board, _| board.layout().items.len()), 1);
    assert!(view.update(|window, cx| input.focus_handle(cx).is_focused(window)));
    assert!(!view.update(|window, cx| board.read(cx).focus.is_focused(window)));

    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    let second = middle_node(view, "The b, 1 of 1, 2 by 1", Some(Role::ListItem));
    view.simulate_mouse_down(second, gpui::MouseButton::Right, gpui::Modifiers::default());
    view.run_until_parked();
    view.update(|window, cx| {
        input.update(cx, |input, cx| input.focus(window, cx));
        board.update(cx, |board, cx| board.picked(&"remove".into(), window, cx));
    });
    view.run_until_parked();
    assert!(board.read_with(view, |board, _| board.layout().items.is_empty()));
    assert!(view.update(|window, cx| input.focus_handle(cx).is_focused(window)));
    assert!(!view.update(|window, cx| board.read(cx).focus.is_focused(window)));
}
