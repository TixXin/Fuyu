use crate::{
    pages::layout::Sides,
    wing::{WingEdge, WingSettings},
};

#[test]
fn both_sides_are_off_until_someone_turns_one_on() {
    let usual: WingSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(usual, WingSettings::default());
    assert_eq!(usual.sides(None), Sides::default());
}

#[test]
fn an_island_on_a_side_takes_that_side() {
    let mut both = WingSettings::default();
    both.left.on = true;
    both.right.on = true;
    let sides = both.sides(Some(WingEdge::Right));
    assert!(sides.left && !sides.right);
}

#[test]
fn numbers_out_of_range_are_brought_back() {
    let odd = r#"{ "left": { "along": 4, "last_page": "" }, "drawer_width": 90, "drawer_height": 9000, "gap": 6.4, "leave_delay_ms": 0 }"#;
    let odd: WingSettings = serde_json::from_str(odd).unwrap();
    let clean = odd.cleaned();
    assert_eq!((clean.left.along, clean.left.last_page), (0.86, None));
    assert_eq!((clean.drawer_width, clean.drawer_height), (300.0, 660.0));
    assert_eq!((clean.gap, clean.leave_delay_ms), (6.0, 150.0));
}
