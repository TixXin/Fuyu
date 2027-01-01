use fuyu_view::{CanvasOp, Color, FEATURES, Node, Tone, badge, canvas, check, text};
use serde_json::json;

#[test]
fn a_color_travels_beside_the_tone_and_is_left_out_when_unset() {
    let plain = serde_json::to_value(Node::from(text("a").tone(Tone::Good))).unwrap();
    assert!(plain["text"].get("color").is_none());
    let made = serde_json::to_value(Node::from(badge("a").color(Color::pair(0x11_2233, 0xaa_bbcc)))).unwrap();
    assert_eq!(made["badge"]["color"], json!({ "light": 0x11_2233, "dark": 0xaa_bbcc }));
    let back: Node = serde_json::from_value(made).unwrap();
    assert_eq!(back, Node::from(badge("a").color(Color::pair(0x11_2233, 0xaa_bbcc))));
    assert!(FEATURES.contains(&"color"));
}

#[test]
fn a_canvas_tint_covers_only_the_operations_it_was_given() {
    let dot = |x| CanvasOp::Circle { center: (x, 5.0), radius: 2.0, tone: Tone::Plain };
    let made = canvas("dots", 20, 10, [dot(2.0)]).colored(Color::new(0xff_0000), [dot(6.0), dot(10.0)]).washed(Color::new(1), Color::new(2), [dot(14.0)]);
    assert_eq!(made.tints.iter().map(|tint| (tint.from, tint.until)).collect::<Vec<_>>(), [(1, 3), (3, 4)]);
    assert!(check(&made.clone().into()).is_ok());
    let mut beyond = made;
    beyond.tints[1].until = 9;
    assert!(check(&beyond.into()).is_err());
}
