mod common;

use agents::Act;
use agents::widget::WIDGET;
use common::{CLAUDE, NOW, World, session};
use fuyu_contracts_agents::{Status, agents::Key};
use fuyu_plugin::api::{Point, Surface};
use fuyu_plugin::view::{Action, Node, Row};

fn rows(tree: &Node) -> Vec<Row> {
    match tree {
        Node::List(list) => list.rows.clone(),
        Node::Stack(stack) => stack.children.iter().flat_map(rows).collect(),
        _ => Vec::new(),
    }
}

fn name(row: &Row) -> String {
    row.title.iter().map(|span| span.text.as_str()).collect()
}

#[test]
fn the_card_puts_who_waits_first_and_a_row_goes_back_to_it() {
    let mut world = World::new();
    world.put(CLAUDE, vec![
        session("claudeCode", "a", Status::Working, NOW + 1),
        session("claudeCode", "b", Status::Waiting, NOW + 2),
        session("claudeCode", "c", Status::Working, NOW + 3),
    ]);
    let tree = world.tree(Surface::new(Point::Widget, WIDGET));
    let shown = rows(&serde_json::from_value(tree).expect("a node"));
    assert_eq!(shown.iter().map(name).collect::<Vec<_>>(), ["task b", "task c", "task a"]);
    assert_eq!(shown[0].on, Action::of(&Act::Jump(Key::new("claudeCode".into(), "b".into()))));
}
