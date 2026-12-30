use fuyu_view::{List, Node};

use super::{ListEnd, Page};
use crate::walk::{Found, walk};

impl Page {
    pub fn body_list_ends(&self) -> Option<Vec<ListEnd>> {
        if self.shared.still {
            return None;
        }
        let mut lists = Vec::new();
        body_lists(self.tree.as_deref()?, &mut lists);
        lists.into_iter().map(|list| {
            let kept = self.kept.lists.get(&list.id)?;
            Some(kept.end(&list.id))
        }).collect()
    }
}

fn body_lists<'a>(node: &'a Node, lists: &mut Vec<&'a List>) {
    walk(node, &mut |found| {
        let empty = match found {
            Found::Input(input) => {
                for slot in [&input.before, &input.after].into_iter().flatten() {
                    body_lists(slot, lists);
                }
                return;
            }
            Found::List(list) => {
                lists.push(list);
                if list.total != 0 || !list.groups.is_empty() {
                    return;
                }
                &list.empty
            }
            Found::Table(table) if table.rows.is_empty() => &table.empty,
            Found::Timeline(timeline) if timeline.moments.is_empty() => &timeline.empty,
            _ => return,
        };
        if let Some(empty) = empty {
            body_lists(empty, lists);
        }
    });
}
