use super::super::drag::{DropScreen, center_snap, hint_for, hint_offset, screen_under};
use super::super::*;
use super::WORK;

const TOP: TopEdge = TopEdge { y: 0, reach: 0 };
const SCREEN: DropScreen = DropScreen {
    frame: Rect::new(0, 0, 1920, 1080),
    work: WORK,
    scale: 1.0,
    top: TOP,
};

#[test]
fn near_the_top_or_bottom_the_island_centres_horizontally_within_reach() {
    let screens = [SCREEN];
    assert_eq!(
        center_snap(Area::new(815.0, 4.0, 300.0, 34.0), &screens, 0, true),
        Some(CenterSnap {
            edge: Edge::Top,
            offset: (-5, 0)
        })
    );
    assert_eq!(
        center_snap(Area::new(798.0, 1000.0, 300.0, 34.0), &screens, 0, true),
        Some(CenterSnap {
            edge: Edge::Bottom,
            offset: (12, 0)
        })
    );
    assert_eq!(
        center_snap(Area::new(797.0, 1000.0, 300.0, 34.0), &screens, 0, true),
        None
    );
    assert_eq!(
        center_snap(Area::new(810.0, 300.0, 300.0, 34.0), &screens, 0, true),
        None
    );
    assert_eq!(
        center_snap(Area::new(810.0, 4.0, 300.0, 34.0), &screens, 0, false),
        Some(CenterSnap {
            edge: Edge::Top,
            offset: (0, 0)
        })
    );
}

#[test]
fn near_a_side_a_collapsed_island_centres_vertically() {
    let screens = [SCREEN];
    assert_eq!(
        center_snap(Area::new(6.0, 490.0, 44.0, 72.0), &screens, 0, true),
        Some(CenterSnap {
            edge: Edge::Left,
            offset: (0, -6)
        })
    );
    assert_eq!(
        center_snap(Area::new(1870.0, 474.0, 44.0, 72.0), &screens, 0, true),
        Some(CenterSnap {
            edge: Edge::Right,
            offset: (0, 10)
        })
    );
    assert_eq!(
        center_snap(Area::new(1870.0, 400.0, 44.0, 72.0), &screens, 0, true),
        None
    );
    assert_eq!(
        center_snap(Area::new(6.0, 490.0, 44.0, 72.0), &screens, 0, false),
        None
    );
}

#[test]
fn a_side_shared_with_another_screen_does_not_pull() {
    let right = DropScreen {
        frame: Rect::new(1920, 0, 1920, 1080),
        work: Rect::new(1920, 0, 1920, 1040),
        ..SCREEN
    };
    let screens = [SCREEN, right];
    assert_eq!(
        center_snap(Area::new(1870.0, 490.0, 44.0, 72.0), &screens, 0, true),
        None
    );
    assert_eq!(
        center_snap(Area::new(6.0, 490.0, 44.0, 72.0), &screens, 0, true).map(|snap| snap.edge),
        Some(Edge::Left)
    );
}

#[test]
fn stacked_upper_monitor_bottom_edge_still_snaps_to_center() {
    let upper = DropScreen {
        frame: Rect::new(0, -1080, 1920, 1080),
        work: Rect::new(0, -1080, 1920, 1032),
        scale: 1.0,
        top: TopEdge {
            y: -1080,
            reach: -1080,
        },
    };
    let lower = SCREEN;
    let screens = [upper, lower];
    assert_eq!(
        center_snap(Area::new(800.0, -86.0, 300.0, 38.0), &screens, 0, true),
        Some(CenterSnap {
            edge: Edge::Bottom,
            offset: (10, 0)
        }),
    );
}

#[test]
fn the_scale_widens_the_reach_in_physical_pixels() {
    let screens = [DropScreen {
        scale: 2.0,
        ..SCREEN
    }];
    assert_eq!(
        center_snap(Area::new(786.0, 4.0, 300.0, 34.0), &screens, 0, true),
        Some(CenterSnap {
            edge: Edge::Top,
            offset: (24, 0)
        })
    );
}

#[test]
fn the_island_belongs_to_the_screen_under_its_centre() {
    let right = DropScreen {
        frame: Rect::new(1920, 0, 1920, 1080),
        work: Rect::new(1920, 0, 1920, 1040),
        ..SCREEN
    };
    let screens = [SCREEN, right];
    assert_eq!(
        screen_under(Area::new(1800.0, 300.0, 300.0, 34.0), &screens),
        Some(1)
    );
    assert_eq!(
        screen_under(Area::new(1500.0, 300.0, 300.0, 34.0), &screens),
        Some(0)
    );
    assert_eq!(
        screen_under(Area::new(800.0, -80.0, 300.0, 34.0), &screens),
        Some(0)
    );
    assert_eq!(
        screen_under(Area::new(5000.0, 300.0, 300.0, 34.0), &screens),
        None
    );
}

