use std::cell::Cell;

use app_system_base::Code;

use super::*;

const ONE: u16 = 0x3c00;
const HALF: u16 = 0x3800;
const FOUR: u16 = 0x4400;

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::new(x, y, width, height)
}

fn filled(width: u32, height: u32, value: u8) -> Picture {
    Picture {
        width,
        height,
        rgba: [value, value, value, 255].repeat((width * height) as usize).into(),
    }
}

fn scrgb(dots: &[[u16; 3]], pitch: usize) -> Vec<u8> {
    let mut row: Vec<u8> = dots
        .iter()
        .flat_map(|dot| [dot[0], dot[1], dot[2], ONE])
        .flat_map(u16::to_le_bytes)
        .collect();
    row.resize(pitch, 0);
    row
}

#[test]
fn half_floats_read_like_the_numbers_they_are() {
    assert_eq!(
        [0, ONE, HALF, FOUR, 0xbc00].map(half),
        [0.0, 1.0, 0.5, 4.0, -1.0]
    );
    assert!(half(0x7e00).is_nan() && half(0x7c00).is_infinite());
    assert!(half(1) > 0.0 && half(1) < 1e-6);
}

#[test]
fn white_on_a_bright_screen_comes_out_white_and_not_blown_out() {
    let tones = Tones::new();
    assert_eq!(tones.map([2.0, 2.0, 2.0], 2.0), [255, 255, 255]);
    assert_eq!(tones.map([1.0, 1.0, 1.0], 2.0), [188, 188, 188]);
    let highlight = tones.map([8.0, 4.0, 0.0], 2.0);
    assert_eq!((highlight[0], highlight[2]), (255, 0));
    assert!(highlight[1] < 200, "the hue is kept: {highlight:?}");
    assert_eq!(tones.map([f32::NAN, f32::INFINITY, -1.0], 0.0), [0, 255, 0]);
}

#[test]
fn a_wide_frame_is_cut_and_a_short_one_is_refused() {
    let bytes = scrgb(&[[0, 0, 0], [ONE, ONE, ONE]], 24);
    let cut = from_scrgb(&bytes, 24, rect(1, 0, 1, 1), 1.0).unwrap();
    assert_eq!(cut.rgba, [255, 255, 255, 255]);
    assert_eq!(from_scrgb(&bytes, 24, rect(1, 0, 3, 1), 1.0), None);
    assert_eq!(from_scrgb(&bytes, 24, rect(0, 1, 1, 1), 1.0), None);
    assert_eq!(from_scrgb(&bytes, 24, rect(-1, 0, 1, 1), 1.0), None);
}

#[test]
fn only_the_bright_part_of_a_rectangle_is_read_again() {
    let displays = [
        Slice {
            area: rect(0, 0, 4, 2),
            white: None,
        },
        Slice {
            area: rect(4, 0, 4, 2),
            white: Some(2.0),
        },
    ];
    let asked = Cell::new(None);
    let across = compose(
        rect(2, 0, 4, 1),
        &displays,
        |area| Ok(filled(area.width as u32, 1, 1)),
        |area, white| {
            asked.set(Some((area, white)));
            Some(filled(area.width as u32, 1, 9))
        },
    )
    .unwrap();
    assert_eq!(asked.get(), Some((rect(4, 0, 2, 1), 2.0)));
    let reds: Vec<u8> = across.rgba.iter().step_by(4).copied().collect();
    assert_eq!(reds, [1, 1, 9, 9]);
    let left = compose(
        rect(0, 0, 4, 1),
        &displays,
        |_| Ok(filled(4, 1, 1)),
        |_, _| None,
    );
    assert_eq!(left.unwrap(), filled(4, 1, 1));
    let right = compose(
        rect(4, 0, 4, 1),
        &displays,
        |_| Ok(filled(4, 1, 1)),
        |_, _| None,
    );
    assert_eq!(right.unwrap(), filled(4, 1, 1));
}

#[test]
fn with_nothing_readable_the_capture_fails() {
    let displays = [Slice {
        area: rect(0, 0, 2, 1),
        white: Some(2.0),
    }];
    let locked = || Err(Error::failed("locked"));
    let nothing = compose(rect(1, 0, 2, 1), &displays, |_| locked(), |_, _| None);
    assert_eq!(nothing.unwrap_err().code, Code::Failed);
    let part = compose(
        rect(1, 0, 2, 1),
        &displays,
        |_| locked(),
        |_, _| Some(filled(1, 1, 9)),
    );
    let reds: Vec<u8> = part.unwrap().rgba.iter().step_by(4).copied().collect();
    assert_eq!(reds, [9, 0]);
}

#[test]
fn a_black_picture_is_taken_again_and_an_exclusive_game_first() {
    let normal = pick(false, || Ok(filled(1, 1, 5)), || panic!("not needed"));
    assert_eq!(normal.unwrap(), filled(1, 1, 5));
    let black = pick(false, || Ok(filled(1, 1, 0)), || Some(filled(1, 1, 7)));
    assert_eq!(black.unwrap(), filled(1, 1, 7));
    let still = pick(false, || Ok(filled(1, 1, 0)), || None);
    assert_eq!(still.unwrap(), filled(1, 1, 0));
    let game = pick(true, || panic!("not asked"), || Some(filled(1, 1, 7)));
    assert_eq!(game.unwrap(), filled(1, 1, 7));
    let fallback = pick(true, || Ok(filled(1, 1, 5)), || None);
    assert_eq!(fallback.unwrap(), filled(1, 1, 5));
    let none = pick(false, || Err(Error::failed("locked")), || None);
    assert_eq!(none.unwrap_err().code, Code::Failed);
}

#[test]
fn region_capture_falls_back_to_composed_displays_and_keeps_outside_black() {
    let displays = [
        Slice {
            area: rect(0, 0, 2, 1),
            white: None,
        },
        Slice {
            area: rect(2, 0, 2, 1),
            white: Some(2.0),
        },
    ];
    let composed = compose_from(rect(-1, 0, 4, 1), &displays, |part, white| {
        let value = if white.is_some() { 9 } else { 4 };
        Some(filled(part.width as u32, part.height as u32, value))
    })
    .unwrap();
    let reds: Vec<u8> = composed.rgba.iter().step_by(4).copied().collect();
    assert_eq!(reds, [0, 4, 4, 9]);

    let single_dot = pick_region(
        false,
        false,
        || Ok(filled(1, 1, 0)),
        || panic!("1x1 pixel pick outside exclusive fullscreen must not invoke WGC"),
    );
    assert_eq!(single_dot.unwrap(), filled(1, 1, 0));

    let game_dot = pick_region(true, false, || panic!("not asked"), || Some(filled(1, 1, 8)));
    assert_eq!(game_dot.unwrap(), filled(1, 1, 8));
}
