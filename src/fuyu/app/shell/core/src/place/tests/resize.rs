use crate::place::resize::*;
use crate::place::Edge;

const WIDTH: Limits = Limits {
    least: 480.0,
    most: 1_600.0,
};
const HEIGHT: Limits = Limits {
    least: 240.0,
    most: 800.0,
};

fn limits(least: f64, most: f64) -> Limits {
    Limits { least, most }
}

fn values(detents: &[Detent]) -> Vec<f64> {
    detents.iter().map(|detent| detent.at).collect()
}

fn named(detents: &[Detent]) -> Vec<(Stop, f64)> {
    let named = |detent: &Detent| (detent.stop, detent.at);
    detents.iter().map(named).collect()
}

#[test]
fn width_stops_stay_inside_the_limits_and_keep_the_usual_width() {
    let detents = width_detents(800.0, WIDTH);
    assert_eq!(values(&detents), [480.0, 640.0, 800.0, 1_040.0, 1_600.0]);
    assert_eq!(detents[2].stop, Stop::Usual);
    let narrow = width_detents(620.0, limits(480.0, 650.0));
    assert_eq!(named(&narrow), [(Stop::Least, 480.0), (Stop::Usual, 620.0)]);
    let small = values(&width_detents(560.0, limits(480.0, 700.0)));
    assert!(small.iter().all(|at| (480.0..=700.0).contains(at)));
}

#[test]
fn height_and_bar_stops_never_leave_their_ranges() {
    let height = height_detents(386.0, limits(240.0, 500.0));
    assert_eq!(values(&height), [240.0, 386.0, 500.0]);
    let bar = bar_detents(limits(-60.0, 180.0));
    assert_eq!(values(&bar), [-60.0, 0.0, 60.0, 120.0, 180.0]);
}

#[test]
fn the_wing_beside_a_notch_has_stops_of_its_own() {
    let wing = wing_detents(100.0, limits(100.0, 170.0));
    let whole = [
        (Stop::Usual, 100.0),
        (Stop::Wider, 130.0),
        (Stop::Most, 170.0),
    ];
    assert_eq!(named(&wing), whole);
    let short = wing_detents(100.0, limits(100.0, 120.0));
    assert_eq!(values(&short), [100.0, 120.0]);
}

#[test]
fn a_size_is_pulled_to_the_nearest_stop_only_from_close_by() {
    let detents = width_detents(800.0, WIDTH);
    assert_eq!(snap(806.0, &detents), (800.0, Some(Stop::Usual)));
    assert_eq!(snap(815.0, &detents), (815.0, None));
    assert_eq!(snap(645.0, &detents), (640.0, Some(Stop::Compact)));
}

#[test]
fn presets_snap_both_sides_at_once_and_fit_small_screens() {
    let presets = panel_presets((800.0, 386.0), WIDTH, HEIGHT);
    let sizes = [PresetSize::Compact, PresetSize::Usual, PresetSize::Large];
    assert_eq!(presets.map(|preset| preset.size), sizes);
    let near = snap_preset(1_050.0, 548.0, &presets);
    assert_eq!(near.map(|preset| preset.size), Some(PresetSize::Large));
    assert_eq!(snap_preset(1_100.0, 548.0, &presets), None);
    let small = panel_presets((800.0, 386.0), limits(480.0, 700.0), limits(240.0, 420.0));
    assert_eq!((small[2].width, small[2].height), (700.0, 420.0));
    assert_eq!((small[1].width, small[1].height), (700.0, 386.0));
}

