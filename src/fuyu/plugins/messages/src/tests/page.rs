use fuyu_plugin::Env;
use fuyu_plugin::view::{Node, check};

use crate::MessagesPlugin;
use crate::book::{Item, Kind};
use crate::page::page;

fn lists(node: &Node, found: &mut Vec<String>) {
    match node {
        Node::List(list) => found.push(format!("list {}", list.total)),
        Node::Tabs(tabs) => found.push(format!("tabs {}", tabs.items.len())),
        Node::Stack(stack) => {
            if stack.across && stack.narrow > 0 {
                found.push("panes".to_owned());
            }
            stack.children.iter().for_each(|child| lists(child, found));
        }
        _ => {}
    }
}

fn with_a_message() -> MessagesPlugin {
    let mut plugin = MessagesPlugin::default();
    plugin.posters.insert("@a/b/c".into(), "C".into());
    plugin.book.put(Item {
        id: "1".into(),
        source: "@a/b/c".into(),
        title: "小林".into(),
        body: "奶茶到了".into(),
        at_ms: 1,
        seen: false,
        code: None,
        kind: Kind::Words,
        mark: None,
        handed: true,
    });
    plugin
}

fn drawn(plugin: &MessagesPlugin, width: u32) -> Vec<String> {
    let made = page(plugin, width, &Env::default());
    assert_eq!(check(&made), Ok(()));
    let mut found = Vec::new();
    lists(&made, &mut found);
    found
}

#[test]
fn three_panes_become_one_at_a_time_when_it_is_narrow() {
    let mut plugin = with_a_message();
    assert_eq!(drawn(&plugin, 640), ["panes", "list 1"]);
    assert_eq!(drawn(&plugin, 360), ["tabs 2", "list 1"]);
    plugin.chosen = Some(("@a/b/c".into(), "1".into()));
    assert_eq!(drawn(&plugin, 640), ["panes", "list 1"]);
    assert_eq!(
        drawn(&plugin, 360),
        ["tabs 2"],
        "the message takes the place of the list"
    );
}
