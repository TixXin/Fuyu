use super::super::side::{island_height, side_origin};
use super::super::*;

const WIDTH: i32 = 820;
const HEIGHT: i32 = 460;
const UPPER: Rect = Rect::new(0, 0, 1920, 1080);
const LOWER: Rect = Rect::new(0, 1080, 1920, 1080);
const RIGHT: Rect = Rect::new(1920, 0, 1920, 1080);
const RIGHT_HIGHER: Rect = Rect::new(1920, -200, 1920, 1080);

fn on(window: Rect, stage: &Stage, frames: &[Rect]) -> Option<usize> {
    let screens: Vec<Screen> = frames
        .iter()
        .map(|&frame| Screen::new(0, frame, frame, 1.0))
        .collect();
    island_screen(window, stage, &screens)
}

fn on_the_side(along: f64, tucked: bool) -> (Rect, Stage) {
    let stage = Stage {
        attached_edge: Some(Edge::Left),
        tucked,
        side_column_height: 320.0,
        stage_width: f64::from(WIDTH),
        ..Stage::default()
    };
    let (left, top) = side_origin(Edge::Left, along, UPPER, WIDTH, island_height(&stage, 1.0));
    (Rect::new(left, top, WIDTH, HEIGHT), stage)
}

#[test]
fn an_island_low_on_a_side_is_on_the_screen_it_shows_on() {
    let (window, stage) = on_the_side(0.95, true);
    assert!(
        window.top + window.height / 2 > UPPER.height,
        "the middle of the stage hangs below the screen"
    );
    assert_eq!(on(window, &stage, &[UPPER]), Some(0));
    assert_eq!(on(window, &stage, &[LOWER, RIGHT, UPPER]), Some(2));
}

#[test]
fn an_island_halfway_up_a_side_keeps_its_screen() {
    for tucked in [false, true] {
        let (window, stage) = on_the_side(0.5, tucked);
        assert_eq!(on(window, &stage, &[RIGHT, UPPER, LOWER]), Some(1));
    }
}

#[test]
fn an_island_across_two_screens_is_on_the_one_that_shows_more_of_it() {
    let stage = Stage {
        stage_width: f64::from(WIDTH),
        ..Stage::default()
    };
    let window = |center: i32| Rect::new(center - WIDTH / 2, 0, WIDTH, HEIGHT);
    assert_eq!(on(window(1900), &stage, &[UPPER, RIGHT]), Some(0));
    assert_eq!(on(window(1940), &stage, &[UPPER, RIGHT]), Some(1));
}

#[test]
fn an_island_on_no_screen_has_none() {
    let stage = Stage {
        stage_width: f64::from(WIDTH),
        ..Stage::default()
    };
    assert_eq!(
        on(
            Rect::new(9000, 9000, WIDTH, HEIGHT),
            &stage,
            &[UPPER, LOWER]
        ),
        None
    );
}

#[test]
fn a_tucked_island_across_two_uneven_screens_stays_on_the_one_it_was_put_on() {
    let left = 1910 - WIDTH / 2;
    let tucked = Stage {
        tucked: true,
        position: Some(Position::at(left, 0)),
        stage_width: f64::from(WIDTH),
        ..Stage::default()
    };
    let window = Rect::new(left, -34, WIDTH, HEIGHT);
    assert_eq!(on(window, &tucked, &[UPPER, RIGHT_HIGHER]), Some(0));
    let dragged = Stage {
        dragging: true,
        ..tucked
    };
    assert_eq!(
        on(
            Rect::new(3000, 0, WIDTH, HEIGHT),
            &dragged,
            &[UPPER, RIGHT_HIGHER]
        ),
        Some(1)
    );
}
