use app_shell_core::{
    bar::{
        items::{Offered, Placement, Zone, arrange},
        lanes::Side,
        room::WidthMode,
    },
    open::session::OpenedBy,
    pages::start::StartPage,
    place::{Notch, Stage},
    settings::{BarTextAlign, IslandSettings},
};
use gpui::TestAppContext;

use super::{Bench, bench_with, page, trail};
use crate::{CenterEntry, Deed, Island, PageEntry, TrailEntry};

const WIDE: f64 = 600.0;

fn wide() -> IslandSettings {
    IslandSettings {
        bar_mode: WidthMode::Fixed,
        bar_fixed_width: WIDE,
        ..crate::tests::plain()
    }
}

fn silent(key: &'static str) -> TrailEntry {
    TrailEntry {
        text: "".into(),
        ..trail(key, None)
    }
}

fn only_words(key: &'static str) -> TrailEntry {
    TrailEntry {
        icon: None,
        ..trail(key, None)
    }
}

fn at(bench: &mut Bench<'_>, label: &str) -> (f64, f64) {
    let (left, _, right, _) = bench.sides(label).unwrap_or_else(|| panic!("no {label}"));
    (left, right)
}

fn width(bench: &mut Bench<'_>, label: &str) -> f64 {
    let (left, right) = at(bench, label);
    right - left
}

fn put(bench: &mut Bench<'_>, trail: Vec<TrailEntry>) {
    bench.ask(|island, _, cx| island.set_trail(trail, cx));
    bench.wait(1_000);
}

fn change(bench: &mut Bench<'_>, settings: IslandSettings) {
    bench.ask(|island, _, cx| island.set_settings(settings, cx));
    bench.wait(1_000);
}

#[gpui::test]
fn without_words_icons_stay_and_what_has_only_words_takes_no_room(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, crate::tests::plain());
    put(&mut bench, vec![trail("a", None), only_words("b")]);
    let (island, item) = (width(&mut bench, "浮屿"), width(&mut bench, "trail a：some words"));
    assert!(bench.shows("trail b：some words"));
    let quiet = IslandSettings {
        shows_text: false,
        ..crate::tests::plain()
    };
    change(&mut bench, quiet);
    assert!(bench.shows("trail a：some words") && !bench.shows("trail b：some words"));
    assert!(width(&mut bench, "trail a：some words") < item / 2.0);
    assert!(width(&mut bench, "浮屿") < island);
    put(&mut bench, vec![only_words("b")]);
    let alone = width(&mut bench, "浮屿");
    put(&mut bench, Vec::new());
    assert_eq!(width(&mut bench, "浮屿"), alone);
}

#[gpui::test]
fn the_name_stands_before_the_words_and_goes_with_them(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, crate::tests::plain());
    put(&mut bench, vec![trail("a", None)]);
    let plain = width(&mut bench, "浮屿");
    let named = IslandSettings {
        shows_name: true,
        ..crate::tests::plain()
    };
    change(&mut bench, named.clone());
    let (island, item) = (at(&mut bench, "浮屿"), at(&mut bench, "trail a：some words"));
    assert!(island.1 - island.0 > plain + 20.0);
    assert!(item.0 - island.0 > 14.0 + 20.0);
    let quiet = IslandSettings {
        shows_text: false,
        ..named.clone()
    };
    change(&mut bench, quiet.clone());
    let with = at(&mut bench, "浮屿");
    let nameless = IslandSettings {
        shows_name: false,
        ..quiet
    };
    change(&mut bench, nameless);
    assert_eq!(at(&mut bench, "浮屿"), with);
    change(&mut bench, named);
    bench.ask(|island, _, cx| island.set_notch(Some(Notch::real(200.0, 32.0)), cx));
    bench.wait(1_000);
    let with = [
        at(&mut bench, "浮屿"),
        at(&mut bench, "trail a：some words"),
    ];
    change(&mut bench, crate::tests::plain());
    let without = [
        at(&mut bench, "浮屿"),
        at(&mut bench, "trail a：some words"),
    ];
    assert_eq!(with, without);
}

