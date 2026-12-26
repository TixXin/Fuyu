use serde_json::json;

use crate::{
    Bytes, Rect, Source,
    image::{Color, Fill, Format, Output, Run, Step, Turn},
};

#[test]
fn the_wire_shapes_plugins_rely_on() {
    let run = Run {
        source: Source::Blob(7),
        steps: vec![
            Step::Crop(Rect {
                x: 1,
                y: 2,
                width: 3,
                height: 4,
            }),
            Step::Rotate(Turn::Right),
            Step::Round(10),
            Step::Background(Fill::Color(Color::rgb(1, 2, 3))),
        ],
        format: Some(Format::Jpeg),
        quality: None,
        output: Output::File("out.jpg".into()),
    };
    assert_eq!(
        serde_json::to_value(&run).expect("serializes"),
        json!({
            "source": {"blob": 7},
            "steps": [
                {"crop": {"x": 1, "y": 2, "width": 3, "height": 4}},
                {"rotate": "right"},
                {"round": 10},
                {"background": {"color": {"r": 1, "g": 2, "b": 3, "a": 255}}},
            ],
            "format": "jpeg",
            "output": {"file": "out.jpg"},
        })
    );
    assert_eq!(
        serde_json::to_value(Source::Bytes(Bytes(vec![1]))).expect("serializes"),
        json!({"bytes": "AQ=="})
    );
}

#[test]
fn what_is_left_out_takes_its_default() {
    let run: Run = serde_json::from_value(json!({
        "source": {"path": "a.png"},
        "steps": [{"resize": {"width": 10}}],
    }))
    .expect("reads");
    assert_eq!(run.output, Output::Blob);
    assert_eq!(run.format, None);
}
