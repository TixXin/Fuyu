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

fn fields(rows: Vec<fuyu_view::Field>) -> Node {
    fuyu_view::form([fuyu_view::Section { rows, ..Default::default() }]).into()
}

#[test]
fn small_lists_count_their_items_and_cannot_reset_to_a_huge_list() {
    use fuyu_view::{Control, Field};

    let field = |id: usize, count| Field::new(id.to_string(), "常用", Control::List {
        items: vec!["甲".to_owned(); count], max: 0, placeholder: String::new(),
    });
    assert_eq!(check(&fields(vec![field(0, 100)])), Ok(()));
    assert!(check(&fields(vec![field(0, 101)])).is_err());
    assert!(check(&fields(vec![field(0, 1).with_default(vec!["乙"; 101])])).is_err());
    assert_eq!(check(&fields((0..5).map(|id| field(id, 100)).collect())), Err(Broken::TooManyNodes));
}

#[test]
fn chart_limits_include_empty_groups_and_the_longest_series() {
    use fuyu_view::{ChartKind, chart, series};

    let tree = |groups, points| {
        let mut made = chart("流量", ChartKind::Bars).stacked().series(series("甲", vec![1.0; points]));
        made.series.resize_with(groups, Default::default);
        Node::from(made)
    };
    assert_eq!(check(&tree(4, 8192)), Ok(()));
    assert!(check(&tree(4, 8193)).is_err());
    assert!(check(&tree(33, 1)).is_err());
    assert!(check(&tree(1, 16_385)).is_err());
}

#[test]
fn grids_require_bounded_counts_and_positive_finite_widths() {
    use fuyu_view::Columns::{Count, Least};

    let grid = |columns| Node::from(list("g", 100_000).grid(columns));
    for columns in [Count(0), Count(33), Count(u32::MAX), Least(0.0), Least(-1.0), Least(f32::NAN), Least(f32::INFINITY)] {
        assert!(check(&grid(columns)).is_err());
    }
    assert_eq!(check(&grid(Count(32))), Ok(()));
    assert_eq!(check(&grid(Least(1.0))), Ok(()));
}

#[test]
fn timed_lines_words_and_playback_must_fit_the_clock() {
    use fuyu_view::{Playhead, TimedLine, timed_line, timed_text, timed_word};

    let line = timed_line(0, "词");
    for bad in [timed_line(u64::MAX, "词"), line.clone().until(u64::MAX), TimedLine::of_words([timed_word("词", 0, u64::MAX)]).until(10)] {
        assert!(check(&timed_text("进度", [bad], Playhead::At(0)).into()).is_err());
    }
    assert!(check(&timed_text("进度", [line], Playhead::At(u64::MAX)).into()).is_err());
}

#[test]
fn interactive_rows_options_and_actions_need_spoken_words() {
    use fuyu_view::{Control, Field, Selection, table, table_cell, table_column, table_row};

    let blank = " \t　";
    let mut folded = row_item("a", blank);
    folded.children.push(text("里面").into());
    assert_eq!(check_rows(&[folded]), Err(Broken::Unnamed("行")));
    let one = || table("t", [table_column("c", "列")]);
    let options = || vec![Opt::new("a", blank)];
    let field = |control| fields(vec![Field::new("k", "字段", control)]);
    let unnamed: [Node; 10] = [
        List::of("l", [row_item("a", blank)]).selection(Selection::Single, "pick").into(),
        one().picks("pick").rows([table_row("a", [table_cell(blank).node(text("字"))])]).into(),
        one().rows([table_row("a", Vec::<String>::new()).on("press")]).into(),
        choice("选项", options()).into(),
        select("下拉", options()).into(),
        tabs("a", [Tab { id: "a".into(), label: blank.into(), ..Tab::default() }]).into(),
        field(Control::Button { label: blank.into() }),
        field(Control::Switches { options: options(), on: Vec::new(), least: 0 }),
        input("k", blank).into(),
        button(blank).into(),
    ];
    for node in unnamed {
        assert!(matches!(check(&node), Err(Broken::Unnamed(_))), "{node:?}");
    }
    assert_eq!(check(&List::of("l", [row_item("a", "").extra(text("静态"))]).into()), Ok(()));
}