#[gpui::test]
fn words_start_right_behind_what_is_on_the_left(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    put(
        &mut bench,
        vec![silent("a"), trail("b", None), silent("c"), trail("d", None)],
    );
    let island = at(&mut bench, "浮屿");
    let (first, second) = (
        at(&mut bench, "trail b：some words"),
        at(&mut bench, "trail d：some words"),
    );
    assert!((first.0 - island.0 - 14.0).abs() < 1.0);
    assert!((second.0 - first.1 - 10.0).abs() < 1.0);
    let (one, other) = (at(&mut bench, "trail a"), at(&mut bench, "trail c"));
    assert!((island.1 - other.1 - 14.0).abs() < 1.0);
    assert!((other.0 - one.1 - 10.0).abs() < 1.0);

    let left = TrailEntry {
        side: Side::Left,
        rank: 9,
        ..silent("z")
    };
    put(&mut bench, vec![trail("b", None), silent("c"), left]);
    let (mark, words) = (
        at(&mut bench, "trail z"),
        at(&mut bench, "trail b：some words"),
    );
    assert!((mark.0 - island.0 - 14.0).abs() < 1.0);
    assert!((words.0 - mark.1 - 10.0).abs() < 1.0);

    let asked = TrailEntry {
        side: Side::Left,
        ..trail("y", None)
    };
    put(&mut bench, vec![trail("b", None), asked]);
    let (asked, words) = (
        at(&mut bench, "trail y：some words"),
        at(&mut bench, "trail b：some words"),
    );
    assert!(asked.0 < words.0);

    let chosen = IslandSettings {
        bar_items: vec![Placement::new("b", Zone::Right)],
        ..wide()
    };
    change(&mut bench, chosen);
    assert!(at(&mut bench, "trail b：some words").0 > island.0 + WIDE / 2.0);
}

#[gpui::test]
fn many_words_still_leave_room_for_the_rest(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, crate::tests::plain());
    let keys = ["1", "2", "3", "4", "5", "6", "7"];
    let mut items = vec![silent("a")];
    items.extend(keys.map(|key| trail(key, None)));
    put(&mut bench, items);
    let island = at(&mut bench, "浮屿");
    let shown = keys
        .iter()
        .filter(|key| bench.shows(&format!("trail {key}：some words")))
        .count();
    assert!(shown > 0 && shown < keys.len());
    assert!(bench.shows(&format!("还有 {} 项没放下", keys.len() - shown)));
    let icon = at(&mut bench, "trail a");
    assert!(icon.0 > island.0 && icon.1 < island.1);
}

#[gpui::test]
fn words_stay_in_their_wing_beside_a_notch(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, crate::tests::plain());
    bench.ask(|island, _, cx| island.set_notch(Some(Notch::real(200.0, 32.0)), cx));
    put(&mut bench, vec![trail("b", None)]);
    let (left, right) = at(&mut bench, "浮屿");
    assert!(at(&mut bench, "trail b：some words").0 > (left + right) / 2.0);
}

#[gpui::test]
fn words_in_the_middle_stand_between_the_rest(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    let items = || vec![silent("a"), trail("b", None), silent("c")];
    put(&mut bench, items());
    let before = at(&mut bench, "trail b：some words");
    let centered = IslandSettings {
        text_align: BarTextAlign::Center,
        ..wide()
    };
    change(&mut bench, centered.clone());
    let (island, words) = (at(&mut bench, "浮屿"), at(&mut bench, "trail b：some words"));
    let (first, last) = (at(&mut bench, "trail a"), at(&mut bench, "trail c"));
    assert!(words.0 > before.0 && words.1 < first.0 && first.1 < last.0);
    let room = (island.0 + 14.0, first.0 - 10.0);
    assert!(((words.0 - room.0) - (room.1 - words.1)).abs() < 1.0);

    let on_the_left = IslandSettings {
        bar_items: vec![Placement::new("a", Zone::Left)],
        ..centered.clone()
    };
    change(&mut bench, on_the_left);
    let (first, words, last) = (
        at(&mut bench, "trail a"),
        at(&mut bench, "trail b：some words"),
        at(&mut bench, "trail c"),
    );
    assert!(((words.0 - first.1) - (last.0 - words.1)).abs() < 1.0);

    let chosen = IslandSettings {
        bar_items: vec![Placement::new("b", Zone::Right)],
        ..centered
    };
    change(&mut bench, chosen);
    let (words, last) = (at(&mut bench, "trail b：some words"), at(&mut bench, "trail c"));
    let island = at(&mut bench, "浮屿");
    assert!((island.1 - words.1.max(last.1) - 14.0).abs() < 1.0);
    assert!(words.0.min(last.0) > island.0 + WIDE / 2.0);
}

