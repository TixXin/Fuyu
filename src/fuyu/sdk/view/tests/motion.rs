use fuyu_view::{Backdrop, CanvasMove, CanvasOp, Color, Colors, Curve, FEATURES, Motion, Node, Pose, Tone, canvas, check, column, text};
use serde_json::json;

#[test]
fn looks_and_motion_are_left_out_when_unset_and_come_back_whole() {
    let plain = serde_json::to_value(Node::from(column([text("a")]))).unwrap();
    assert!(["colors", "backdrop", "motion"].iter().all(|key| plain["stack"].get(key).is_none()));
    let made: Node = column([text("a")])
        .colors(Colors::new().accent(Color::new(0xff_8800)))
        .backdrop(Backdrop::new(Color::new(0x10_1010)).fading(Color::new(0x20_2020)))
        .motion(Motion::enter(Pose::hidden().shifted(0.0, 12.0)).leave(Pose::hidden()).stagger(40).curve(Curve::Bezier((0.2, 0.0, 0.0, 1.0))))
        .into();
    let sent = serde_json::to_string(&made).unwrap();
    assert_eq!(serde_json::from_str::<Node>(&sent).unwrap(), made);
    assert!(["colors", "backdrop", "motion", "canvas-parts"].iter().all(|name| FEATURES.contains(name)));
}

#[test]
fn a_curve_from_a_newer_plugin_does_not_lose_the_page() {
    let sent = json!({ "stack": { "children": [], "motion": { "enter": { "opacity": 0.0 }, "curve": { "spring": [1, 2] } } } });
    let Node::Stack(stack) = serde_json::from_value(sent).unwrap() else { panic!("a stack") };
    let motion = stack.motion.unwrap();
    assert_eq!(motion.enter, Some(Pose::hidden()));
    assert!(matches!(motion.curve, Curve::Unknown(_)));
}

#[test]
fn canvas_parts_need_their_own_keys_and_stay_inside_the_operations() {
    let slide = |key: &str| CanvasMove { key: key.into(), from: (0.0, 0.0), to: (9.0, 0.0), millis: 200 };
    let dot = CanvasOp::Circle { center: (5.0, 5.0), radius: 2.0, tone: Tone::Plain };
    let made = canvas("dots", 20, 10, []).moving(slide("a"), [dot.clone()]).moving(slide("b"), [dot.clone()]);
    assert!(check(&made.clone().into()).is_ok());
    assert!(check(&made.moving(slide("a"), [dot]).into()).is_err());
}
