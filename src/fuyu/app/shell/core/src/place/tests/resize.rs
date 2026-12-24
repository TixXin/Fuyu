use crate::place::resize::*;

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
