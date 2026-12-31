use fuyu_view::{Columns, FEATURES, Group, Look, Node, WATERFALL_LIMIT, check, list};

#[test]
fn a_waterfall_carries_its_ratios_and_has_no_groups() {
    let made = list("photos", 3).waterfall(Columns::Least(120.0), [1.5, 0.75, 1.0]);
    assert_eq!(made.cells.unwrap().look, Look::Waterfall);
    assert!(check(&made.clone().into()).is_ok());
    let sent = serde_json::to_string(&Node::from(made.clone())).unwrap();
    assert_eq!(serde_json::from_str::<Node>(&sent).unwrap(), made.clone().into());
    assert!(FEATURES.contains(&"waterfall"));
    let mut grouped = made;
    grouped.groups = vec![Group::new().with_id("a".into()).with_title("A".into())];
    assert!(check(&grouped.into()).is_err());
}

#[test]
fn a_waterfall_is_limited_but_a_plain_grid_of_the_same_size_is_not() {
    let many = WATERFALL_LIMIT as u32 + 1;
    assert!(check(&list("photos", many).waterfall(Columns::Count(3), []).into()).is_err());
    assert!(check(&list("photos", many).grid(Columns::Count(3)).into()).is_ok());
}