#[gpui::test]
fn what_a_plugin_put_in_the_middle_keeps_its_place(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    let middle = || TrailEntry {
        center: true,
        ..trail("m", None)
    };
    put(&mut bench, vec![middle(), trail("b", None)]);
    let mut looks = Vec::new();
    for text_align in [BarTextAlign::Left, BarTextAlign::Center] {
        let settings = IslandSettings {
            text_align,
            ..wide()
        };
        change(&mut bench, settings);
        let (island, middle) = (at(&mut bench, "浮屿"), at(&mut bench, "trail m：some words"));
        let words = at(&mut bench, "trail b：some words");
        assert!(((middle.0 + middle.1) - (island.0 + island.1)).abs() < 2.0);
        assert!((words.0 - island.0 - 14.0).abs() < 1.0);
        looks.push((middle, words));
    }
    assert_eq!(looks[0], looks[1]);
}

#[gpui::test]
fn a_center_view_stands_on_the_midline_moves_beside_a_notch_and_gives_way_without_more(
    cx: &mut TestAppContext,
) {
    let mut bench = bench_with(cx, wide());
    let entry = CenterEntry {
        key: "p#c".into(),
        plugin: "p".into(),
    };
    bench.ask(|island, _, cx| island.set_center(Some(entry), cx));
    put(&mut bench, vec![silent("a"), trail("b", None)]);
    assert_eq!(
        bench.host.centers.borrow().last().and_then(Option::as_deref),
        Some("p#c"),
    );
    let (island, middle) = (at(&mut bench, "浮屿"), at(&mut bench, "center p#c"));
    let words = at(&mut bench, "trail b：some words");
    assert!(((middle.0 + middle.1) - (island.0 + island.1)).abs() < 2.0);
    assert!((words.0 - island.0 - 14.0).abs() < 1.0 && words.1 < middle.0);

    let narrow = IslandSettings {
        bar_mode: WidthMode::Fixed,
        bar_fixed_width: 220.0,
        shows_more: false,
        ..crate::tests::plain()
    };
    change(&mut bench, narrow);
    assert!(!bench.shows("center p#c"));
    assert!(bench.shows("trail a") && bench.shows("trail b：some words"));
    assert!((width(&mut bench, "浮屿") - 220.0).abs() < 1.0);

    change(&mut bench, crate::tests::plain());
    put(&mut bench, vec![silent("a")]);
    bench.ask(|island, _, cx| island.set_notch(Some(Notch::real(200.0, 32.0)), cx));
    bench.wait(1_000);
    let (island, middle) = (at(&mut bench, "浮屿"), at(&mut bench, "center p#c"));
    assert!(middle.0 >= (island.0 + island.1) / 2.0 + 100.0);

    put(&mut bench, vec![silent("a"), silent("c")]);
    let (island, middle) = (at(&mut bench, "浮屿"), at(&mut bench, "center p#c"));
    assert!(middle.1 <= (island.0 + island.1) / 2.0 - 100.0);

    bench.ask(|island, window, cx| island.plugin_stopped("p", window, cx));
    bench.wait(1_000);
    assert!(!bench.shows("center p#c"));
    assert_eq!(bench.host.centers.borrow().last(), Some(&None));
}

fn ranked(key: &'static str, side: Side, rank: u32) -> TrailEntry {
    TrailEntry { name: "same".into(), side, rank, ..trail(key, None) }
}

#[gpui::test]
fn proposed_places_predict_the_picture_without_changing_its_draft(cx: &mut TestAppContext) {
    let left = |id| Placement::new(id, Zone::Left);
    let saved = vec![left("C")];
    let mut bench = bench_with(cx, IslandSettings { bar_items: saved.clone(), ..wide() });
    let entries = vec![ranked("A", Side::Left, 0), ranked("C", Side::Right, 1), ranked("B", Side::Left, 2)];
    let originals = [
        Offered::new("A", Zone::Left, 0),
        Offered::new("C", Zone::Right, 1),
        Offered::new("B", Zone::Left, 2),
    ];
    bench.ask(|real, _, cx| {
        real.set_trail(entries, cx);
        assert_eq!(real.bar_originals(), originals);
        assert_eq!(real.bar_offers_for(&saved), real.bar_layout().offered);
    });
    bench.cx.update(|_, cx| {
        let picture = Island::picture_of(&bench.island, cx);
        picture.update(cx, |island, cx| {
            let initial = island.bar_layout();
            assert!(initial.measured.is_none() && !initial.drafting);
            let auto = island.bar_offers_for(&[]);
            assert_eq!(auto[1], Offered::new("C", Zone::Left, 131_073));
            for (proposed, expected) in [
                (vec![], ["A", "B", "C"]),
                (vec![left("C")], ["C", "A", "B"]),
                (vec![left("C"), left("A")], ["C", "B", "A"]),
                (vec![left("C"), left("B")], ["C", "B", "A"]),
            ] {
                let before = island.bar_layout();
                let offered = island.bar_offers_for(&proposed);
                assert_eq!(island.bar_originals(), originals);
                assert_eq!(island.bar_offers_for(&[]), auto);
                assert_eq!(island.bar_layout(), before);
                assert_eq!(arrange(&offered, &proposed), expected.map(left));
                island.set_picture_bar_items(Some(proposed), cx);
                let replay = island.bar_layout();
                assert!(replay.drafting && replay.measured.is_none());
                assert_eq!(replay.saved, saved);
                assert_eq!(replay.offered, offered);
                assert_eq!(replay.items, expected.map(left));
            }
            island.set_picture_bar_items(None, cx);
            assert_eq!(island.bar_layout(), initial);
        });
    });
}