#[test]
fn over_a_top_bar_top_snapping_uses_the_top_edge_while_sides_stay_in_the_work_area() {
    let over = DropScreen {
        frame: Rect::new(0, 0, 1920, 1080),
        work: Rect::new(0, 48, 1920, 992),
        scale: 1.0,
        top: TopEdge::new(0, 48, false),
    };
    assert_eq!(
        center_snap(Area::new(815.0, 0.0, 300.0, 34.0), &[over], 0, true),
        Some(CenterSnap {
            edge: Edge::Top,
            offset: (-5, 0)
        })
    );
    assert_eq!(
        center_snap(Area::new(815.0, 56.0, 300.0, 34.0), &[over], 0, true),
        Some(CenterSnap {
            edge: Edge::Top,
            offset: (-5, 0)
        })
    );
    assert_eq!(
        center_snap(Area::new(815.0, 65.0, 300.0, 34.0), &[over], 0, true),
        None
    );
    assert_eq!(
        center_snap(Area::new(6.0, 508.0, 44.0, 72.0), &[over], 0, true),
        Some(CenterSnap {
            edge: Edge::Left,
            offset: (0, 0)
        })
    );
    assert_eq!(
        center_snap(Area::new(6.0, 484.0, 44.0, 72.0), &[over], 0, true),
        None
    );
    let under = DropScreen {
        top: TopEdge::new(0, 48, true),
        ..over
    };
    assert_eq!(
        center_snap(Area::new(815.0, 56.0, 300.0, 34.0), &[under], 0, true),
        Some(CenterSnap {
            edge: Edge::Top,
            offset: (-5, 0)
        })
    );
    assert_eq!(
        center_snap(Area::new(6.0, 508.0, 44.0, 72.0), &[under], 0, true),
        Some(CenterSnap {
            edge: Edge::Left,
            offset: (0, 0)
        })
    );
}

#[test]
fn hints_only_the_edge_the_island_would_snap_to() {
    let all = |_: Edge| true;
    assert_eq!(
        hint_for(
            Area::new(8.0, 400.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            true,
            all
        ),
        Some(Edge::Left)
    );
    assert_eq!(
        hint_for(
            Area::new(8.0, 400.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            false,
            all
        ),
        None
    );
    assert_eq!(
        hint_for(
            Area::new(1612.0, 400.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            true,
            all
        ),
        Some(Edge::Right)
    );
    assert_eq!(
        hint_for(
            Area::new(800.0, 1000.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            true,
            all
        ),
        Some(Edge::Bottom)
    );
    assert_eq!(
        hint_for(
            Area::new(800.0, 12.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            true,
            all
        ),
        Some(Edge::Top)
    );
    assert_eq!(
        hint_for(
            Area::new(800.0, 400.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            true,
            all
        ),
        None
    );
    assert_eq!(
        hint_for(
            Area::new(8.0, 400.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            true,
            |edge| edge != Edge::Left
        ),
        None
    );
    assert_eq!(
        hint_for(
            Area::new(800.0, 1000.0, 300.0, 34.0),
            WORK,
            TOP,
            16.0,
            true,
            |edge| edge != Edge::Bottom
        ),
        Some(Edge::Bottom)
    );
}

#[test]
fn the_hint_line_sits_on_the_screen_edge_inside_the_stage() {
    assert_eq!(
        hint_offset(Edge::Left, WORK, TOP, (-250.0, 300.0), 1.0),
        250.0
    );
    assert_eq!(
        hint_offset(Edge::Right, WORK, TOP, (1500.0, 300.0), 1.0),
        420.0
    );
    assert_eq!(
        hint_offset(Edge::Bottom, WORK, TOP, (500.0, 1000.0), 2.0),
        20.0
    );
    assert_eq!(hint_offset(Edge::Top, WORK, TOP, (500.0, 10.0), 1.0), -10.0);
}

#[test]
fn over_the_menu_bar_the_top_hint_shows_from_its_lower_edge_and_sits_on_the_screen_top() {
    let work: Rect = Rect::new(0, 37, 1710, 1070);
    let over = TopEdge::new(0, 37, false);
    let all = |_: Edge| true;
    assert_eq!(
        hint_for(
            Area::new(800.0, 37.0, 300.0, 34.0),
            work,
            over,
            16.0,
            true,
            all
        ),
        Some(Edge::Top)
    );
    assert_eq!(
        hint_for(
            Area::new(800.0, 60.0, 300.0, 34.0),
            work,
            over,
            16.0,
            true,
            all
        ),
        None
    );
    assert_eq!(
        hint_for(
            Area::new(800.0, -80.0, 300.0, 34.0),
            work,
            over,
            16.0,
            true,
            all
        ),
        Some(Edge::Top)
    );
    assert_eq!(
        hint_offset(Edge::Top, work, over, (500.0, 37.0), 1.0),
        -37.0
    );
    let under = TopEdge::new(0, 37, true);
    assert_eq!(
        hint_for(
            Area::new(800.0, 37.0, 300.0, 34.0),
            work,
            under,
            16.0,
            true,
            all
        ),
        Some(Edge::Top)
    );
    assert_eq!(hint_offset(Edge::Top, work, under, (500.0, 37.0), 1.0), 0.0);
    assert_eq!(
        hint_for(
            Area::new(800.0, 10.0, 300.0, 34.0),
            work,
            under,
            16.0,
            true,
            all
        ),
        Some(Edge::Top)
    );
    assert_eq!(
        hint_offset(Edge::Top, work, under, (500.0, 10.0), 1.0),
        27.0
    );
}