#[test]
fn only_the_usual_size_and_the_nearest_stop_are_marked() {
    let detents = width_detents(800.0, WIDTH);
    let marked = |value| {
        let guides = detent_guides(value, &detents);
        guides.iter().map(|guide| (guide.of.stop, guide.strength, guide.on)).collect::<Vec<_>>()
    };
    assert_eq!(marked(900.0), [(Stop::Usual, 0.55, false)]);
    assert_eq!(marked(800.0), [(Stop::Usual, 0.55, true)]);
    assert_eq!(marked(980.0), [(Stop::Usual, 0.55, false), (Stop::Wide, 0.5, false)]);
    assert_eq!(marked(1_010.0), [(Stop::Usual, 0.55, false), (Stop::Wide, 1.0, false)]);
    assert_eq!(marked(1_040.0), [(Stop::Usual, 0.55, false), (Stop::Wide, 1.0, true)]);
    let presets = panel_presets((800.0, 386.0), WIDTH, HEIGHT);
    let shown = |width, height| preset_guides(width, height, &presets).iter().map(|guide| (guide.of.size, guide.on)).collect::<Vec<_>>();
    assert_eq!(shown(900.0, 450.0), [(PresetSize::Usual, false)]);
    assert_eq!(shown(1_040.0, 560.0), [(PresetSize::Usual, false), (PresetSize::Large, true)]);
}

#[test]
fn the_grab_the_corners_and_the_edges_of_a_panel_keep_apart() {
    let at = |x, y, flipped| panel_zone((x, y), (800.0, 400.0), flipped);
    let grab = at(400.0, 390.0, false);
    assert_eq!((grab.near, grab.edge), (vec![Handle::Grab], None));
    assert_eq!(at(400.0, 396.0, false).edge, None);
    assert_eq!(at(200.0, 396.0, false).edge, Some(Handle::Free));
    assert_eq!(at(4.0, 200.0, false).edge, Some(Handle::Left));
    assert_eq!(at(796.0, 200.0, false).edge, Some(Handle::Right));
    assert_eq!(at(4.0, 390.0, false).edge, None);
    let left = at(20.0, 380.0, false).near;
    assert!(left.contains(&Handle::LeftCorner));
    let right = at(780.0, 380.0, false).near;
    assert!(right.contains(&Handle::RightCorner));
    assert_eq!(at(400.0, 200.0, false), Zone::default());
    assert_eq!(at(200.0, 4.0, true).edge, Some(Handle::Free));
    assert_eq!(at(400.0, 380.0, true), Zone::default());
}

#[test]
fn the_middle_grip_only_takes_its_part_of_the_free_edge() {
    let size = (800.0, 320.0);
    for (flipped, edge, other, hint) in [(false, 315.0, 5.0, 300.0), (true, 5.0, 315.0, 20.0)] {
        let grips = Grips::Panel { flipped, wall: None, both: false };
        let hit = |x, y| grips.hit((x, y), size);
        for x in [26.0, 200.0, 344.0, 456.0, 773.5] {
            assert_eq!(hit(x, edge), Some(Handle::Free));
            assert_eq!(hit(x, other), None);
        }
        assert_eq!(hit(369.5, edge), Some(Handle::Free));
        for x in [370.0, 400.0, 429.5] {
            assert_eq!(hit(x, edge), Some(Handle::Grab));
        }
        assert_eq!(hit(430.0, edge), Some(Handle::Free));
        assert_eq!(hit(400.0, other), None);
        assert!(panel_zone((400.0, hint), size, flipped).near.contains(&Handle::Grab));
        assert_eq!(hit(400.0, hint), None);
        assert_eq!(hit(40.0, hint), None);
        assert_eq!(hit(25.5, edge), Some(Handle::LeftCorner));
        assert_eq!(hit(774.0, edge), Some(Handle::RightCorner));
        assert_eq!(hit(18.0, other), None);
        assert_eq!(hit(782.0, other), None);
        for outside in [(-1.0, edge), (800.0, edge), (400.0, -1.0), (400.0, 320.0)] {
            assert_eq!(grips.hit(outside, size), None);
        }
    }
}

