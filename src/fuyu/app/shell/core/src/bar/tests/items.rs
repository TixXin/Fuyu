use crate::bar::{
    items::{
        Offered, Placement, Zone, arrange, ids_in_more, ids_in_zone, is_hidden, set_hidden,
        set_in_more, set_zone, show, step,
    },
    opens::{OpensError, OwnedPage, opens_page},
};

const ORDER: [(&str, Zone); 14] = [
    ("status-light", Zone::Left),
    ("center", Zone::Center),
    ("bar-clock", Zone::Center),
    ("unread", Zone::Right),
    ("mail", Zone::Right),
    ("update", Zone::Right),
    ("clock", Zone::Right),
    ("device-use", Zone::Right),
    ("shelf", Zone::Right),
    ("music", Zone::Right),
    ("usage-a", Zone::Right),
    ("usage-b", Zone::Right),
    ("session-count", Zone::Right),
    ("timer", Zone::Right),
];

fn offer(ids: &[&str]) -> Vec<Offered> {
    ids.iter()
        .map(|id| {
            let rank = ORDER.iter().position(|(known, _)| known == id);
            let zone = rank.map_or(Zone::Right, |rank| ORDER[rank].1);
            let rank = match *id {
                "usage-b" => 10,
                _ => rank.map_or(99, |rank| rank as u32),
            };
            let item = Offered::new(id, zone, rank);
            match *id {
                "bar-clock" | "peripheral-battery" | "unread" => item.off(),
                _ => item,
            }
        })
        .collect()
}

fn usual() -> Vec<Offered> {
    offer(&[
        "status-light",
        "mail",
        "update",
        "clock",
        "device-use",
        "shelf",
        "music",
        "usage-a",
        "usage-b",
        "session-count",
    ])
}

fn at(id: &str, zone: Zone) -> Placement {
    Placement::new(id, zone)
}

fn order(placements: &[Placement]) -> Vec<&str> {
    placements.iter().map(|item| item.id.as_str()).collect()
}

#[test]
fn with_nothing_saved_the_layout_follows_the_declared_order() {
    let offered = usual();
    let placements = arrange(&offered, &[]);
    assert_eq!(
        ids_in_zone(&placements, Zone::Left, &offered),
        ["status-light"]
    );
    let right: Vec<_> = offered[1..].iter().map(|item| item.id.clone()).collect();
    assert_eq!(ids_in_zone(&placements, Zone::Right, &offered), right);
}

#[test]
fn a_new_item_goes_right_after_the_item_that_comes_before_it_by_default() {
    let saved = [
        at("status-light", Zone::Left),
        at("music", Zone::Left),
        at("session-count", Zone::Right),
        at("mail", Zone::Right),
    ];
    let offered = offer(&[
        "status-light",
        "music",
        "session-count",
        "mail",
        "usage-a",
        "update",
    ]);
    assert_eq!(
        order(&arrange(&offered, &saved)),
        [
            "status-light",
            "music",
            "session-count",
            "mail",
            "update",
            "usage-a"
        ]
    );
    let offered = offer(&["session-count", "mail"]);
    let saved = [at("session-count", Zone::Right)];
    assert_eq!(order(&arrange(&offered, &saved)), ["mail", "session-count"]);
}

#[test]
fn a_saved_item_that_is_not_offered_keeps_its_place() {
    let saved = [at("clock", Zone::Left), at("status-light", Zone::Left)];
    let offered = offer(&["status-light", "music"]);
    let placements = arrange(&offered, &saved);
    assert_eq!(
        ids_in_zone(&placements, Zone::Left, &offered),
        ["status-light"]
    );
    let back = offer(&["status-light", "music", "clock"]);
    assert_eq!(
        ids_in_zone(&placements, Zone::Left, &back),
        ["clock", "status-light"]
    );
}

#[test]
fn moving_skips_items_of_the_other_zone_and_the_ones_not_listed() {
    let offered = usual();
    let listed: Vec<&str> = offered
        .iter()
        .map(|item| item.id.as_str())
        .filter(|id| *id != "update")
        .collect();
    let before = arrange(&offered, &[]);
    let mut moved = before.clone();
    assert!(step(&mut moved, "clock", false, &listed));
    assert_eq!(
        ids_in_zone(&moved, Zone::Right, &offered)[..3],
        ["clock", "update", "mail"]
    );
    let mut still = before.clone();
    assert!(!step(&mut still, "status-light", false, &listed));
    assert!(!step(&mut still, "session-count", true, &listed));
    assert_eq!(still, before);
}

#[test]
fn changing_sides_puts_the_item_last_there_and_hiding_keeps_its_place() {
    let offered = usual();
    let mut placements = arrange(&offered, &[]);
    set_zone(&mut placements, "session-count", Zone::Left);
    assert_eq!(
        ids_in_zone(&placements, Zone::Left, &offered),
        ["status-light", "session-count"]
    );
    let shown = placements.clone();
    set_hidden(&mut placements, "status-light", true);
    assert!(is_hidden(&placements, &offered, "status-light"));
    assert_eq!(
        ids_in_zone(&placements, Zone::Left, &offered),
        ["session-count"]
    );
    set_hidden(&mut placements, "status-light", false);
    assert_eq!(placements, shown);
}

