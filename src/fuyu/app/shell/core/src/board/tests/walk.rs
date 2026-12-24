use std::collections::BTreeSet;

use super::{
    super::plan::{Plan, Way},
    SIX, layout, many, opened,
};

const WAYS: [Way; 4] = [Way::Left, Way::Right, Way::Up, Way::Down];

#[test]
fn arrows_go_to_the_widget_that_is_seen_there() {
    let made = opened(&[("a", "s"), ("b", "m"), ("c", "s"), ("d", "l")], &["d"]);
    let plan = Plan::of(&made, SIX);
    let from = |id: &str, way| {
        let at = plan.beside(made.index(id).unwrap(), way)?;
        Some(made.items[at].id.as_str())
    };
    assert_eq!(from("a", Way::Right), Some("c"));
    assert_eq!(from("a", Way::Down), Some("b"));
    assert_eq!(from("b", Way::Up), Some("a"));
    assert_eq!(from("c", Way::Right), Some("d"));
    assert_eq!(from("c", Way::Left), Some("a"));
    assert_eq!(from("a", Way::Left), None);
    assert_eq!(from("d", Way::Down), None);
}

#[test]
fn every_widget_can_be_reached_with_the_arrows() {
    let sizes = ["s", "m", "l", "w"];
    for seed in 0..200_usize {
        let picked: Vec<_> = (0..12)
            .map(|at| sizes[(seed * 31 + at * at * 7 + seed / (at + 1)) % 4])
            .collect();
        let plan = Plan::of(&many(&picked), SIX);
        let mut seen = BTreeSet::from([0]);
        let mut next = vec![0];
        while let Some(at) = next.pop() {
            for to in WAYS.into_iter().filter_map(|way| plan.beside(at, way)) {
                if seen.insert(to) {
                    next.push(to);
                }
            }
        }
        assert_eq!(seen.len(), 12, "{picked:?}");
    }
}

#[test]
fn nothing_is_beside_a_widget_that_is_not_there() {
    assert_eq!(Plan::of(&layout(&[]), SIX).beside(0, Way::Right), None);
}
