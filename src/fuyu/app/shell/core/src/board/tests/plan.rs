use super::{
    super::{
        grid::{Grid, Room},
        size::{WidgetSize, length},
    },
    SIX, USUAL, layout, many, opened, planned, spots,
};

const WIDE: Grid = Grid {
    columns: 1000,
    rows: 2,
    scale: 1.0,
};

#[test]
fn widgets_past_the_last_column_go_to_a_second_page_and_none_sits_across_the_edge() {
    let plan = planned(&many(&["m", "m", "m", "m", "w", "m"]), USUAL);
    assert_eq!(plan.pages(), 2);
    let pages: Vec<_> = (0..6).map(|at| plan.page_of(at)).collect();
    assert_eq!(pages, [0, 0, 0, 0, 1, 0]);
    for at in 0..6 {
        let frame = plan.frame(at);
        assert!(frame.left >= 0.0 && frame.left + frame.width <= plan.grid.width());
    }
}

#[test]
fn a_few_widgets_in_a_tall_room_stay_together_in_the_top_rows() {
    let plan = planned(&many(&["s"; 6]), Room::new(460.0, 1530.0));
    assert_eq!(plan.cells.iter().map(|cell| cell.column).max(), Some(2));
    assert_eq!(plan.cells.iter().map(|cell| cell.row).max(), Some(1));
    assert_eq!(plan.pages(), 1);
}

#[test]
fn widgets_that_need_more_than_two_rows_use_the_rows_before_a_second_page() {
    let plan = planned(&many(&["s"; 14]), Room::new(460.0, 1530.0));
    assert_eq!(plan.pages(), 1);
    assert_eq!(plan.cells.iter().map(|cell| cell.row).max(), Some(3));
}

#[test]
fn two_rows_fill_column_by_column_and_grow_to_the_right() {
    let three = layout(&[("a", "s"), ("b", "s"), ("c", "s")]);
    assert_eq!(spots(&three, SIX), [("a", 0, 0), ("b", 0, 1), ("c", 1, 0)]);
    let five = layout(&[("a", "s"), ("b", "m"), ("c", "s"), ("d", "s"), ("e", "s")]);
    let expected = [
        ("a", 0, 0),
        ("b", 0, 1),
        ("c", 1, 0),
        ("d", 2, 0),
        ("e", 2, 1),
    ];
    assert_eq!(spots(&five, WIDE), expected);
}

#[test]
fn a_small_widget_fills_a_gap_left_by_a_bigger_one_before_it() {
    let made = layout(&[("a", "s"), ("b", "l"), ("c", "s")]);
    assert_eq!(spots(&made, SIX), [("a", 0, 0), ("b", 1, 0), ("c", 0, 1)]);
}

#[test]
fn a_widget_that_opens_a_page_starts_the_next_one_even_when_there_is_room() {
    let made = opened(&[("a", "m"), ("b", "m"), ("c", "s")], &["b"]);
    assert_eq!(spots(&made, SIX), [("a", 0, 0), ("b", 6, 0), ("c", 6, 1)]);
}

#[test]
fn dropping_inserts_by_column_and_then_by_row() {
    let made = layout(&[("a", "s"), ("b", "s"), ("c", "s")]);
    let plan = super::Plan::of(&made, SIX);
    assert_eq!(plan.insert_at(10.0, 200.0), 1);
    assert_eq!(plan.insert_at(300.0, 10.0), 3);
    assert_eq!(plan.insert_at(100.0, 10.0), 1);
    assert_eq!(plan.insert_at(20.0, 10.0), 0);
}

#[test]
fn sizes_have_their_cells_and_the_room_inside_them() {
    let cells = |size: WidgetSize| (size.columns(), size.rows());
    assert_eq!(WidgetSize::ALL.map(cells), [(1, 1), (2, 1), (2, 2), (4, 1)]);
    assert_eq!(length(2), 248.0);
    assert_eq!(WidgetSize::S.content(), (96.0, 98.0));
    assert_eq!(WidgetSize::L.content(), (224.0, 226.0));
}

#[test]
fn a_new_widget_is_medium_when_it_can_be_and_its_first_size_otherwise() {
    use WidgetSize::{L, M, S, W};
    assert_eq!(WidgetSize::usual(&[S, M, L]), Some(M));
    assert_eq!(WidgetSize::usual(&[W]), Some(W));
    assert_eq!(WidgetSize::usual(&[]), None);
}

#[test]
fn stepping_through_sizes_only_visits_the_ones_on_offer() {
    use WidgetSize::{L, M, S, W};
    assert_eq!(S.next(&[S, M, L]), Some(M));
    assert_eq!(L.next(&[L, M]), Some(M));
    assert_eq!(W.next(&[M, W]), Some(M));
    assert_eq!(M.next(&[M]), None);
    assert_eq!(S.next(&[M, L]), Some(M));
}
