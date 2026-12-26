use crate::bar::{
    items::{Offered, Placement, Zone},
    menu::{MenuItem, menu_rows, toggle},
};

fn item(id: &str, owner: &str, name: &str, label: Option<&str>) -> MenuItem {
    MenuItem {
        offered: Offered::new(id, Zone::Right, 0),
        owner: owner.to_owned(),
        owner_name: name.to_owned(),
        label: label.map(str::to_owned),
    }
}

fn items() -> Vec<MenuItem> {
    vec![
        item("usage", "usage", "用量", Some("用量环")),
        item("weather", "weather", "天气", None),
        item("clock.home", "clock", "世界时钟", None),
        item("clock.away", "clock", "世界时钟", None),
    ]
}

#[test]
fn rows_follow_the_arranged_order_and_carry_whether_each_item_is_shown() {
    let saved = [
        Placement::new("clock.away", Zone::Left),
        Placement {
            hidden: true,
            ..Placement::new("weather", Zone::Right)
        },
        Placement::new("gone", Zone::Right),
    ];
    let rows = menu_rows(&items(), &saved);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].id, "clock.away");
    assert!(rows.iter().all(|row| row.id != "gone"));
    let weather = rows.iter().find(|row| row.id == "weather");
    assert!(weather.is_some_and(|row| !row.shown));
}

#[test]
fn names_come_from_the_label_then_the_plugin() {
    let rows = menu_rows(&items(), &[]);
    let name = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .map(|row| row.name.as_str())
    };
    assert_eq!(name("usage"), Some("用量环"));
    assert_eq!(name("weather"), Some("天气"));
    assert_eq!(name("clock.home"), Some("世界时钟 · clock.home"));
    assert_eq!(name("clock.away"), Some("世界时钟 · clock.away"));
}

#[test]
fn toggling_hides_a_shown_item_and_shows_it_again() {
    let hidden = toggle(&items(), &[], "weather");
    assert_eq!(hidden.iter().filter(|item| item.hidden).count(), 1);
    let back = toggle(&items(), &hidden, "weather");
    assert!(back.iter().all(|item| !item.hidden));
    assert_eq!(toggle(&items(), &hidden, "nope"), hidden);
}

#[test]
fn a_plugin_without_a_name_goes_by_its_id() {
    let rows = menu_rows(&[item("rates", "stocks", "", None)], &[]);
    assert_eq!(rows[0].name, "stocks");
}
