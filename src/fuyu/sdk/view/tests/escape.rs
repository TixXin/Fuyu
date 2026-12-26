use fuyu_view::{Action, Node, column, input, popover, preview, row, text};

fn act(name: &str) -> Action {
    Action::of(&name)
}

#[test]
fn a_page_that_says_nothing_about_escape_is_written_as_before() {
    let page: Node = column([text("one")]).into();
    assert_eq!(serde_json::to_string(&page).unwrap(), r#"{"stack":{"children":[{"text":{"spans":[{"text":"one"}]}}]}}"#);
    assert_eq!(page.escape(), None);
}

#[test]
fn what_escape_does_survives_the_way_to_the_app() {
    let page: Node = column([text("one")]).on_escape("Clear").into();
    let there: Node = serde_json::from_str(&serde_json::to_string(&page).unwrap()).unwrap();
    assert_eq!(there, page);
    assert_eq!(there.escape(), Some(&act("Clear")));
}

#[test]
fn the_innermost_one_wins_and_of_two_as_deep_the_later() {
    let deep = row([column([text("deep")]).on_escape("deep")]);
    let page: Node = column([Node::from(deep), row([text("near")]).on_escape("near").into()]).on_escape("page").into();
    assert_eq!(page.escape(), Some(&act("deep")));
    let level: Node = column([row([text("one")]).on_escape("first"), row([text("two")]).on_escape("second")]).on_escape("page").into();
    assert_eq!(level.escape(), Some(&act("second")));
}

#[test]
fn what_is_inside_a_popover_or_a_preview_does_not_count() {
    let inside = || column([text("inside")]).on_escape("inside");
    let page: Node = column([Node::from(popover("more", input("q", "search"), inside())), preview("small", 100, 100, inside()).into()]).into();
    assert_eq!(page.escape(), None);
}
