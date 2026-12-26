use super::{Canvas, Frame, Ground, Rect, frame, screen, two};
use crate::{
    board::{layout::Setting, size::WidgetSize},
    desktop::{
        GAP,
        arrange::{carried, cleared, landed},
        cards::Cards,
        fit::{fit, usual},
        plan::{Spot, fresh, plan},
        settings::Saved,
    },
};

fn find<'a>(spots: &'a [Spot], id: &str) -> &'a Spot {
    spots.iter().find(|spot| spot.id == id).unwrap()
}

fn inside(ground: &Ground, shown: Frame) -> Rect {
    let canvas = ground.canvas();
    assert!(shown.is_good() && shown.left >= 0.0 && shown.top >= 0.0);
    assert!(shown.right() <= canvas.width && shown.bottom() <= canvas.height);
    let at = ground.pixels(&shown);
    let work = ground.work;
    assert!(at.is_usable() && at.left >= work.left && at.top >= work.top);
    assert!(at.right() <= work.right() && at.bottom() <= work.bottom());
    at
}

#[test]
fn unplugging_the_left_display_keeps_both_cards_in_reach_and_reconnecting_restores_them() {
    let mut main = screen("A", Rect::new(0, 0, 1024, 768), 1.0, true);
    main.work = Rect::new(0, 24, 1024, 680);
    let mut left = screen("B", Rect::new(-1920, -180, 1920, 1080), 1.0, false);
    left.work = Rect::new(-1920, -156, 1920, 1056);
    let resident = frame(32.0, 32.0, 960.0, 624.0);
    let guest = frame(1424.0, 32.0, 480.0, 160.0);
    let mut saved = Saved::default();
    saved.settings.on = true;
    saved.settings.locked = true;
    saved.cards.add("p", "w", main.home(), resident);
    saved.cards.add("p", "w", left.home(), guest);
    let second = &mut saved.cards.items[1];
    second.click_through = true;
    second.revision = 7;
    second
        .settings
        .insert("city".into(), Setting::Text("Paris".into()));
    let original = saved.clone();
    let grounds = [main, left];
    let both = plan(&saved.cards, &grounds);
    assert_eq!(find(&both, "2").ground, 1);
    assert_eq!(
        inside(&grounds[1], find(&both, "2").frame),
        Rect::new(-496, -124, 480, 160)
    );

    let alone = plan(&saved.cards, &grounds[..1]);
    assert_eq!(alone.len(), 2);
    assert!(alone.iter().all(|spot| spot.ground == 0));
    let one = inside(&grounds[0], find(&alone, "1").frame);
    let two = inside(&grounds[0], find(&alone, "2").frame);
    assert_eq!(one, Rect::new(32, 56, 960, 624));
    assert_eq!((two.width, two.height), (480, 160));
    assert!(
        two.left < one.left
            || two.right() > one.right()
            || two.top < one.top
            || two.bottom() > one.bottom()
    );
    assert_eq!(plan(&saved.cards, &grounds[..1]), alone);
    assert_eq!(plan(&saved.cards, &grounds), both);
    assert_eq!(saved, original);
}

#[test]
fn menu_and_dock_offsets_apply_once_and_an_exact_fit_needs_no_margin() {
    let mut main = screen("A", Rect::new(0, 0, 1024, 768), 1.0, true);
    let mut cards = Cards::default();
    let original = frame(32.0, 32.0, 960.0, 624.0);
    cards.add("p", "w", main.home(), original);
    for (work, expected) in [
        (Rect::new(0, 24, 960, 680), Rect::new(0, 56, 960, 624)),
        (Rect::new(64, 24, 960, 744), Rect::new(64, 56, 960, 624)),
        (Rect::new(0, 24, 1024, 624), Rect::new(32, 24, 960, 624)),
        (Rect::new(0, 24, 1024, 680), Rect::new(32, 56, 960, 624)),
    ] {
        main.work = work;
        let shown = plan(&cards, std::slice::from_ref(&main))[0].frame;
        assert_eq!(inside(&main, shown), expected);
    }
    assert_eq!(cards.items[0].frame, original);
}

