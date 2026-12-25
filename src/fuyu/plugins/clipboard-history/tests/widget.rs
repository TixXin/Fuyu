#[allow(dead_code)]
mod support;

use std::sync::Arc;

use clipboard_history::widget::{MORE, WIDGET, widget};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::view::Node;
use fuyu_plugin::{Env, Point, Row, Surface};
use fuyu_system_input::clipboard::Content;

use support::{World, act, ids, page};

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
fn a_tap_copies_and_the_last_row_opens_the_page() {
    let mut world = World::new();
    let island = Arc::new(FakeIsland::default());
    let place = Surface::new(Point::Widget, WIDGET);
    let mut fake = world.fake().serve::<IslandV1>(island.clone()).start();
    fake.show(&place);
    assert!(rows(&fake.render(&place)).is_empty());
    for words in ["one", "two", "three", "four"] {
        world.text(&mut fake, words);
    }
    let flat = |fake: &fuyu_plugin::fake::Fake<clipboard_history::History>| rows(&widget(fake.plugin(), 120, &Env::default()));
    let low = rows(&widget(fake.plugin(), 98, &Env::default()));
    assert_eq!(names(&low), ["four", "three"], "a low one has no row to spare for the count");
    assert_eq!(rows(&widget(fake.plugin(), 226, &Env::default())).len(), 4);
    let shown = flat(&fake);
    assert_eq!((names(&shown)[..2].to_vec(), shown[2].id.as_str()), (vec!["four".to_owned(), "three".to_owned()], MORE));
    fake.tap(&place, &shown[1].id);
    assert_eq!(world.clipboard.content().text, Content::text("three").text);
    let after = flat(&fake);
    assert_eq!((after.len(), names(&after)[0].as_str()), (2, "three"), "the word that it was copied takes one row");
    fake.hide(&place);
    assert_eq!(flat(&fake).len(), 3);
    let action = fuyu_plugin::view::Action::of(&clipboard_history::Act::Page);
    fake.act(&place, fuyu_plugin::api::UserAct { action, ..Default::default() });
    assert_eq!(island.asked(), [Some("main".to_owned())]);
}

#[test]
fn hiding_the_widget_leaves_the_search_on_the_page_alone_and_secrets_stay_masked() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    let place = Surface::new(Point::Widget, WIDGET);
    fake.show(&page());
    fake.show(&place);
    let secret = format!("ghp_{}", "a1B2".repeat(9));
    world.text(&mut fake, &secret);
    world.text(&mut fake, "plain");
    act(&mut fake, &clipboard_history::Act::Search, Some("plain"));
    fake.hide(&place);
    assert_eq!(ids(&mut fake).len(), 1);
    let shown = names(&rows(&fake.render(&place)));
    assert_eq!(shown.len(), 2, "the widget does not search");
    assert!(!shown.concat().contains(&secret[8..]));
}
