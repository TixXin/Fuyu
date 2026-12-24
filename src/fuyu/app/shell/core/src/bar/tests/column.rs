use crate::bar::column::{Column, ColumnHeight, ColumnRow, USUAL_MAX_HEIGHT, column};

fn row(key: &str, height: f64, grows: bool) -> ColumnRow {
    ColumnRow {
        key: key.to_owned(),
        height,
        grows,
    }
}

fn rows(count: usize) -> Vec<ColumnRow> {
    (0..count)
        .map(|at| row(&format!("row-{at}"), 28.0, false))
        .collect()
}

fn usual(count: usize) -> Column {
    column(&rows(count), USUAL_MAX_HEIGHT)
}

#[test]
fn a_short_column_shows_every_row_and_grows_with_them() {
    let one = usual(1);
    assert_eq!((one.shown, one.hidden), (rows(1), 0));
    assert_eq!((one.height, one.offsets), (48.0, vec![10.0]));
    let three = usual(3);
    assert_eq!((three.height, three.hidden), (116.0, 0));
    assert_eq!(three.offsets, [10.0, 44.0, 78.0]);
}

#[test]
fn an_empty_column_keeps_the_height_of_one_row() {
    assert_eq!(usual(0).height, 48.0);
}

#[test]
fn rows_that_do_not_fit_go_behind_a_more_row_under_the_cap() {
    let laid = usual(12);
    assert!(laid.height <= USUAL_MAX_HEIGHT);
    assert_eq!(laid.shown.len() + laid.hidden, 12);
    assert!(laid.hidden >= 2);
    assert_eq!(laid.offsets.len(), laid.shown.len() + 1);
    assert_eq!(laid.shown, rows(12)[..laid.shown.len()]);
}

#[test]
fn a_row_with_a_cover_counts_at_its_own_height() {
    let both = [row("agent", 28.0, false), row("music", 40.0, false)];
    let laid = column(&both, USUAL_MAX_HEIGHT);
    assert_eq!((laid.height, laid.offsets), (94.0, vec![10.0, 44.0]));
}

#[test]
fn a_bubble_lines_up_with_its_row_and_stays_off_the_round_ends() {
    let top = |height, center| {
        let column = Column {
            shown: Vec::new(),
            hidden: 0,
            height,
            offsets: Vec::new(),
        };
        column.bubble_top(center, 22.0)
    };
    assert_eq!(top(200.0, Some(100.0)), 81.0);
    assert_eq!(top(200.0, Some(24.0)), 22.0);
    assert_eq!(top(200.0, Some(190.0)), 140.0);
    assert_eq!(top(200.0, None), 81.0);
    assert_eq!(top(48.0, Some(24.0)), 5.0);
}

#[test]
fn a_filled_column_centres_its_rows_when_none_grows() {
    let laid = usual(2).filling(300.0);
    assert_eq!((laid.height, laid.offsets), (300.0, vec![119.0, 153.0]));
}

#[test]
fn a_filled_column_gives_the_spare_height_to_the_row_that_grows() {
    let given = [
        row("agent", 28.0, false),
        row("music", 28.0, true),
        row("todo", 28.0, false),
    ];
    let laid = column(&given, 300.0).filling(300.0);
    let heights: Vec<f64> = laid.shown.iter().map(|row| row.height).collect();
    assert_eq!((laid.height, heights), (300.0, vec![28.0, 212.0, 28.0]));
    assert_eq!(laid.offsets, [10.0, 44.0, 262.0]);
}

#[test]
fn the_height_follows_the_panel_a_chosen_value_or_the_content() {
    let target = |height: ColumnHeight| height.target(360.0, 0.91, 0.89);
    assert_eq!(target(ColumnHeight::Panel), Some(368.0));
    assert_eq!(target(ColumnHeight::Custom(400.0)), Some(449.0));
    assert_eq!(target(ColumnHeight::Content), None);
}
