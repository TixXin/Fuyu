use app_kit::{Lang, Theme};
use app_shell_core::board::{
    UNDO_MOST,
    layout::{Layout, Setting},
    size::WidgetSize,
};
use gpui::TestAppContext;

use super::{Bench, bench, kind, layout};
use crate::board::{BoardDeed, words::Word};

const THREE: &[(&str, &str)] = &[("a", "m"), ("b", "m"), ("c", "m")];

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
    bench.keys("space delete secondary-z");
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
    bench.ask(|board, cx| board.set_kinds(vec![kind("a", &["m"])], cx));
    assert_eq!(bench.showing().unwrap()[0].id, "2");
    bench.keys("secondary-z");
    assert_eq!(bench.saved(), [expected]);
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
    bench.cx.deactivate_window();
    bench.redraw();
    assert!(!bench.ask(|board, _| board.is_editing()));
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