#[gpui::test]
fn original_ranks_survive_saturation_hiding_and_overflow(cx: &mut TestAppContext) {
    let hidden = Placement { hidden: true, ..Placement::new("A", Zone::Right) };
    let more = Placement { in_more: true, ..Placement::new("B", Zone::Left) };
    let saved = vec![hidden, more];
    let mut bench = bench_with(cx, IslandSettings { bar_items: saved.clone(), ..wide() });
    put(&mut bench, vec![
        ranked("A", Side::Left, u32::MAX - 1),
        ranked("B", Side::Right, u32::MAX - 7),
        TrailEntry { center: true, ..ranked("M", Side::Right, 2) },
        silent("X"),
    ]);
    bench.ask(|island, _, cx| {
        let before = island.bar_layout();
        let originals = [
            Offered::new("A", Zone::Left, u32::MAX - 1),
            Offered::new("B", Zone::Right, u32::MAX - 7),
            Offered::new("M", Zone::Center, 2),
            Offered::new("X", Zone::Right, 0),
        ];
        assert_eq!(island.bar_originals(), originals);
        assert_eq!(island.bar_offers_for(&saved), originals);
        let auto = island.bar_offers_for(&[]);
        assert_eq!(auto[0], Offered::new("A", Zone::Left, u32::MAX));
        assert_eq!(auto[1], Offered::new("B", Zone::Left, u32::MAX));
        assert_eq!(auto[2..], originals[2..]);
        assert_eq!(island.bar_layout(), before);
        island.set_notch(Some(Notch::real(200.0, 32.0)), cx);
        assert_eq!(island.bar_offers_for(&[]), originals);
    });
}

#[gpui::test]
fn a_draft_uses_new_entries_and_cancel_restores_the_latest_saved_places(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    bench.ask(|real, _, cx| real.set_trail(vec![trail("A", None), trail("B", None)], cx));
    let picture = bench.cx.update(|_, cx| Island::picture_of(&bench.island, cx));
    let draft = vec![Placement::new("B", Zone::Left)];
    bench.cx.update(|_, cx| {
        picture.update(cx, |island, cx| island.set_picture_bar_items(Some(draft.clone()), cx));
    });
    let saved = vec![Placement::new("C", Zone::Center)];
    bench.ask(|real, _, cx| {
        real.set_trail(vec![ranked("C", Side::Right, 4), ranked("B", Side::Left, 7)], cx);
        real.set_settings(IslandSettings { bar_items: saved.clone(), ..wide() }, cx);
    });
    bench.cx.update(|_, cx| {
        let island = picture.read(cx);
        assert_eq!(island.bar_originals(), [
            Offered::new("C", Zone::Right, 4),
            Offered::new("B", Zone::Left, 7),
        ]);
        assert_eq!(island.bar_layout().offered, island.bar_offers_for(&draft));
        assert_eq!(island.bar_offers_for(&[])[1].rank, 65_543);
    });
    bench.ask(|real, _, cx| {
        real.set_settings(IslandSettings { shows_text: false, bar_items: saved.clone(), ..wide() }, cx);
    });
    bench.cx.update(|_, cx| {
        picture.update(cx, |island, cx| {
            assert_eq!(island.bar_offers_for(&[]), island.bar_originals());
            island.set_picture_bar_items(None, cx);
            let restored = island.bar_layout();
            assert!(!restored.drafting);
            assert_eq!(restored.saved, saved);
            assert_eq!(restored.items, arrange(&island.bar_originals(), &saved));
        });
    });
}

