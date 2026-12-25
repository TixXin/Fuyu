mod support;

use file_shelf::widget::{ALL, MORE, WIDGET, WIDGET_LIST, fits, widget};
use fuyu_plugin::view::Node;
use fuyu_plugin::{Env, Point, Row, Surface};

use support::World;

const MANY: [&str; 5] = ["C:/a.txt", "C:/b.txt", "C:/c.txt", "C:/d.txt", "C:/e.txt"];

fn place() -> Surface {
    Surface::new(Point::Widget, WIDGET)
}

fn rows(tree: &Node) -> Vec<Row> {
    match tree {
        Node::List(list) => list.rows.clone(),
        Node::Stack(stack) => stack.children.iter().flat_map(rows).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn files_are_dropped_dragged_and_opened_on_the_widget() {
    let world = World::with(&MANY);
    let mut fake = world.fake().setting("removeAfterDragOut", true).start();
    fake.show(&place());
    assert!(fake.texts(&place()).contains(&"把文件拖到这里".to_owned()));
    fake.drop_files(&place(), WIDGET_LIST, &MANY[..2]);
    fake.pass(1);
    let shown = rows(&fake.render(&place()));
    assert_eq!(shown.iter().map(|row| row.files.concat()).collect::<Vec<_>>(), ["C:/a.txt", "C:/b.txt"]);
    fake.tap(&place(), &shown[0].id);
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);
    fake.drag_out(&place(), WIDGET_LIST, &[&shown[0].id]);
    assert_eq!(rows(&fake.render(&place())).len(), 1);
}

#[test]
fn a_small_one_hands_out_all_files_at_once_and_a_flat_one_counts_the_rest() {
    let world = World::with(&MANY[..4]);
    let fake = world.pinned(&MANY);
    let small = rows(&widget(fake.plugin(), 96, 98, &Env::default()));
    assert_eq!((small.len(), small[0].id.as_str(), small[0].files.len()), (1, ALL, 4), "a missing file is not handed out");
    let flat = rows(&widget(fake.plugin(), 212, 98, &Env::default()));
    assert_eq!((flat.len(), flat[2].id.as_str()), (3, MORE));
    assert_eq!([fits(3, 98), fits(4, 98), fits(1, 10), fits(2, 10)], [3, 2, 1, 0]);
}
