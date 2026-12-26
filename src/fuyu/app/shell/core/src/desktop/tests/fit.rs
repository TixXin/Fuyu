use super::frame;
use crate::{
    board::size::WidgetSize::{self, L, M, S, W},
    desktop::fit::{fit, usual},
};

fn of(size: WidgetSize) -> WidgetSize {
    let (width, height) = usual(size);
    fit(&frame(0.0, 0.0, width, height), &WidgetSize::ALL).size
}

#[test]
fn the_usual_boxes_show_the_size_they_are_named_after() {
    for size in WidgetSize::ALL {
        assert_eq!(of(size), size);
    }
}

#[test]
fn a_box_shows_the_largest_offered_size_that_fits() {
    let wide = frame(0.0, 0.0, 480.0, 304.0);
    assert_eq!(fit(&wide, &WidgetSize::ALL).size, L);
    assert_eq!(fit(&wide, &[S, W]).size, W);
    assert_eq!(fit(&wide, &[S]).size, S);
    let tiny = frame(0.0, 0.0, 128.0, 96.0);
    assert_eq!(fit(&tiny, &[M, L]).size, M);
}

#[test]
fn the_room_and_the_scale_fill_the_box() {
    let made = fit(&frame(0.0, 0.0, 320.0, 176.0), &[M]);
    assert!((made.room.0 * made.scale - 296.0).abs() < 0.001);
    assert!((made.room.1 * made.scale - 154.0).abs() < 0.001);
    assert!((0.7..=1.15).contains(&made.scale));
}