#[test]
fn only_the_dimension_that_cannot_fit_shrinks_and_the_offered_sizes_still_apply() {
    let mut main = screen("A", Rect::new(0, 0, 1024, 768), 1.0, true);
    let original = frame(32.0, 32.0, 480.0, 160.0);
    let mut cards = Cards::default();
    cards.add("p", "w", main.home(), original);
    let offered = [WidgetSize::S, WidgetSize::W];
    for (width, height, expected) in [
        (493, 165, WidgetSize::W),
        (208, 300, WidgetSize::S),
        (720, 120, WidgetSize::W),
        (1, 1, WidgetSize::S),
        (1024, 680, WidgetSize::W),
    ] {
        main.work = Rect::new(0, 24, width, height);
        let shown = plan(&cards, std::slice::from_ref(&main))[0].frame;
        let at = inside(&main, shown);
        assert_eq!((at.width, at.height), (width.min(480), height.min(160)));
        let made = fit(&shown, &offered);
        assert_eq!(made.size, expected);
        assert!(made.room.0 >= 0.0 && made.room.1 >= 0.0);
        assert!((0.7..=1.15).contains(&made.scale));
    }
    assert_eq!(cards.items[0].frame, original);
}

#[test]
fn an_empty_strip_at_the_edge_beats_overlap_for_existing_and_new_cards() {
    let mut main = screen("A", Rect::new(0, 0, 432, 192), 1.0, true);
    main.work = Rect::new(0, 24, 432, 144);
    let mut cards = Cards::default();
    let first = frame(16.0, 0.0, 208.0, 144.0);
    cards.add("p", "one", main.home(), first);
    cards.add("p", "two", main.home(), first);
    let spots = plan(&cards, std::slice::from_ref(&main));
    assert_eq!(find(&spots, "1").frame, first);
    let last = first.at(224.0, 0.0);
    assert_eq!(find(&spots, "2").frame, last);
    assert_eq!(fresh(WidgetSize::S, &[first], main.canvas()), last);
}

#[test]
fn an_empty_slot_between_off_grid_cards_is_not_mistaken_for_a_full_screen() {
    let canvas = Canvas {
        width: 800.0,
        height: 144.0,
    };
    let left = frame(17.25, 0.0, 208.0, 144.0);
    let right = left.at(433.25, 0.0);
    let made = fresh(WidgetSize::S, &[left, right], canvas);
    assert_eq!((made.left, made.right()), (left.right(), right.left));
    assert_eq!((made.width, made.height), usual(WidgetSize::S));
}

#[test]
fn changing_the_primary_only_moves_guests_even_with_a_negative_origin() {
    let [mut left, mut main] = two();
    let missing = screen("B", Rect::new(3840, 0, 1920, 1080), 1.0, false);
    let mut cards = Cards::default();
    let original = frame(16.0, 16.0, 320.0, 176.0);
    cards.add("p", "guest", missing.home(), original);
    cards.add("p", "resident", left.home(), original);
    let before = plan(&cards, &[left.clone(), main.clone()]);
    assert_eq!(find(&before, "1").ground, 1);
    left.primary = true;
    main.primary = false;
    let grounds = [main, left, missing];
    let after = plan(&cards, &grounds[..2]);
    let guest = find(&after, "1");
    let resident = find(&after, "2");
    assert_eq!((resident.ground, resident.frame), (1, original));
    assert_eq!(guest.ground, 1);
    assert!(inside(&grounds[1], guest.frame).left < 0);
    assert!(!guest.frame.meets(&resident.frame, 0.0));
    let back = plan(&cards, &grounds);
    let restored = find(&back, "1");
    assert_eq!((restored.ground, restored.frame), (2, original));
}

