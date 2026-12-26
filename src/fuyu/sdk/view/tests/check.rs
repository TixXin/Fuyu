use fuyu_view::{
    BadgeKind, Broken, DEPTH_LIMIT, List, NODE_LIMIT, Node, Opt, Tab, Size, Tone, badge, button, check, check_rows, choice, column, input, list, row_item,
    select, tabs, text,
};

#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
enum Act {
    Open(u32),
}

fn sample() -> Node {
    column([
        Node::from(text("标题").bold().size(Size::L)),
        button("打开").primary().on(Act::Open(7)).into(),
        list("issues", 2).group("a", "owner/a", 2).into(),
        badge("新").tone(Tone::Accent).into(),
    ])
    .into()
}

#[test]
fn a_tree_survives_the_pipe_with_its_actions() {
    let tree = sample();
    let wire = serde_json::to_string(&tree).unwrap();
    let back: Node = serde_json::from_str(&wire).unwrap();
    assert_eq!(back, tree);
    let Node::Stack(stack) = back else { panic!("not a stack") };
    let Node::Button(open) = &stack.children[1] else { panic!("not a button") };
    assert_eq!(open.on.read::<Act>(), Some(Act::Open(7)));
    let Node::Badge(mark) = &stack.children[3] else { panic!("not a badge") };
    assert_eq!(mark.kind, BadgeKind::Text("新".into()));
    assert_eq!(check(&tree), Ok(()));
}

#[test]
fn a_tree_that_is_too_big_or_too_deep_is_refused() {
    let many: Node = column((0..NODE_LIMIT).map(|n| text(n.to_string()))).into();
    assert_eq!(check(&many), Err(Broken::TooManyNodes));

    let mut deep: Node = text("底").into();
    for _ in 0..DEPTH_LIMIT {
        deep = column([deep]).into();
    }
    assert_eq!(check(&deep), Err(Broken::TooDeep));
}

#[test]
fn ids_stay_unique_and_lists_do_not_nest() {
    let twice: Node = column([Node::from(input("q", "搜索")), input("q", "再搜").into()]).into();
    assert_eq!(check(&twice), Err(Broken::DuplicateId("q".into())));

    let nested = row_item("1", "行").extra(list("inner", 0));
    let outer: Node = fuyu_view::List::of("outer", [nested.clone()]).into();
    assert_eq!(check(&outer), Err(Broken::NestedList));
    assert_eq!(check_rows(&[nested]), Err(Broken::NestedList));
}

#[test]
fn a_button_with_only_an_icon_needs_a_name() {
    let silent: Node = button("").icon("x").into();
    assert_eq!(check(&silent), Err(Broken::Unnamed("按钮")));
    let named: Node = fuyu_view::Button::icon_only("x", "关闭").into();
    assert_eq!(check(&named), Ok(()));
}

#[test]
fn ids_inside_one_control_must_differ() {
    let again = Err(Broken::DuplicateId("a".into()));
    let options = || [Opt::new("a", "甲"), Opt::new("a", "乙")];
    let tab = |label: &str| Tab { id: "a".into(), label: label.into(), ..Tab::default() };
    let twice: [Node; 4] = [
        choice("口味", options()).into(),
        select("口味", options()).into(),
        tabs("a", [tab("甲"), tab("乙")]).into(),
        List::of("l", [row_item("a", "甲"), row_item("a", "乙")]).into(),
    ];
    for node in twice {
        assert_eq!(check(&node), again);
    }
    assert_eq!(check_rows(&[row_item("a", "甲"), row_item("a", "乙")]), again);
}
