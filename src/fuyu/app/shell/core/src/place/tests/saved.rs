use serde_json::{Value, json};

use super::super::*;

fn read(value: Value) -> Option<Position> {
    serde_json::from_value(value).ok()
}

fn everything() -> Position {
    Position {
        x: -120,
        y: 640,
        edge: Some(Edge::Bottom),
        along: Some(0.25),
        taskbar: true,
        screen: Some(ScreenMark {
            id: 4_000_000_000,
            left: -1920,
            top: Some(-300),
            width: 1920,
            scale: 1.25,
        }),
    }
}

#[test]
fn a_position_is_written_in_the_shape_the_old_version_wrote() {
    assert_eq!(
        serde_json::to_value(everything()).ok(),
        Some(json!({
            "x": -120, "y": 640, "edge": "bottom", "along": 0.25, "taskbar": true,
            "screen": { "id": 4_000_000_000_u32, "left": -1920, "top": -300, "width": 1920, "scale": 1.25 }
        }))
    );
    assert_eq!(
        serde_json::to_value(Position::at(3, 4)).ok(),
        Some(json!({ "x": 3, "y": 4 }))
    );
}

#[test]
fn a_written_position_reads_back_the_same() {
    for position in [everything(), Position::at(3, 4)] {
        let written = serde_json::to_value(position).unwrap_or_default();
        assert_eq!(read(written), Some(position));
    }
}

#[test]
fn a_position_without_a_place_is_no_position() {
    assert_eq!(read(json!({ "x": 3 })), None);
    assert_eq!(read(json!({ "x": "3", "y": 4 })), None);
    assert_eq!(read(json!({ "x": null, "y": 4 })), None);
    assert_eq!(read(json!(null)), None);
}

#[test]
fn a_part_that_makes_no_sense_is_left_out_and_the_place_stays() {
    let plain = Some(Position::at(3, 5));
    assert_eq!(read(json!({ "x": 3.2, "y": 4.8 })), plain);
    assert_eq!(read(json!({ "x": 3, "y": 5, "edge": "middle" })), plain);
    assert_eq!(read(json!({ "x": 3, "y": 5, "along": 1.5 })), plain);
    assert_eq!(read(json!({ "x": 3, "y": 5, "taskbar": true })), plain);
    let screen = |id: Value, width: i32, scale: f64| json!({ "x": 3, "y": 5, "screen": { "id": id, "left": 0, "width": width, "scale": scale } });
    assert_eq!(read(screen(json!(-1), 1920, 1.0)), plain);
    assert_eq!(read(screen(json!(7), 0, 1.0)), plain);
    assert_eq!(read(screen(json!(7), 1920, 0.0)), plain);
    let known = read(screen(json!(7), 1920, 1.0)).and_then(|position| position.screen);
    assert_eq!(
        known.map(|mark| (mark.id, mark.top, mark.width)),
        Some((7, None, 1920))
    );
}

#[test]
fn a_docked_position_floats_beside_the_edge_it_was_docked_to() {
    let mark = ScreenMark {
        id: 7,
        left: 0,
        top: Some(0),
        width: 1920,
        scale: 2.0,
    };
    let docked = |edge, x, y| Position {
        edge: Some(edge),
        along: Some(0.5),
        screen: Some(mark),
        ..Position::at(x, y)
    };
    let middle = |position: Position| f64::from(position.x) + STAGE_WIDTH * mark.scale / 2.0;
    let left = docked(Edge::Left, 0, 500).floating();
    assert_eq!((middle(left), left.y, left.edge), (340.0, 500, None));
    let right = docked(Edge::Right, 1920 - 1640, 500).floating();
    assert_eq!((middle(right), right.y), (1580.0, 500));
    let bottom = docked(Edge::Bottom, 100, 1040 - 920).floating();
    assert_eq!((bottom.x, bottom.y), (100, 1040 - 76));
    assert_eq!((bottom.edge, bottom.along), (None, None));
    assert_eq!(bottom.screen, Some(mark));
    assert_eq!(Position::at(3, 4).floating(), Position::at(3, 4));
}
