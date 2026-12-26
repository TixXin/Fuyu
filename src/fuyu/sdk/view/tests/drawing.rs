use fuyu_view::{Broken, CANVAS_OPS, CANVAS_POINTS, CanvasOp, Node, Tone, canvas, check};

#[test]
fn canvas_rejects_invalid_geometry_and_unbalanced_clipping() {
    let clip = CanvasOp::Clip { area: (0.0, 0.0, 90.0, 20.0) };
    let frame = |ops| check(&canvas("图", 100, 100, ops).into());
    assert_eq!(frame(vec![clip.clone(), CanvasOp::Restore]), Ok(()));
    for ops in [
        vec![clip], vec![CanvasOp::Restore],
        vec![CanvasOp::Circle { center: (0.0, f32::NAN), radius: 5.0, tone: Tone::Good }],
        vec![CanvasOp::Rect { area: (0.0, 0.0, -1.0, 1.0), tone: Tone::Good }],
        vec![CanvasOp::Path { points: vec![(0.0, 0.0); CANVAS_POINTS + 1], width: 1.0, tone: Tone::Plain }],
    ] {
        assert_eq!(frame(ops), Err(Broken::InvalidCanvas));
    }
}

#[test]
fn canvas_limits_and_wire_format_apply_to_the_whole_frame() {
    let op = CanvasOp::Line { from: (0.0, 1.0), to: (1.0, 2.0), width: 1.0, tone: Tone::Good };
    let node: Node = canvas("图", 4096, 1, vec![op.clone(); CANVAS_OPS]).on("pick").into();
    assert_eq!(check(&node), Ok(()));
    let json = serde_json::to_value(&node).unwrap();
    assert_eq!(json["canvas"]["ops"][0]["kind"], "line");
    assert_eq!(serde_json::from_value::<Node>(json).unwrap(), node);
    assert_eq!(check(&canvas("图", 1, 1, vec![op; CANVAS_OPS + 1]).into()), Err(Broken::InvalidCanvas));
    assert_eq!(check(&canvas("图", 1, 4097, []).into()), Err(Broken::InvalidCanvas));
}

#[test]
fn a_stream_only_grows_its_last_block_in_sequence() {
    use fuyu_view::{ChatAppend, ChatBlock, ChatTurn, chat};
    let mut full = chat("ask", "问答", [ChatTurn::new("a", "助手", [ChatBlock::Text("答".into())])]).writing(0);
    let part = |id: &str, seq, done| ChatAppend { turn: id.into(), seq, text: "案".into(), done };
    assert!(!full.apply(&part("b", 1, false)));
    assert!(!full.apply(&part("a", 2, false)));
    assert!(full.apply(&part("a", 1, true)));
    assert!(!full.apply(&part("a", 1, true)));
    assert!(!full.apply(&part("a", 2, true)));
    assert_eq!(full.turns[0].blocks, [ChatBlock::Text("答案".into())]);
    assert_eq!(check(&full.append(part("a", 2, true)).into()), Err(Broken::InvalidChat));
    let tool = ChatBlock::Tool { name: "读取".into(), output: "好".repeat(3000) };
    assert_eq!(check(&chat("ask", "问答", [ChatTurn::new("b", "助手", [tool])]).into()), Err(Broken::InvalidChat));
}

#[test]
fn image_sources_limit_utf8_bytes_and_preserve_existing_file_names() {
    use fuyu_view::{image, qr};
    for path in ["data:x/a.jpg", "blob:8", "assets/b.png", "https://example.org/a.webp"] {
        assert_eq!(check(&image(path, "图").into()), Ok(()));
    }
    for path in ["http://example.org/x", "https://", "https://a@b.example/x", "qr:"] {
        assert_eq!(check(&image(path, "图").into()), Err(Broken::InvalidImage));
    }
    assert_eq!(check(&qr("a".repeat(2048), "码").into()), Ok(()));
    assert_eq!(check(&qr("字".repeat(683), "码").into()), Err(Broken::InvalidImage));
}

#[test]
fn sprites_have_a_bounded_frame_rate_and_cannot_address_past_the_atlas_limit() {
    use fuyu_view::{SpriteFrame, sprite};
    let make = |column, millis, count| {
        check(&sprite("灯", "blob:3", (32, 32), "idle", vec![SpriteFrame { column, row: 0, millis }; count]).into())
    };
    assert_eq!(make(255, 20, 256), Ok(()));
    for result in [make(0, 20, 0), make(256, 20, 1), make(0, 19, 1), make(0, 20, 257)] {
        assert_eq!(result, Err(Broken::InvalidSprite));
    }
}
