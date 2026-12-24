use super::{
    super::{
        plan::Plan,
        target::{Lifted, Spot, Target, lift, nudged, to_page},
    },
    SIX, layout, opened, order,
};

const STEP: f64 = 768.0;

fn incoming(rest: super::Layout) -> Lifted {
    let mut rest = rest;
    let mut item = rest.make("maker", "x", super::sized("m")).unwrap();
    item.id = "x".into();
    Lifted { rest, item }
}

fn page_of(target: &Target, id: &str) -> usize {
    Plan::of(&target.layout, SIX).page_of(target.layout.index(id).unwrap())
}

fn full() -> super::Layout {
    layout(&[
        ("a", "m"),
        ("b", "m"),
        ("c", "m"),
        ("d", "m"),
        ("e", "m"),
        ("f", "m"),
    ])
}

fn dragged(layout: &super::Layout, id: &str, x: f64, y: f64) -> Target {
    lift(layout, id).unwrap().aim(Spot::Board { x, y }, SIX)
}

#[test]
fn a_widget_dragged_past_the_last_one_moves_to_the_end() {
    let made = layout(&[("a", "s"), ("b", "s"), ("c", "s")]);
    assert_eq!(
        order(&dragged(&made, "a", 208.0, 60.0).layout),
        ["b", "c", "a"]
    );
}

#[test]
fn a_widget_dropped_on_the_left_half_of_another_goes_before_it() {
    let made = layout(&[("a", "s"), ("b", "s"), ("c", "s")]);
    assert_eq!(
        order(&dragged(&made, "c", 40.0, 60.0).layout),
        ["c", "a", "b"]
    );
}

#[test]
fn a_widget_past_the_middle_of_another_swaps_with_it_and_short_of_it_stays() {
    let made = layout(&[("a", "l"), ("b", "l"), ("c", "s")]);
    assert_eq!(
        order(&dragged(&made, "a", 200.0, 60.0).layout),
        ["b", "a", "c"]
    );
    assert_eq!(
        order(&dragged(&made, "a", 100.0, 60.0).layout),
        ["a", "b", "c"]
    );
}

#[test]
fn a_new_widget_lands_where_it_is_let_go() {
    let lifted = incoming(layout(&[("a", "s"), ("b", "s")]));
    let target = lifted.aim(Spot::Board { x: 40.0, y: 60.0 }, SIX);
    assert_eq!(order(&target.layout), ["x", "a", "b"]);
}

#[test]
fn lifting_the_widget_that_opens_a_page_keeps_that_page_for_the_one_after_it() {
    let lifted = lift(&opened(&[("a", "m"), ("b", "m"), ("c", "m")], &["b"]), "b").unwrap();
    assert!(!lifted.item.new_page);
    let rest: Vec<_> = lifted
        .rest
        .items
        .iter()
        .map(|item| (item.id.as_str(), item.new_page))
        .collect();
    assert_eq!(rest, [("a", false), ("c", true)]);
}

#[test]
fn a_full_page_takes_the_widget_and_passes_its_last_ones_on() {
    let lifted = incoming(full());
    let target = lifted.aim(Spot::Page(0), SIX);
    assert_eq!((target.page, target.fresh), (0, false));
    let pushed = lifted.pushed(&target, SIX);
    assert!(!pushed.is_empty() && !pushed.contains(&"x".to_owned()));
    assert!(pushed.iter().all(|id| page_of(&target, id) == 1));
}

#[test]
fn dragging_past_the_last_page_opens_one_that_stays_though_the_page_before_has_room() {
    let target = incoming(layout(&[("a", "m")])).aim(
        Spot::Board {
            x: STEP + 10.0,
            y: 10.0,
        },
        SIX,
    );
    assert_eq!((target.page, target.fresh), (1, true));
    assert_eq!(Plan::of(&target.layout, SIX).pages(), 2);
    assert!(target.layout.item("x").unwrap().new_page);
}

#[test]
fn a_widget_let_go_at_the_start_of_a_page_lands_there_and_not_in_a_gap_before_it() {
    let rest = opened(&[("a", "m"), ("b", "m")], &["b"]);
    let target = incoming(rest).aim(
        Spot::Board {
            x: STEP + 5.0,
            y: 5.0,
        },
        SIX,
    );
    assert_eq!(target.page, 1);
    assert_eq!(page_of(&target, "x"), 1);
}

#[test]
fn a_board_with_nothing_else_on_it_keeps_its_one_widget_on_the_first_page() {
    let made = layout(&[("a", "m")]);
    for spot in [Spot::New, Spot::Page(3), Spot::Board { x: 2000.0, y: 0.0 }] {
        let settled = lift(&made, "a").unwrap().aim(spot, SIX).settled();
        assert_eq!(settled, made, "{spot:?}");
    }
}

#[test]
fn moving_one_step_goes_on_until_the_widget_is_seen_to_move() {
    let made = layout(&[("a", "s"), ("b", "l"), ("c", "s")]);
    let back = nudged(&made, "c", false, SIX).unwrap();
    assert_eq!(order(&back), ["c", "a", "b"]);
    assert_eq!(nudged(&back, "c", false, SIX), None);
    let on = nudged(
        &layout(&[("a", "m"), ("b", "m"), ("c", "m")]),
        "a",
        true,
        SIX,
    )
    .unwrap();
    assert_eq!(order(&on), ["b", "a", "c"]);
    assert_eq!(nudged(&on, "c", true, SIX), None);
}

#[test]
fn moving_back_from_the_start_of_a_page_goes_to_the_page_before() {
    let made = opened(&[("a", "m"), ("b", "m"), ("c", "m")], &["b"]);
    let moved = nudged(&made, "b", false, SIX).unwrap();
    let plan = Plan::of(&moved, SIX);
    assert_eq!(order(&moved), ["a", "b", "c"]);
    assert_eq!([0, 1, 2].map(|at| plan.page_of(at)), [0, 0, 1]);
}

#[test]
fn a_widget_can_be_sent_a_page_on_or_back() {
    let made = opened(
        &[("a", "m"), ("b", "m"), ("c", "m"), ("d", "m")],
        &["c", "d"],
    );
    let pages = |layout: &super::Layout| {
        let plan = Plan::of(layout, SIX);
        ["a", "b", "c", "d"].map(|id| plan.page_of(layout.index(id).unwrap()))
    };
    assert_eq!(pages(&made), [0, 0, 1, 2]);
    assert_eq!(
        pages(&to_page(&made, "a", true, SIX).unwrap()),
        [1, 0, 1, 2]
    );
    assert_eq!(
        pages(&to_page(&made, "c", true, SIX).unwrap()),
        [0, 0, 1, 1]
    );
    assert_eq!(
        pages(&to_page(&made, "c", false, SIX).unwrap()),
        [0, 0, 0, 1]
    );
    assert_eq!(to_page(&made, "a", false, SIX), None);
    assert_eq!(to_page(&made, "d", true, SIX), None);
    let alone = layout(&[("a", "m"), ("b", "m")]);
    assert_eq!(
        Plan::of(&to_page(&alone, "a", true, SIX).unwrap(), SIX).pages(),
        2
    );
}