#[gpui::test]
fn a_corner_tried_on_the_picture_goes_back_to_the_latest_saved_one(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, IslandSettings { corner_radius: 24.0, ..wide() });
    let picture = bench.cx.update(|_, cx| Island::picture_of(&bench.island, cx));
    let tries = |bench: &mut Bench<'_>, corner: Option<f64>| {
        bench.cx.update(|_, cx| picture.update(cx, |island, cx| {
            let tried = corner.map(|corner_radius| IslandSettings { corner_radius, ..wide() });
            island.try_picture_corner(tried.as_ref(), cx);
            island.settings().corner_radius
        }))
    };
    assert_eq!(tries(&mut bench, Some(8.0)), 8.0);
    assert_eq!(tries(&mut bench, Some(14.0)), 14.0);
    assert_eq!(tries(&mut bench, None), 24.0);
    assert_eq!(tries(&mut bench, Some(8.0)), 8.0);
    bench.ask(|real, _, cx| real.set_settings(IslandSettings { corner_radius: 18.0, ..wide() }, cx));
    assert_eq!(tries(&mut bench, None), 18.0);
}

#[gpui::test]
fn a_floating_island_floats_in_its_picture_so_all_four_corners_show(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, wide());
    let picture = bench.cx.update(|_, cx| Island::picture_of(&bench.island, cx));
    bench.cx.update(|_, cx| picture.update(cx, |island, _| {
        assert!(island.put.hugs_the_top());
        let floating = Stage { attached_edge: None, ..Stage::default() };
        island.put.picture_of(&floating);
        island.put.picture_room(600.0, 300.0);
        assert!(!island.put.hugs_the_top());
        assert!(island.put.spot_of((200.0, 36.0)).1 > 0.0);
        island.put.picture_of(&Stage::default());
        assert_eq!(island.put.spot_of((200.0, 36.0)).1, 0.0);
    }));
}

fn active_settings() -> IslandSettings {
    IslandSettings {
        start: StartPage::Active,
        bar_items: vec![
            Placement::new("A", Zone::Left),
            Placement { hidden: true, ..Placement::new("B", Zone::Left) },
        ],
        ..wide()
    }
}

fn active_bar(cx: &mut TestAppContext, settings: IslandSettings) -> Bench<'_> {
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| {
        island.set_pages(vec![page("a"), page("b"), PageEntry { rank: Some(0), ..page("c") }], cx);
    });
    put(&mut bench, vec![trail("A", Some("a")), trail("B", Some("b"))]);
    bench
}

#[gpui::test]
fn expanding_before_repaint_follows_the_item_on_screen(cx: &mut TestAppContext) {
    let mut bench = active_bar(cx, active_settings());
    assert!(bench.shows("trail A：some words"));
    assert!(!bench.shows("trail B：some words"));
    let mut a = trail("A", Some("a"));
    a.text = "new title".into();
    a.time = Some(app_kit::time_text::Clock::Held(60_000));
    a.progress = Some(app_kit::Amount::Value(0.5));
    bench.ask(|island, window, cx| {
        island.set_trail(vec![trail("B", Some("b")), a], cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.active().as_deref(), Some("a"));
    assert!(!bench.deeds().iter().any(|d| matches!(d, Deed::TrailPressed { .. })));
}

#[gpui::test]
fn a_new_item_source_or_destination_must_be_drawn_first(cx: &mut TestAppContext) {
    let mut bench = active_bar(cx, active_settings());
    for replacement in [
        trail("other", Some("b")),
        TrailEntry { plugin: "other".into(), ..trail("A", Some("a")) },
        trail("A", Some("b")),
    ] {
        bench.ask(|island, window, cx| {
            island.set_trail(vec![replacement, trail("B", Some("b"))], cx);
            island.unfold(OpenedBy::Click, window, cx);
        });
        assert_eq!(bench.active().as_deref(), Some("c"));
        bench.ask(|island, window, cx| island.fold(window, cx));
        put(&mut bench, vec![trail("A", Some("a")), trail("B", Some("b"))]);
    }
    bench.ask(|island, window, cx| {
        island.plugin_stopped("A", window, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn disabling_more_or_hiding_an_item_skips_it_before_repaint(cx: &mut TestAppContext) {
    let mut settings = active_settings();
    settings.bar_items[0].in_more = true;
    let mut bench = active_bar(cx, settings.clone());
    assert_eq!(bench.ask(|island, _, _| island.hidden_count()), 1);
    settings.shows_more = false;
    bench.ask(|island, window, cx| {
        island.set_settings(settings.clone(), cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.active().as_deref(), Some("c"));
    bench.ask(|island, window, cx| island.fold(window, cx));
    settings.bar_items[0].in_more = false;
    settings.bar_items[1].hidden = false;
    change(&mut bench, settings.clone());
    settings.bar_items[0].hidden = true;
    bench.ask(|island, window, cx| {
        island.set_settings(settings, cx);
        island.unfold(OpenedBy::Click, window, cx);
    });
    assert_eq!(bench.active().as_deref(), Some("b"));
}