#[test]
fn each_grip_owns_its_boundary_and_a_wall_has_no_corner() {
    let at = |flipped, wall, x, y| Grips::Panel { flipped, wall, both: false }.hit((x, y), (800.0, 320.0));
    assert_eq!(at(false, None, 400.0, 310.0), Some(Handle::Grab));
    assert_eq!(at(false, None, 400.0, 309.5), None);
    assert_eq!(at(true, None, 400.0, 0.0), Some(Handle::Grab));
    assert_eq!(at(true, None, 400.0, 10.0), None);
    assert_eq!(at(false, None, 5.0, 297.5), Some(Handle::Left));
    assert_eq!(at(false, None, 5.0, 298.0), Some(Handle::LeftCorner));
    assert_eq!(at(true, None, 795.0, 21.5), Some(Handle::RightCorner));
    assert_eq!(at(true, None, 795.0, 22.0), Some(Handle::Right));
    assert_eq!(at(false, None, 10.0, 150.0), None);
    assert_eq!(at(false, None, 790.0, 150.0), Some(Handle::Right));
    for (wall, x, corner, far, handle) in [
        (Edge::Left, 5.0, 18.0, 782.0, Handle::RightCorner),
        (Edge::Right, 795.0, 782.0, 18.0, Handle::LeftCorner),
    ] {
        let hit = |x, y| at(false, Some(wall), x, y);
        assert_eq!(hit(x, 150.0), None);
        assert_eq!(hit(corner, 5.0), None);
        assert_eq!(hit(corner, 315.0), None);
        assert_eq!(hit(far, 315.0), Some(handle));
    }
}

#[test]
fn a_panel_away_from_the_top_edge_can_be_pulled_from_above_too() {
    let at = |wall, x, y| Grips::Panel { flipped: false, wall, both: true }.hit((x, y), (800.0, 320.0));
    assert_eq!(at(None, 5.0, 5.0), Some(Handle::TopLeft));
    assert_eq!(at(None, 795.0, 5.0), Some(Handle::TopRight));
    assert_eq!(at(None, 400.0, 5.0), Some(Handle::Top));
    assert_eq!(at(None, 400.0, 10.0), None);
    assert_eq!(at(None, 5.0, 21.5), Some(Handle::TopLeft));
    assert_eq!(at(None, 5.0, 22.0), Some(Handle::Left));
    assert_eq!(at(None, 5.0, 297.5), Some(Handle::Left));
    assert_eq!(at(None, 5.0, 298.0), Some(Handle::LeftCorner));
    assert_eq!(at(None, 400.0, 315.0), Some(Handle::Grab));
    assert_eq!(at(Some(Edge::Left), 5.0, 5.0), None);
    assert_eq!(at(Some(Edge::Left), 795.0, 5.0), Some(Handle::TopRight));
    assert_eq!(Handle::TopLeft.pointer(false), Pointer::Falling);
    assert_eq!(Handle::TopRight.pointer(false), Pointer::Rising);
    assert_eq!(Handle::Top.pointer(false), Pointer::Upright);
}

#[test]
fn a_panel_can_be_pulled_from_just_outside_except_where_it_touches_the_screen() {
    let size = (800.0, 320.0);
    let at = |flipped, wall, both, x, y| {
        let grips = Grips::Panel { flipped, wall, both };
        grips.pulled_in((x, y), size).and_then(|at| grips.hit(at, size))
    };
    assert_eq!(at(false, None, false, -12.0, 150.0), Some(Handle::Left));
    assert_eq!(at(false, None, false, -12.5, 150.0), None);
    assert_eq!(at(false, None, false, 811.5, 150.0), Some(Handle::Right));
    assert_eq!(at(false, None, false, 812.0, 150.0), None);
    assert_eq!(at(false, None, false, 200.0, 331.0), Some(Handle::Free));
    assert_eq!(at(false, None, false, 808.0, 328.0), Some(Handle::RightCorner));
    assert_eq!(at(false, None, false, 200.0, -1.0), None);
    assert_eq!(at(false, None, true, 200.0, -8.0), Some(Handle::Top));
    assert_eq!(at(false, None, true, -8.0, -8.0), Some(Handle::TopLeft));
    assert_eq!(at(true, None, false, 200.0, -8.0), Some(Handle::Free));
    assert_eq!(at(true, None, false, 200.0, 321.0), None);
    assert_eq!(at(false, Some(Edge::Left), true, -1.0, 150.0), None);
    assert_eq!(Grips::Bar.reach(), Default::default());
}

#[test]
fn the_bar_is_only_pulled_by_its_two_ends() {
    let at = |x, y| bar_zone((x, y), (340.0, 38.0));
    let found = |x| (at(x, 19.0).near, at(x, 19.0).edge);
    assert_eq!(found(20.0), (vec![Handle::Left], None));
    assert_eq!(found(4.0), (vec![Handle::Left], Some(Handle::Left)));
    assert_eq!(found(336.0), (vec![Handle::Right], Some(Handle::Right)));
    assert_eq!(at(170.0, 19.0), Zone::default());
    assert_eq!(at(170.0, 80.0), Zone::default());
}