#[test]
fn reusing_the_old_primary_origin_does_not_give_its_guest_the_residents_place() {
    let [mut left, main] = two();
    let mut cards = Cards::default();
    let original = frame(32.0, 32.0, 320.0, 176.0);
    cards.add("p", "guest", main.home(), original);
    cards.add("p", "resident", left.home(), original);
    left.primary = true;
    left.area.left = 0;
    left.work.left = 0;
    let spots = plan(&cards, &[left]);
    assert_eq!(find(&spots, "2").frame, original);
    assert!(!find(&spots, "1").frame.meets(&original, 0.0));
}

#[test]
fn fractional_dpi_keeps_the_last_pixel_inside_even_when_position_and_size_round_up() {
    let mut main = screen("main", Rect::new(-1537, -900, 1537, 900), 1.0, true);
    let mut cards = Cards::default();
    cards.add("p", "one", main.home(), frame(0.0, 0.0, 960.0, 720.0));
    cards.add("p", "two", main.home(), frame(1424.0, 1200.0, 208.0, 144.0));
    for (unit, width, height) in [
        (1.25, 1199, 779),
        (1.5, 1199, 779),
        (1.75, 1199, 779),
        (1.28125, 615, 410),
    ] {
        main.unit = unit;
        main.work = Rect::new(-width, -height, width, height);
        let spots = plan(&cards, std::slice::from_ref(&main));
        assert_eq!(spots.len(), 2);
        assert_eq!(inside(&main, find(&spots, "1").frame), main.work);
        let guest = find(&spots, "2").frame;
        inside(&main, guest);
        assert_eq!((guest.width, guest.height), (208.0, 144.0));
    }
}

#[test]
fn fresh_uses_the_requested_size_when_possible_even_on_a_full_screen() {
    for size in WidgetSize::ALL {
        let (width, height) = usual(size);
        let whole = frame(0.0, 0.0, width, height);
        assert_eq!(fresh(size, &[whole], Canvas { width, height }), whole);
        let tiny = Canvas {
            width: 20.0,
            height: 12.0,
        };
        let full = frame(0.0, 0.0, 20.0, 12.0);
        assert_eq!(fresh(size, &[full], tiny), full);
    }
}

#[test]
fn dropping_and_resizing_do_not_commit_overlap_or_a_smaller_substitute() {
    let canvas = Canvas {
        width: 320.0,
        height: 176.0,
    };
    let whole = frame(0.0, 0.0, 320.0, 176.0);
    let wide = frame(10.0, 10.0, 480.0, 160.0);
    let raw = frame(-60.0, 70.0, 320.0, 176.0);
    assert_eq!(carried(raw, &[], canvas), raw);
    assert_eq!(landed(raw, &[], canvas), Some(whole));
    assert_eq!(cleared(whole, &[], canvas, GAP), Some(whole));
    assert_eq!(landed(raw, &[whole], canvas), None);
    assert_eq!(cleared(whole, &[whole], canvas, GAP), None);
    assert_eq!(landed(wide, &[], canvas), None);
    assert_eq!(cleared(wide, &[], canvas, GAP), None);
}

#[test]
fn broken_work_areas_wait_or_fall_back_to_a_usable_display_without_renumbering_it() {
    let [left, mut main] = two();
    let mut cards = Cards::default();
    let original = frame(32.0, 32.0, 320.0, 176.0);
    cards.add("p", "one", main.home(), original);
    cards.add("p", "new", left.home(), Frame::default());
    for unit in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        main.unit = unit;
        assert!(plan(&cards, std::slice::from_ref(&main)).is_empty());
    }
    main.unit = 1.5;
    main.work.height = 0;
    let grounds = [main, left];
    let spots = plan(&cards, &grounds);
    assert_eq!(spots.len(), 1);
    assert_eq!((spots[0].ground, spots[0].frame), (1, original));
    assert_eq!(cards.items[0].home, grounds[0].home());
    assert_eq!(cards.items[1].frame, Frame::default());
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        for canvas in [
            Canvas {
                width: bad,
                height: 600.0,
            },
            Canvas {
                width: 800.0,
                height: bad,
            },
        ] {
            assert_eq!(fresh(WidgetSize::M, &[], canvas), Frame::default());
            assert_eq!(cleared(original, &[], canvas, GAP), None);
        }
    }
}