#[test]
fn an_item_kept_in_the_panel_leaves_its_zone_and_comes_back_to_it() {
    let offered = usual();
    let before = arrange(&offered, &[]);
    let mut panel = before.clone();
    set_in_more(&mut panel, "music", true);
    assert_eq!(ids_in_more(&panel, &offered), ["music"]);
    assert!(!ids_in_zone(&panel, Zone::Right, &offered).contains(&"music".to_owned()));
    assert_eq!(order(&panel), order(&before));
    set_in_more(&mut panel, "music", false);
    assert_eq!(panel, before);
}

#[test]
fn hiding_wins_over_the_panel_and_showing_again_keeps_the_panel_choice() {
    let offered = usual();
    let mut panel = arrange(&offered, &[]);
    set_in_more(&mut panel, "music", true);
    set_hidden(&mut panel, "music", true);
    assert!(ids_in_more(&panel, &offered).is_empty());
    set_hidden(&mut panel, "music", false);
    set_zone(&mut panel, "music", Zone::Left);
    assert_eq!(ids_in_more(&panel, &offered), ["music"]);
    assert!(ids_in_more(&panel, &offer(&["mail"])).is_empty());
}

#[test]
fn an_item_that_is_off_by_default_stays_off_until_it_is_shown() {
    let offered = offer(&["status-light", "timer", "peripheral-battery"]);
    assert!(is_hidden(&[], &offered, "peripheral-battery"));
    assert!(!is_hidden(&[], &offered, "timer"));
    let mut placements = arrange(&offered, &[]);
    assert_eq!(ids_in_zone(&placements, Zone::Right, &offered), ["timer"]);
    set_hidden(&mut placements, "peripheral-battery", false);
    let again = arrange(&offered, &placements);
    assert_eq!(
        ids_in_zone(&again, Zone::Right, &offered),
        ["timer", "peripheral-battery"]
    );
}

#[test]
fn items_can_be_placed_into_the_centre() {
    let offered = usual();
    let mut placements = arrange(&offered, &[]);
    set_zone(&mut placements, "music", Zone::Center);
    assert_eq!(ids_in_zone(&placements, Zone::Center, &offered), ["music"]);
    let offered = offer(&["status-light", "bar-clock", "music"]);
    let mut placements = arrange(&offered, &[]);
    assert!(ids_in_zone(&placements, Zone::Center, &offered).is_empty());
    set_hidden(&mut placements, "bar-clock", false);
    assert_eq!(
        ids_in_zone(&placements, Zone::Center, &offered),
        ["bar-clock"]
    );
}

#[test]
fn an_item_put_on_the_bar_lands_at_its_declared_place() {
    let offered = offer(&["status-light", "unread", "mail", "music"]);
    let unread = &offered[1];
    let placed = arrange(&offered, &show(unread, &[]));
    assert_eq!(
        ids_in_zone(&placed, Zone::Right, &offered),
        ["unread", "mail", "music"]
    );
    let mut saved = arrange(&offered, &[]);
    set_hidden(&mut saved, "music", true);
    let placed = show(unread, &saved);
    assert_eq!(
        ids_in_zone(&placed, Zone::Right, &offered),
        ["unread", "mail"]
    );
    assert!(is_hidden(&placed, &offered, "music"));
}

#[test]
fn an_item_can_only_open_a_page_of_its_own_plugin() {
    let page = |id: &str, owner: &str| OwnedPage {
        id: id.to_owned(),
        owner: owner.to_owned(),
    };
    let pages = [page("world", "clock"), page("todo", "todos")];
    assert_eq!(opens_page("clock", None, &pages), Ok(None));
    assert_eq!(
        opens_page("clock", Some("world"), &pages),
        Ok(Some("world"))
    );
    assert_eq!(
        opens_page("clock", Some("todo"), &pages),
        Err(OpensError::BelongsTo("todos".to_owned()))
    );
    assert_eq!(
        opens_page("clock", Some("missing"), &pages),
        Err(OpensError::NoSuchPage)
    );
    assert_eq!(
        opens_page("clock", Some(""), &pages),
        Err(OpensError::NotAPageId)
    );
}

#[test]
fn items_of_the_same_rank_stand_in_the_same_order_however_they_arrive() {
    let mut offered = ["a", "b", "c"].map(|id| Offered::new(id, Zone::Right, 5));
    let expected = arrange(&offered, &[]);
    offered.reverse();
    assert_eq!(arrange(&offered, &[]), expected);
    offered.rotate_left(1);
    assert_eq!(arrange(&offered, &[]), expected);
}