#[test]
fn a_bar_pulled_back_to_its_content_fits_it_again() {
    let range = (220.0, 900.0);
    assert_eq!(bar_width(400.0, Some(340.0), range), BarWidth::Fixed(400.0));
    assert_eq!(bar_width(349.0, Some(340.0), range), BarWidth::Fitting);
    assert_eq!(bar_width(331.0, Some(340.0), range), BarWidth::Fitting);
    assert_eq!(bar_width(100.0, Some(340.0), range), BarWidth::Fixed(220.0));
    assert_eq!(bar_width(2_000.0, None, range), BarWidth::Fixed(900.0));
    assert_eq!(bar_width(200.0, Some(140.0), range), BarWidth::Fixed(220.0));
    assert_eq!(bar_width(170.0, Some(140.0), range), BarWidth::Fitting);
}

#[test]
fn the_pointer_shows_which_way_a_handle_pulls() {
    for flipped in [false, true] {
        assert_eq!(Handle::Left.pointer(flipped), Pointer::Sideways);
        assert_eq!(Handle::Right.pointer(flipped), Pointer::Sideways);
        assert_eq!(Handle::Free.pointer(flipped), Pointer::Upright);
        assert_eq!(Handle::Grab.pointer(flipped), Pointer::Move);
    }
    assert_eq!(Handle::LeftCorner.pointer(false), Pointer::Rising);
    assert_eq!(Handle::RightCorner.pointer(false), Pointer::Falling);
    assert_eq!(Handle::LeftCorner.pointer(true), Pointer::Falling);
    assert_eq!(Handle::RightCorner.pointer(true), Pointer::Rising);
}

fn pull(handle: Handle, flipped: bool, to: (f64, f64)) -> (f64, f64) {
    let pull = Pull {
        handle,
        flipped,
        per_unit: 2.0,
        from: (100.0, 100.0),
    };
    pull.grown(to)
}

#[test]
fn the_width_grows_on_both_sides_from_whichever_edge_is_pulled() {
    assert_eq!(pull(Handle::Right, false, (120.0, 140.0)), (20.0, 0.0));
    assert_eq!(pull(Handle::Left, false, (80.0, 100.0)), (20.0, 0.0));
    assert_eq!(pull(Handle::Left, false, (120.0, 100.0)), (-20.0, 0.0));
}

#[test]
fn the_height_follows_the_free_edge() {
    assert_eq!(pull(Handle::Free, false, (100.0, 140.0)), (0.0, 20.0));
    assert_eq!(pull(Handle::Free, true, (100.0, 60.0)), (0.0, 20.0));
    let corner = pull(Handle::RightCorner, false, (110.0, 110.0));
    assert_eq!(corner, (10.0, 5.0));
}

#[test]
fn the_middle_grip_grows_only_on_the_axes_pulled() {
    assert_eq!(pull(Handle::Grab, false, (100.0, 140.0)), (0.0, 20.0));
    assert_eq!(pull(Handle::Grab, false, (120.0, 100.0)), (20.0, 0.0));
    assert_eq!(pull(Handle::Grab, true, (120.0, 60.0)), (20.0, 20.0));
    assert_eq!(pull(Handle::Grab, true, (80.0, 140.0)), (-20.0, -20.0));
}

#[test]
fn scaled_corners_keep_their_direction_past_the_island() {
    for (flipped, scale, y, end) in [(false, 1.25, 305.0, 380.0), (true, 1.5, 15.0, -75.0)] {
        for (handle, x, sign) in [
            (Handle::LeftCorner, 18.0, -1.0),
            (Handle::RightCorner, 782.0, 1.0),
        ] {
            let pull = Pull { handle, flipped, per_unit: scale, from: (x, y) };
            let to = (x + sign * 40.0 * scale, end);
            assert_eq!(pull.grown(to), (80.0, 60.0));
            assert_eq!(pull.grown_from(to, true), (40.0, 60.0));
        }
    }
}
