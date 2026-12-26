use super::{
    super::{
        layout::{ITEMS_MOST, Item, Layout, Setting},
        size::WidgetSize,
    },
    PLUGIN, SIX, layout, opened, order, spots,
};

#[test]
fn a_layout_comes_back_from_disk_as_it_was_written() {
    let mut made = opened(&[("a", "l"), ("b", "m")], &["b"]);
    let settings = [
        ("city".to_owned(), Setting::Text("北京".into())),
        ("days".to_owned(), Setting::Number(3.0)),
        ("night".to_owned(), Setting::Flag(true)),
    ];
    assert!(made.set_settings("a", settings.into()));
    let text = serde_json::to_string(&made).unwrap();
    let expected = r#"{"items":[{"id":"a","plugin":"maker","widget":"a","size":"l","settings":{"city":"北京","days":3.0,"night":true}},{"id":"b","plugin":"maker","widget":"b","size":"m","new_page":true}],"made":2}"#;
    assert_eq!(text, expected);
    let read: Layout = serde_json::from_str(&text).unwrap();
    assert_eq!(read.cleaned(), made);
}

#[test]
fn one_broken_item_does_not_take_the_others_with_it() {
    let text = r#"{"items":[{"plugin":"p","widget":"a","size":"l"},{"plugin":"p","widget":"x","size":"huge"},{"size":"s"},7,null,{"plugin":"","widget":"y","size":"s"},{"plugin":"p","widget":"b","size":"s","later":1}]}"#;
    let read = serde_json::from_str::<Layout>(text).unwrap().cleaned();
    let widgets: Vec<_> = read.items.iter().map(|item| item.widget.as_str()).collect();
    assert_eq!(widgets, ["a", "b"]);
    assert_eq!(order(&read), ["1", "2"]);
    assert_eq!(
        serde_json::from_str::<Layout>("{}").unwrap(),
        Layout::default()
    );
}

#[test]
fn copies_with_the_same_id_get_ids_of_their_own() {
    let mut made = layout(&[("a", "s"), ("b", "s"), ("c", "s"), ("x", "s")]);
    for (item, id) in made.items.iter_mut().zip(["7", "7", "", "x"]) {
        item.id = id.to_owned();
    }
    made.made = 0;
    let made = made.cleaned();
    assert_eq!(order(&made), ["7", "8", "9", "x"]);
    assert_eq!(made.made, 9);
}

#[test]
fn a_page_that_nothing_comes_before_is_not_a_new_page() {
    let made = opened(&[("a", "s"), ("b", "s")], &["a", "b"]).cleaned();
    let openers: Vec<_> = made.items.iter().map(|item| item.new_page).collect();
    assert_eq!(openers, [false, true]);
}

#[test]
fn settings_that_cannot_be_written_are_dropped() {
    let mut made = layout(&[("a", "s")]);
    let settings = [
        (String::new(), Setting::Flag(true)),
        ("far".to_owned(), Setting::Number(f64::INFINITY)),
        ("near".to_owned(), Setting::Number(1.5)),
    ];
    made.set_settings("a", settings.into());
    let made = made.cleaned();
    let names: Vec<_> = made.items[0].settings.keys().collect();
    assert_eq!(names, ["near"]);
}

#[test]
fn the_same_widget_can_be_there_twice_with_settings_of_its_own() {
    let mut made = Layout::default();
    let first = made.add(PLUGIN, "clock", WidgetSize::S).unwrap();
    let second = made.add(PLUGIN, "clock", WidgetSize::S).unwrap();
    assert_ne!(first, second);
    made.set_settings(
        &second,
        [("zone".to_owned(), Setting::Text("Asia/Tokyo".into()))].into(),
    );
    assert!(made.item(&first).unwrap().settings.is_empty());
    assert!(!made.item(&second).unwrap().settings.is_empty());
}

#[test]
fn an_id_is_not_given_out_again_after_its_widget_is_gone() {
    let mut made = Layout::default();
    made.add(PLUGIN, "a", WidgetSize::S);
    let gone = made.add(PLUGIN, "b", WidgetSize::S).unwrap();
    assert_eq!(
        made.remove(&gone).map(|item| item.widget),
        Some("b".to_owned())
    );
    assert_ne!(made.add(PLUGIN, "c", WidgetSize::S), Some(gone));
}

#[test]
fn a_full_board_takes_no_more_widgets() {
    let mut made = Layout::default();
    for _ in 0..ITEMS_MOST {
        assert!(made.add(PLUGIN, "a", WidgetSize::S).is_some());
    }
    assert!(made.is_full());
    assert_eq!(made.add(PLUGIN, "a", WidgetSize::S), None);
    made.items.push(Item {
        plugin: PLUGIN.into(),
        widget: "a".into(),
        ..Item::default()
    });
    assert_eq!(made.cleaned().items.len(), ITEMS_MOST);
}

#[test]
fn resizing_and_removing_close_the_gaps() {
    let mut made = layout(&[("a", "s"), ("b", "s"), ("c", "m")]);
    assert!(made.resize("a", WidgetSize::L));
    assert!(!made.resize("a", WidgetSize::L));
    assert_eq!(spots(&made, SIX), [("a", 0, 0), ("b", 2, 0), ("c", 2, 1)]);
    made.remove("a");
    assert_eq!(spots(&made, SIX), [("b", 0, 0), ("c", 0, 1)]);
    assert!(made.remove("a").is_none());
}

#[test]
fn a_starting_set_skips_what_is_not_there_and_falls_back_to_a_size_on_offer() {
    use WidgetSize::{L, M, W};
    let wanted = [
        ("p", "todo", L),
        ("p", "gone", M),
        ("p", "music", L),
        ("p", "lyrics", W),
    ];
    let made = Layout::filled(wanted, |_, widget| match widget {
        "todo" => Some(vec![M, L]),
        "music" => Some(vec![M]),
        "lyrics" => Some(vec![W]),
        _ => None,
    });
    let found: Vec<_> = made
        .items
        .iter()
        .map(|item| (item.widget.as_str(), item.size))
        .collect();
    assert_eq!(found, [("todo", L), ("music", M), ("lyrics", W)]);
}
