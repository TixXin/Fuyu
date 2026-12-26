use super::super::taskbar::{keep_flag, panel_shift, panel_space, stage_on_bar};
use super::super::*;

fn shown(left: i32, right: i32) -> Dock {
    Dock {
        status: DockStatus::Shown,
        slot: Some(Rect::new(left, 2100, right - left, 60)),
        edge: Some(Edge::Bottom),
        bar: None,
    }
}

#[test]
fn the_collapsed_island_ends_at_the_slot_and_sits_in_the_middle_of_the_bar() {
    let (x, y) = stage_on_bar(shown(2800, 3200), (400, 44), (1200, 900)).unwrap();
    assert_eq!(x + (1200 - 400) / 2 + 400, 3200);
    assert_eq!(y + 900 - 44 / 2, 2130);
}

#[test]
fn a_slot_not_yet_resized_keeps_the_island_where_it_is() {
    let before = stage_on_bar(shown(2800, 3200), (400, 44), (1200, 900)).unwrap();
    assert_eq!(
        stage_on_bar(shown(2800, 3200), (520, 44), (1200, 900)).unwrap(),
        before
    );
    let (x, _) = stage_on_bar(shown(2680, 3200), (520, 44), (1200, 900)).unwrap();
    assert_eq!(x + (1200 - 520) / 2 + 520, 3200);
}

#[test]
fn only_an_open_island_on_the_bar_stays_raised() {
    assert!(is_raised(true, Mode::Expanded));
    assert!(!is_raised(true, Mode::Collapsed));
    assert!(!is_raised(false, Mode::Expanded));
}

#[test]
fn the_panel_rises_from_the_top_of_the_bar_with_a_gap() {
    let bar = Dock {
        bar: Some(Rect::new(0, 2100, 3840, 60)),
        ..shown(2800, 3200)
    };
    let space = panel_space(bar, 44, 1.5).unwrap();
    assert_eq!(space.lift, (2100 + 2160 + 44) / 2 - 2100 + 12);
    assert_eq!(
        (space.room_left, space.room_right),
        (3000 - 12, 3840 - 3000 - 12)
    );
    assert_eq!(
        panel_space(
            Dock {
                status: DockStatus::Fullscreen,
                ..bar
            },
            44,
            1.5
        ),
        Some(space)
    );
    assert!(
        panel_space(
            Dock {
                status: DockStatus::BarHidden,
                ..bar
            },
            44,
            1.0
        )
        .is_none()
    );
}

#[test]
fn the_panel_moves_inward_near_the_edges_of_the_taskbar() {
    assert_eq!(panel_shift(600.0, 1000.0, 1000.0), 0.0);
    assert_eq!(panel_shift(600.0, 1000.0, 200.0), -100.0);
    assert_eq!(panel_shift(600.0, 100.0, 1000.0), 200.0);
    assert_eq!(panel_shift(600.0, 100.0, 300.0), 100.0);
}

#[test]
fn a_press_on_the_panel_above_the_bar_is_not_outside_the_island() {
    let window = Area::new(100.0, 580.0, 820.0, 460.0);
    let position = Position {
        edge: Some(Edge::Bottom),
        taskbar: true,
        ..Position::at(100, 580)
    };
    let panel = Some(PanelSpace {
        lift: 49,
        room_left: 101,
        room_right: 1700,
    });
    let card = Stage {
        mode: Mode::Expanded,
        attached_edge: Some(Edge::Bottom),
        position: Some(position),
        expanded_width: 400.0,
        expanded_height: 110.0,
        expanded_scale: 1.0,
        stage_width: 820.0,
        taskbar: Taskbar {
            panel,
            ..Taskbar::default()
        },
        ..Stage::default()
    };
    let presses = [
        (609.0, 890.0),
        (790.0, 920.0),
        (430.0, 920.0),
        (320.0, 950.0),
        (609.0, 870.0),
    ];
    let outside = presses.map(|cursor| !cursor_inside(window, cursor, &card));
    assert_eq!(outside, [false, false, false, true, true]);
}

#[test]
fn a_full_screen_app_leaves_the_island_in_its_slot_instead_of_above_the_bar() {
    let shown_at = stage_on_bar(shown(2800, 3200), (400, 44), (1200, 900));
    let fullscreen = Dock {
        status: DockStatus::Fullscreen,
        ..shown(2800, 3200)
    };
    assert_eq!(stage_on_bar(fullscreen, (400, 44), (1200, 900)), shown_at);
}

#[test]
fn falls_back_when_the_bar_is_hidden_full_or_on_a_side() {
    let island = (400, 44);
    let stage = (1200, 900);
    assert!(
        stage_on_bar(
            Dock {
                status: DockStatus::BarHidden,
                ..shown(0, 400)
            },
            island,
            stage
        )
        .is_none()
    );
    assert!(
        stage_on_bar(
            Dock {
                status: DockStatus::NoRoom,
                slot: None,
                edge: Some(Edge::Bottom),
                bar: None
            },
            island,
            stage
        )
        .is_none()
    );
    assert!(
        stage_on_bar(
            Dock {
                edge: Some(Edge::Left),
                ..shown(0, 400)
            },
            island,
            stage
        )
        .is_none()
    );
}

#[test]
fn a_taskbar_position_keeps_its_flag_when_the_island_changes_monitor() {
    let previous = Position {
        taskbar: true,
        ..Position::at(10, 20)
    };
    assert!(keep_flag(Some(previous), Position::at(500, 600)).taskbar);
    let dragged = Position {
        taskbar: true,
        along: Some(0.3),
        ..Position::at(10, 20)
    };
    assert_eq!(
        keep_flag(Some(dragged), Position::at(500, 600)).along,
        Some(0.3)
    );
    assert!(!keep_flag(None, Position::at(500, 600)).taskbar);
}
