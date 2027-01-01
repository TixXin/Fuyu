use fuyu_view::{Node, check, column, text};
use serde_json::json;

#[test]
fn a_new_node_only_affects_its_own_place() {
    let mut page = serde_json::to_value(column([text("before"), text("after")])).unwrap();
    page["children"].as_array_mut().unwrap().insert(1, json!({"future":{"id":1}}));
    let wire = json!({"stack":page});
    let tree: Node = serde_json::from_value(wire.clone()).unwrap();
    check(&tree).unwrap();
    assert_eq!(serde_json::to_value(&tree).unwrap(), wire);
    let Node::Stack(stack) = tree else { panic!("stack") };
    assert!(matches!(stack.children.as_slice(), [Node::Text(_), Node::Unknown(_), Node::Text(_)]));
    assert!(serde_json::from_value::<Node>(json!({"text": false})).is_err());
    assert!(serde_json::from_value::<Node>(json!({"future": {}, "two": {}})).is_err());
}

#[test]
fn controls_keep_their_wire_keys_and_new_controls_are_local() {
    use fuyu_view::Control;

    let number = Control::number(3.0, 1.0, 8.0, 1.0);
    assert_eq!(serde_json::to_value(number).unwrap(), json!({"number":{"value":3.0,"min":1.0,"max":8.0,"step":1.0}}));
    let unknown: Control = serde_json::from_value(json!({"picker":{"id":5}})).unwrap();
    assert!(matches!(unknown, Control::Unknown(_)));
}

#[test]
fn a_line_for_the_bar_of_the_panel_is_an_ordinary_row_to_who_does_not_know_it() {
    let page = column([fuyu_view::row([text("3 个等你")]).foot()]);
    let wire = serde_json::to_value(Node::from(page)).unwrap();
    assert_eq!(wire["stack"]["children"][0]["stack"]["foot"], json!(true));
    assert!(serde_json::to_value(Node::from(column([text("a")]))).unwrap()["stack"].get("foot").is_none());
}
