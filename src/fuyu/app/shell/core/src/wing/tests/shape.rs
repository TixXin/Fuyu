use crate::{
    place::Rect,
    wing::{WingEdge, WingSettings, dragged, pieces, screen_for, seat},
};

const ROOM: (f64, f64) = (1920.0, 1040.0);

#[test]
fn a_seam_between_two_screens_never_gets_a_wing() {
    let left = Rect::new(-1920, 0, 1920, 1080);
    let right = Rect::new(0, 0, 1920, 1080);
    let screens = [left, right];
    assert_eq!(screen_for(WingEdge::Left, 1, &screens), Some(0));
    assert_eq!(screen_for(WingEdge::Right, 0, &screens), Some(1));
    assert_eq!(screen_for(WingEdge::Right, 1, &screens), Some(1));
    assert_eq!(screen_for(WingEdge::Left, 0, &[]), None);
}

#[test]
fn a_wing_sits_on_its_edge_and_stays_in_the_work_area() {
    let work = Rect::new(0, 40, 1440, 860);
    let right = seat(WingEdge::Right, work, 1.0, (400.0, 540.0), 0.5);
    assert_eq!(right, Rect::new(1040, 200, 400, 540));
    let top = seat(WingEdge::Left, work, 1.0, (20.0, 100.0), 0.0);
    assert_eq!(top, Rect::new(0, 40, 20, 100));
    let low = seat(WingEdge::Right, work, 1.0, (400.0, 540.0), 1.0);
    assert_eq!(low.bottom(), work.bottom());
    let large = seat(WingEdge::Right, work, 2.0, (400.0, 540.0), 0.5);
    assert_eq!(large, Rect::new(640, 40, 800, 860));
}

#[test]
fn the_strip_is_beside_the_edge_and_the_drawer_keeps_its_width() {
    let settings = WingSettings::default();
    for edge in WingEdge::BOTH {
        let all = pieces(edge, 4, &settings, ROOM);
        let strip = all.strip.expect("a strip");
        assert_eq!((all.drawer.width, all.drawer.height), (380.0, 540.0));
        let gap = match edge {
            WingEdge::Left => all.drawer.left - strip.right(),
            WingEdge::Right => strip.left - all.drawer.right(),
        };
        assert_eq!(gap, 6.0);
    }
    assert_eq!(pieces(WingEdge::Left, 0, &settings, ROOM).strip, None);
    let alone = WingSettings {
        strip: false,
        ..settings
    };
    assert_eq!(pieces(WingEdge::Left, 4, &alone, ROOM).strip, None);
}

#[test]
fn many_pages_never_make_the_strip_taller_than_the_drawer() {
    let all = pieces(WingEdge::Right, 40, &WingSettings::default(), ROOM);
    assert_eq!(all.strip.expect("a strip").height, all.drawer.height);
    let short = pieces(
        WingEdge::Right,
        40,
        &WingSettings::default(),
        (1366.0, 400.0),
    );
    assert_eq!(short.window.1, 400.0);
    assert!(short.drawer.bottom() <= 400.0 && short.drawer.height > 300.0);
}

#[test]
fn the_empty_corners_beside_a_short_strip_are_not_the_wing() {
    let all = pieces(WingEdge::Right, 3, &WingSettings::default(), ROOM);
    let strip = all.strip.expect("a strip");
    let (across, middle) = strip.center();
    let holds = |drawn, at| all.holds(WingEdge::Right, drawn, at);
    assert!(holds(true, (across, middle)));
    assert!(holds(true, (all.window.0 - 1.0, middle)));
    assert!(holds(
        true,
        ((all.drawer.right() + strip.left) / 2.0, middle)
    ));
    assert!(holds(true, all.drawer.center()));
    assert!(!holds(true, (across, all.drawer.top + 5.0)));
    assert!(!holds(false, all.drawer.center()));
    assert!(holds(false, (across, middle)));
}

#[test]
fn a_dragged_handle_settles_in_the_middle_when_it_is_close() {
    assert_eq!(dragged(0.5, 100.0, 1000.0), 0.6);
    assert_eq!(dragged(0.6, -80.0, 1000.0), 0.5);
    assert_eq!(dragged(0.5, 9_000.0, 1000.0), 0.86);
}

#[test]
fn tiny_work_areas_never_produce_negative_piece_sizes() {
    for edge in WingEdge::BOTH {
        let tiny = pieces(edge, 4, &WingSettings::default(), (20.0, 10.0));
        assert!(tiny.window.0 >= 0.0 && tiny.window.1 >= 0.0);
        assert!(tiny.drawer.width >= 0.0 && tiny.drawer.height >= 0.0);
        let strip = tiny.strip.expect("a strip");
        assert!(strip.left >= 0.0 && strip.width >= 0.0 && strip.height >= 0.0);
    }
}
