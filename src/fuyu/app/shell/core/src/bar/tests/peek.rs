use crate::bar::peek::{
    Peek, PeekLayout, PeekSettings, ROTATE_MS, WhenEmpty, day_clock, for_item, height, ordered,
    shown, width,
};

fn peek(plugin: &str, urgent: bool) -> Peek {
    Peek {
        plugin: plugin.to_owned(),
        urgent,
        lead: false,
        items: vec![format!("{plugin}/item")],
    }
}

fn settings(order: &[&str], hidden: &[&str]) -> PeekSettings {
    let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    PeekSettings {
        order: owned(order),
        hidden: owned(hidden),
        ..PeekSettings::default()
    }
}

fn names(cards: &[&Peek]) -> Vec<String> {
    cards.iter().map(|card| card.plugin.clone()).collect()
}

#[test]
fn it_is_a_little_wider_than_the_bar_and_never_narrower() {
    let single = |bar| width(bar, 560.0, PeekLayout::Single);
    assert_eq!(single(300.0), 400.0);
    assert_eq!(single(420.0), 460.0);
    assert_eq!(single(550.0), 560.0);
    assert_eq!(single(600.0), 600.0);
    assert_eq!(width(320.0, 560.0, PeekLayout::Dual), 468.0);
}

#[test]
fn it_hangs_below_a_bar_of_any_height() {
    assert_eq!([38.0, 46.0, 24.0].map(height), [90.0, 98.0, 90.0]);
}

#[test]
fn the_users_order_decides_and_what_was_hidden_stays_away() {
    let cards = [
        peek("agents", false),
        peek("music", false),
        peek("todos", false),
        peek("new", false),
    ];
    let wished = settings(&["todos", "music"], &["agents"]);
    assert_eq!(names(&ordered(&cards, &wished)), ["todos", "music", "new"]);
}

#[test]
fn one_plugin_has_one_card() {
    let cards = [peek("a", false), peek("a", true), peek("b", false)];
    let kept = ordered(&cards, &PeekSettings::default());
    assert_eq!(names(&kept), ["a", "b"]);
}

#[test]
fn an_urgent_card_comes_first_and_does_not_make_way() {
    let cards = [peek("music", false), peek("agents", true)];
    let wished = settings(&["music", "agents"], &[]);
    let order = ordered(&cards, &wished);
    for since in [0.0, ROTATE_MS, ROTATE_MS * 5.0] {
        assert_eq!(names(&shown(&order, &wished, wished.columns(), since)), ["agents"]);
    }
}

#[test]
fn cards_take_turns_unless_that_is_switched_off() {
    let cards = [peek("a", false), peek("b", false), peek("c", false)];
    let mut wished = PeekSettings::default();
    let order = ordered(&cards, &wished);
    let at = |wished: &PeekSettings, since| names(&shown(&order, wished, wished.columns(), since));
    assert_eq!(at(&wished, ROTATE_MS - 1.0), ["a"]);
    assert_eq!(at(&wished, ROTATE_MS), ["b"]);
    assert_eq!(at(&wished, ROTATE_MS * 3.0), ["a"]);
    wished.layout = PeekLayout::Dual;
    assert_eq!(at(&wished, 0.0), ["a", "b"]);
    assert_eq!(at(&wished, ROTATE_MS), ["c"]);
    wished.rotates = false;
    assert_eq!(at(&wished, ROTATE_MS), ["a", "b"]);
    assert!(shown(&[], &wished, 1, 0.0).is_empty());
}

#[test]
fn an_item_under_the_pointer_brings_the_card_about_it() {
    let cards = [peek("music", false), peek("agents", false)];
    let mut wished = PeekSettings::default();
    let found = |wished: &PeekSettings, item| {
        for_item(&cards, item, wished).map(|card| card.plugin.clone())
    };
    assert_eq!(found(&wished, "agents/item").as_deref(), Some("agents"));
    assert_eq!(found(&wished, "unknown"), None);
    wished.follows_item = false;
    assert_eq!(found(&wished, "agents/item"), None);
}

#[test]
fn the_choices_are_kept_and_missing_ones_are_the_usual() {
    let read = |text: &str| serde_json::from_str::<PeekSettings>(text).unwrap();
    let usual = read("{}");
    assert_eq!(
        (usual.empty, usual.layout),
        (WhenEmpty::Clock, PeekLayout::Single)
    );
    assert!(usual.rotates && usual.follows_item);
    let chosen = read(r#"{"empty":"hide","layout":"dual","rotates":false}"#);
    assert_eq!(
        (chosen.empty, chosen.layout),
        (WhenEmpty::Hide, PeekLayout::Dual)
    );
    assert!(!chosen.rotates);
    let messy = settings(&["a", "", "b", "a"], &["", "c", "c"]).cleaned();
    assert_eq!(messy.order, ["a", "b"]);
    assert_eq!(messy.hidden, ["c"]);
}

#[test]
fn the_day_and_clock_follow_the_local_offset_and_know_when_the_next_minute_starts() {
    let epoch = day_clock(0.0, 0);
    assert_eq!(
        (epoch.month, epoch.day, epoch.weekday, epoch.hour, epoch.minute),
        (1, 1, 3, 0, 0)
    );
    assert_eq!(epoch.next_minute_ms, 60_000.0);
    let friday = day_clock(1_798_209_015_000.0, 8 * 3_600);
    assert_eq!(
        (friday.month, friday.day, friday.weekday, friday.hour, friday.minute),
        (12, 25, 4, 22, 30)
    );
    assert_eq!(friday.next_minute_ms, 1_798_209_060_000.0);
}

#[test]
fn pages_open_where_the_user_left_them_unless_something_waits() {
    use crate::bar::peek::Pages;

    let mut pages = Pages::default();
    pages.open(false);
    assert!(!pages.is_paged() && pages.at() == 0 && !pages.step(true));
    assert!(pages.set(2));
    pages.open(false);
    assert_eq!((pages.at(), pages.count()), (1, 3));
    assert!(pages.step(true) && !pages.step(true));
    pages.open(true);
    assert_eq!(pages.at(), 0);
    assert!(!pages.step(false));
    pages.open(false);
    assert_eq!(pages.at(), 2);
    pages.set(1);
    assert_eq!(pages.at(), 1);
    pages.set(0);
    assert!(pages.at() == 0 && !pages.is_paged());
}

#[test]
fn a_paged_glance_has_one_height_for_all_its_pages() {
    let one = PeekSettings::default();
    let two = PeekSettings { rows: 9, ..PeekSettings::default() }.cleaned();
    assert_eq!((one.rows, two.rows), (1, 2));
    assert_eq!(one.paged_size(220.0, 36.0, 800.0), (456.0, 162.0));
    assert_eq!(two.paged_size(220.0, 36.0, 800.0).1, 272.0);
}
