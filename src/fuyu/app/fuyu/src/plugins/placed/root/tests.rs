use fuyu_view::{BYTE_LIMIT, Banner, Node, Rows, column, input, menu, menu_item, preview, row, row_item, text};
use serde_json::json;

use crate::plugins::placed::decode;

fn future() -> Node {
    Node::Unknown(json!({"future-panel":{"title":"private-content"}}))
}

#[test]
fn an_unsupported_page_reports_only_the_first_look_reason() {
    let rust = fuyu_api::raw(&future()).unwrap();
    let wire = r#"{"future-chart":{"points":["private-content"]}}"#;
    for body in [rust.get(), wire] {
        assert_eq!(decode::<Node>(body.as_bytes()).unwrap_err(), "不支持这个页面的根节点 / Unsupported page root node");
    }
}

#[test]
fn page_errors_never_quote_a_bad_value_or_a_duplicate_key() {
    let same = input("private-content", "名字");
    let duplicate = Node::from(column([same.clone(), same]));
    let raw = fuyu_api::raw(&duplicate).unwrap();
    for body in [
        "{}",
        r#"{"future-panel":{},"private-content":{}}"#,
        r#"{"text":"private-content"}"#,
        raw.get(),
    ] {
        let error = decode::<Node>(body.as_bytes()).unwrap_err();
        assert!(!error.contains("private-content"));
        assert!(!error.contains("Unsupported page root"));
    }
}

#[test]
fn the_size_limit_precedes_even_the_unknown_root_error() {
    let mut bytes = br#"{"future-panel":{}}"#.to_vec();
    bytes.resize(BYTE_LIMIT, b' ');
    assert!(decode::<Node>(&bytes).unwrap_err().contains("Unsupported page root"));
    bytes.push(b' ');
    assert_eq!(decode::<Node>(&bytes).unwrap_err(), format!("view exceeds {BYTE_LIMIT} bytes"));
}

#[test]
fn known_pages_keep_blank_content_and_unrecognized_children_in_place() {
    let children = [Node::from(text("前")), future(), Node::from(text("后"))];
    for page in [
        Node::from(row(Vec::<Node>::new())),
        Node::from(column(Vec::<Node>::new())),
        Node::from(text("")),
        Node::from(column(children)),
        Node::from(column([future()])),
        Node::from(preview("预览", 200, 100, future())),
        Node::from(menu("更多", [menu_item("open", "打开")])),
    ] {
        let raw = fuyu_api::raw(&page).unwrap();
        assert_eq!(decode::<Node>(raw.get().as_bytes()).unwrap(), page);
    }
}

#[test]
fn skipping_a_new_child_does_not_skip_checks_on_its_siblings() {
    let menu = menu("更多", [menu_item("open", "打开"), menu_item("open", "重开")]);
    let page = Node::from(column([future(), menu.into()]));
    let raw = fuyu_api::raw(&page).unwrap();
    assert!(decode::<Node>(raw.get().as_bytes()).is_err());
}

#[test]
fn banner_content_and_list_cells_are_not_pages() {
    let banner = Banner::new().with_title("消息".into()).with_content(Some(Box::new(future())));
    let rows = Rows::new().with_rows(vec![row_item("item", "行").lead(future())]);
    let raw = fuyu_api::raw(&banner).unwrap();
    assert_eq!(decode::<Banner>(raw.get().as_bytes()).unwrap(), banner);
    let raw = fuyu_api::raw(&rows).unwrap();
    assert_eq!(decode::<Rows>(raw.get().as_bytes()).unwrap(), rows);
}
