use super::{CANVAS, frame};
use crate::desktop::resize::{Grip, Side, resized};

const CORNER: Grip = Grip {
    across: Some(Side::End),
    down: Some(Side::End),
};

#[test]
fn the_size_moves_in_steps_and_stays_in_its_limits() {
    let from = frame(16.0, 16.0, 208.0, 144.0);
    assert_eq!(
        resized(from, CORNER, (21.0, 37.0), CANVAS),
        frame(16.0, 16.0, 224.0, 176.0)
    );
    assert_eq!(
        resized(from, CORNER, (-900.0, -900.0), CANVAS),
        frame(16.0, 16.0, 128.0, 96.0)
    );
    assert_eq!(
        resized(from, CORNER, (9000.0, 9000.0), CANVAS),
        frame(16.0, 16.0, 960.0, 720.0)
    );
}

#[test]
fn pulling_the_top_left_corner_keeps_the_other_corner_where_it_is() {
    let from = frame(400.0, 304.0, 208.0, 144.0);
    let grip = Grip {
        across: Some(Side::Start),
        down: Some(Side::Start),
    };
    let made = resized(from, grip, (-32.0, 16.0), CANVAS);
    assert_eq!(made, frame(368.0, 320.0, 240.0, 128.0));
    assert_eq!((made.right(), made.bottom()), (608.0, 448.0));
}

#[test]
fn an_edge_changes_one_length_only() {
    let from = frame(400.0, 304.0, 208.0, 144.0);
    let grip = Grip {
        across: None,
        down: Some(Side::End),
    };
    let made = resized(from, grip, (500.0, 32.0), CANVAS);
    assert_eq!(made, frame(400.0, 304.0, 208.0, 176.0));
}
