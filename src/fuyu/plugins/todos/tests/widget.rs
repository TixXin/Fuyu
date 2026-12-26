use std::sync::Arc;

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::holidays::{FakeHolidays, HolidaysV1};
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, Node, Row};
use fuyu_plugin::{Env, Point, Surface};
use fuyu_system_data::db::{DbV1, FakeDb, Page};
use todos::widget::{MORE, WIDGET, widget};
use todos::{Act, Todos};

const CARGO: &str = include_str!("../Cargo.toml");

fn rows(tree: &Node) -> Vec<Row> {
    match tree {
        Node::List(list) => list.rows.clone(),
        Node::Stack(stack) => stack.children.iter().flat_map(rows).collect(),
        _ => Vec::new(),
    }
}

fn names(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|row| row.title.iter().map(|span| span.text.as_str()).collect()).collect()
}

#[test]
fn the_card_shows_what_fits_checks_off_and_opens_the_page() {
    let (db, island) = (Arc::new(FakeDb::default()), Arc::new(FakeIsland::default()));
    for _ in 0..2 {
        db.answer(Page { columns: Vec::new(), rows: Vec::new() });
    }
    let mut fake = Fake::<Todos>::new()
        .manifest(CARGO)
        .at(1_800_000_000_000)
        .serve::<DbV1>(db)
        .serve::<HolidaysV1>(Arc::new(FakeHolidays::default()))
        .serve::<IslandV1>(island.clone())
        .start();
    let (page, card) = (Surface::new(Point::IslandPage, "main"), Surface::new(Point::Widget, WIDGET));
    fake.show(&page);
    fake.show(&card);
    assert!(rows(&fake.render(&card)).is_empty());
    for title in ["one", "two", "three", "four"] {
        fake.submit(&page, "new", title);
    }
    fake.submit(&card, "new", "five");
    fake.submit(&card, "new", "  ");
    let five = names(&rows(&widget(fake.plugin(), 400, &Env::default())));
    assert_eq!(five, ["one", "two", "three", "four", "five"], "the card takes one too, and nothing for blanks");
    let last = rows(&widget(fake.plugin(), 400, &Env::default()))[4].id.clone();
    fake.act(&page, UserAct { action: Action::of(&Act::Remove(last)), ..UserAct::default() });
    let shown = |fake: &Fake<Todos>, tall| rows(&widget(fake.plugin(), tall, &Env::default()));
    assert_eq!(names(&shown(&fake, 130)), ["one", "two"], "a low one has no row to spare for the count");
    assert_eq!(names(&shown(&fake, 226)), ["one", "two", "three", "four"]);
    let some = shown(&fake, 160);
    assert_eq!((some.len(), some[2].id.as_str()), (3, MORE));

    let first = some[0].id.clone();
    let act = |act: &Act| UserAct { action: Action::of(act), ..UserAct::default() };
    fake.act(&card, act(&Act::Check(first)));
    assert_eq!(names(&shown(&fake, 226)), ["two", "three", "four", "one"], "what is done goes last");
    fake.act(&card, act(&Act::Page(Some(some[1].id.clone()))));
    assert_eq!(island.asked(), [Some("main".to_owned())]);
}
