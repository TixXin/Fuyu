use super::{
    super::{
        grid::{Grid, LARGEST, Room, SMALLEST},
        size::{GAP, STEP, length},
    },
    USUAL, many, planned,
};

#[test]
fn the_usual_home_page_holds_six_columns_and_two_rows_at_full_size() {
    let plan = planned(&many(&["l", "m", "m", "s", "s"]), USUAL);
    assert_eq!((plan.grid.columns, plan.grid.rows), (6, 2));
    assert_eq!(plan.grid.scale, 1.0);
    assert_eq!(plan.pages(), 1);
    assert_eq!(plan.grid.width(), 760.0);
}

#[test]
fn a_wider_room_shows_more_columns_at_full_size() {
    let grid = planned(&many(&["m"]), Room::new(1060.0, 250.0)).grid;
    assert_eq!((grid.columns, grid.rows, grid.scale), (8, 2, 1.0));
}

#[test]
fn a_narrow_tall_room_trades_columns_for_rows_instead_of_shrinking() {
    let plan = planned(
        &many(&["l", "m", "m", "m", "s", "s"]),
        Room::new(500.0, 400.0),
    );
    assert_eq!((plan.grid.columns, plan.grid.rows), (4, 3));
    assert!(plan.grid.scale > 0.95 && plan.grid.scale <= 1.0);
    for index in 0..plan.cells.len() {
        let frame = plan.frame(index);
        assert!(frame.top + frame.height <= plan.grid.height());
    }
}

#[test]
fn cells_stay_between_the_smallest_and_the_largest_when_another_column_or_row_would_fit() {
    for width in [300.0, 420.0, 560.0, 700.0, 860.0, 1000.0, 1300.0] {
        for height in [140.0, 260.0, 330.0, 400.0, 520.0, 700.0] {
            let grid = planned(&many(&["m", "s"]), Room::new(width, height)).grid;
            let at = format!("{width}x{height} {grid:?}");
            assert!(grid.scale <= LARGEST, "{at}");
            assert!(
                grid.scale >= SMALLEST || grid.columns == 2 || grid.rows == 1,
                "{at}"
            );
            assert!(grid.width() * grid.scale <= width + 1e-6, "{at}");
            assert!((grid.height() + 2.0) * grid.scale <= height + 1e-6, "{at}");
        }
    }
}

#[test]
fn a_room_too_low_for_a_two_row_widget_keeps_it_readable_across_the_whole_width() {
    for width in [
        440.0, 520.0, 680.0, 760.0, 920.0, 1160.0, 1560.0, 3000.0, 7640.0,
    ] {
        let room = Room::new(width, 160.0);
        let grid = planned(&many(&["s", "s", "l", "s", "s"]), room).grid;
        assert_eq!(grid.rows, 2);
        assert!(
            (SMALLEST..=LARGEST).contains(&grid.scale),
            "{width} {grid:?}"
        );
        assert!(
            (grid.width() * grid.scale - width).abs() < 1e-6,
            "{width} {grid:?}"
        );
        assert!(grid.overflows(room), "{width} {grid:?}");
    }
    assert!(!planned(&many(&["l"]), USUAL).grid.overflows(USUAL));
}

#[test]
fn a_very_wide_room_gets_enough_columns_to_fill_it() {
    for width in [2600.0, 4000.0, 7640.0] {
        let grid = planned(&many(&["l"; 48]), Room::new(width, 242.0)).grid;
        let left = width - grid.width() * grid.scale;
        assert!(left < STEP * grid.scale, "{width} {grid:?}");
    }
}

#[test]
fn a_tall_room_gets_as_many_rows_as_fit() {
    let plan = planned(&many(&["s"; 40]), Room::new(460.0, 1530.0));
    let grid = plan.grid;
    assert!(grid.rows > 6, "{grid:?}");
    assert!((SMALLEST..=LARGEST).contains(&grid.scale));
    assert!(1530.0 - (grid.height() + 2.0) * grid.scale < STEP * grid.scale);
    let bottom = (0..40)
        .map(|at| plan.frame(at).top + plan.frame(at).height)
        .fold(0.0, f64::max);
    assert!(bottom > length(6) && bottom <= grid.height());
    for width in [480.0, 760.0, 1200.0] {
        for height in [600.0, 1000.0, 1530.0, 2400.0, 4242.0] {
            let grid = planned(&many(&["l", "m", "s"]), Room::new(width, height)).grid;
            let used = (grid.height() + 2.0) * grid.scale;
            assert!(
                used <= height + 1e-6 && height - used < STEP * grid.scale,
                "{width}x{height} {grid:?}"
            );
            assert!(
                (SMALLEST..=LARGEST).contains(&grid.scale),
                "{width}x{height} {grid:?}"
            );
        }
    }
}

#[test]
fn a_bar_below_shrinks_the_cells_but_keeps_the_same_columns_and_rows() {
    let layout = many(&["m", "s", "s"]);
    let grid = Grid::of(USUAL, &layout);
    let squeezed = grid.within(USUAL.less(40.0));
    assert_eq!((squeezed.columns, squeezed.rows), (grid.columns, grid.rows));
    assert_eq!(squeezed.scale, 210.0 / 250.0);
}

#[test]
fn a_room_of_no_size_still_gives_a_usable_grid() {
    for room in [
        Room::new(0.0, 0.0),
        Room::new(f64::NAN, -4.0),
        Room::default(),
    ] {
        let plan = planned(&many(&["w", "l"]), room);
        assert!(plan.grid.scale > 0.0 && plan.grid.columns >= 4 && plan.grid.rows >= 2);
    }
}

#[test]
fn the_slots_cover_every_cell_of_a_page() {
    let grid = Grid {
        columns: 3,
        rows: 2,
        scale: 1.0,
    };
    let slots: Vec<_> = grid.slots().collect();
    assert_eq!(slots.len(), 6);
    assert_eq!(slots[5], (2.0 * STEP, STEP));
    assert_eq!(grid.page_step(), grid.width() + GAP);
}
