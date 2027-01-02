use std::{cell::RefCell, rc::Rc};

use app_kit::{Spec, Theme, install, list::{ListDone, ListEvent}};
use fuyu_api::{Edit, UserAct};
use fuyu_view::{Action, Columns, List, Node, Row, Selection, button, column, input, list, menu, menu_item, popover, row_item, textarea};
use gpui::{Context, Entity, Role, SharedString, TestAppContext, VisualTestContext, Window, px, size};
use serde_json::json;

use super::super::{At, Shown, row_files, row_menu};
use crate::{Event, Page};

mod drafts;

type Actions = Rc<RefCell<Vec<UserAct>>>;

fn open(cx: &mut TestAppContext) -> (Entity<Page>, Actions, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let actions = Actions::default();
    let sent = actions.clone();
    let (page, cx) = cx.add_window_view(|_, _| Page::new(move |event| {
        if let Event::Act(act) = event {
            sent.borrow_mut().push(act);
        }
    }));
    (page, actions, cx)
}

fn items(grid: bool, total: u32) -> List {
    let made = list("items", total).selection(Selection::Single, "pick").takes("drop");
    if grid { made.grid(Columns::Count(2)) } else { made }
}

fn segment(from: u32, first: u32) -> Vec<Row> {
    (from..from + 40).map(|at| {
        let id = if at == from { first } else { at };
        row_item(format!("r{id}"), format!("记录 {id}")).on(id)
    }).collect()
}

fn assert_segment(page: &Page, from: u32, first: u32) {
    let kept = &page.kept.lists["items"];
    for at in from..from + 40 {
        let id = if at == from { first } else { at };
        let expected = SharedString::from(format!("r{id}"));
        assert_eq!(kept.fresh_place(&expected), Some(at as usize));
        assert_eq!(kept.rows[&(at as usize)].row.id, expected.as_ref());
    }
}

#[gpui::test]
fn windows_with_different_cache_depths_accept_either_order(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for order in [[0, 40], [40, 0]] {
            let mut windows = Vec::new();
            for warm in [true, false] {
                let (view, actions, cx) = open(cx);
                cx.update(|window, cx| view.update(cx, |page, cx| {
                    page.set(items(grid, 80).into(), window, cx);
                    assert!(page.put_rows("items", 0, segment(0, 0), window, cx));
                    if warm {
                        assert!(page.put_rows("items", 40, segment(40, 40), window, cx));
                    }
                    let old = page.list_ends().unwrap().remove(0);
                    assert_eq!(old.last_loaded, warm);
                    assert!(page.rows_changed("items", cx));
                    let pending = page.list_ends().unwrap().remove(0);
                    assert_eq!(pending.generation.entity, old.generation.entity);
                    assert_ne!(pending.generation, old.generation);
                    assert!(!pending.last_loaded);
                    let mut tail = false;
                    for from in order {
                        let moved = 40 - from;
                        assert!(page.put_rows("items", from, segment(from, moved), window, cx));
                        assert_segment(page, from, moved);
                        tail |= from == 40;
                        let end = page.list_ends().unwrap().remove(0);
                        assert_eq!(end.generation, pending.generation);
                        assert_eq!(end.last_loaded, tail);
                    }
                    for (at, id) in [(0, 40), (40, 0)] {
                        assert_segment(page, at, id);
                        page.hear_list(&"items".into(), &ListEvent::Press { id: format!("r{id}").into(), at: at as usize });
                    }
                    let actions = actions.borrow();
                    assert_eq!(actions.len(), 2);
                    assert_eq!(actions[0].row.as_deref(), Some("r40"));
                    assert_eq!(actions[0].action, Action::of(&40));
                    assert_eq!(actions[1].row.as_deref(), Some("r0"));
                    assert_eq!(actions[1].action, Action::of(&0));
                }));
                windows.push(view);
            }
        }
    }
}

#[gpui::test]
fn three_way_rotation_and_repeated_refresh_keep_only_current_owners(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, _, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 120).into(), window, cx);
            for from in [0, 40, 80] {
                assert!(page.put_rows("items", from, segment(from, from), window, cx));
            }
            for firsts in [[40, 80, 0], [80, 0, 40], [0, 40, 80]] {
                assert!(page.rows_changed("items", cx));
                assert!(page.rows_changed("items", cx));
                assert!(page.put_rows("items", 80, vec![], window, cx));
                assert!(!page.list_ends().unwrap()[0].last_loaded);
                for from in [40, 0, 80] {
                    let first = firsts[from as usize / 40];
                    assert!(page.put_rows("items", from, segment(from, first), window, cx));
                    assert_eq!(page.list_ends().unwrap()[0].last_loaded, from == 80);
                }
                for (from, first) in [0, 40, 80].into_iter().zip(firsts) {
                    assert_segment(page, from, first);
                }
            }
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 40, segment(40, 0), window, cx));
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, segment(0, 0), window, cx));
            assert_segment(page, 0, 0);
            assert!(!page.list_ends().unwrap()[0].last_loaded);
        }));
    }
}

fn reply(id: &str, key: &str) -> Row {
    row_item(id, id).extra(input(key, "回复").value(id).on(id))
}

fn text(page: &Page, key: &str, cx: &Context<Page>) -> String {
    page.input(key).unwrap().read(cx).text(cx).to_string()
}

#[gpui::test]
fn input_follows_its_row_but_does_not_follow_a_reassigned_key(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 80).into(), window, cx);
            let pair = || vec![reply("b", "answer"), reply("c", "comment")];
            assert!(page.put_rows("items", 40, pair(), window, cx));
            assert!(page.edit("answer", Edit::Set("草稿".into()), window, cx));
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, pair(), window, cx));
            assert_eq!(text(page, "answer", cx), "草稿");
            assert!(page.put_rows("items", 40, vec![reply("a", "other")], window, cx));
            assert_eq!(text(page, "answer", cx), "草稿");
            let mut reversed = pair();
            reversed.reverse();
            assert!(page.put_rows("items", 0, reversed, window, cx));
            assert_eq!(text(page, "answer", cx), "草稿");
            assert_eq!(page.kept.lists["items"].fresh_place(&"b".into()), Some(1));
            assert!(!page.put_rows("items", 40, vec![reply("d", "answer")], window, cx));
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 40, vec![reply("d", "answer")], window, cx));
            assert_eq!(text(page, "answer", cx), "d");
            assert_eq!(text(page, "comment", cx), "c");
            assert!(page.put_rows("items", 1, vec![row_item("b", "乙")], window, cx));
            page.hear_typed("answer", &"新词".into(), false, &Action::default());
            let actions = actions.borrow();
            let last = actions.last().unwrap();
            assert_eq!(last.row.as_deref(), Some("d"));
            assert_eq!(last.action, Action::of(&"d"));
        }));
    }
}

#[gpui::test]
fn an_invalid_suffix_cannot_evict_or_partially_install_the_prefix(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, _, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            let tree = column([Node::from(input("search", "搜索")), items(grid, 120).into(), list("other", 80).into()]);
            page.set(tree.into(), window, cx);
            assert!(page.put_rows("other", 0, vec![reply("b", "reserved")], window, cx));
            assert!(page.put_rows("items", 40, vec![reply("b", "answer")], window, cx));
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 80, vec![reply("c", "comment")], window, cx));
            let pending = page.list_ends().unwrap();
            let nested = popover("详情", button("打开"), textarea("answer", "内容"));
            for last in [
                row_item("b", "重复行号"), row_item("c", "本轮重号"), reply("d", "answer"),
                reply("d", "comment"), reply("d", "search"), reply("d", "other"), reply("d", "reserved"),
                row_item("d", "嵌套重键").extra(nested), row_item("d", "　"),
            ] {
                let bad = vec![reply("b", "answer"), reply("next", "new"), last];
                assert!(!page.put_rows("items", 0, bad, window, cx));
                assert!(page.input("new").is_none());
                assert_eq!(text(page, "answer", cx), "b");
                assert_eq!(text(page, "reserved", cx), "b");
                assert_eq!(page.list_ends().unwrap(), pending);
            }
            assert!(!page.put_rows("items", 119, vec![reply("b", "answer"), row_item("x", "越界")], window, cx));
            assert_eq!(page.list_ends().unwrap(), pending);
            assert!(page.put_rows("items", 0, vec![row_item("b", "新行")], window, cx));
            assert!(page.input("answer").is_none());
            assert!(page.rows_changed("other", cx));
            assert!(page.put_rows("items", 40, vec![reply("new", "reserved")], window, cx));
            assert_eq!(text(page, "reserved", cx), "new");
            assert!(!page.put_rows("other", 0, vec![reply("b", "reserved")], window, cx));
            assert!(page.put_rows("other", 0, vec![reply("b", "free")], window, cx));
            assert_eq!(text(page, "reserved", cx), "new");
        }));
    }
}

fn menu_event(page: &Page, window: &mut Window, cx: &mut Context<Page>) -> ListDone {
    let kept = &page.kept.lists["items"];
    let open = row_menu(kept.menus.clone(), At::top(&page.shared), kept.revision);
    let rows = vec!["b".into()];
    let spec = open(&rows, window, cx);
    let item = spec.groups[0].items[0].inside[0].items[0].id.clone();
    ListDone::Menu { rows, item }
}

#[gpui::test]
fn moved_row_keeps_selection_but_old_menu_and_drop_are_invalid(cx: &mut TestAppContext) {
    let file = std::env::temp_dir().join("b.txt");
    let entry = |action: &str| {
        let branch = menu_item("more", "更多").inside("", [menu_item("do:it", "操作").on(action)]);
        row_item("b", "乙").menu(menu("选项", [branch])).files([file.to_string_lossy().into_owned()])
    };
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 80).into(), window, cx);
            assert!(page.put_rows("items", 0, vec![row_item("a", "甲")], window, cx));
            assert!(page.put_rows("items", 40, vec![entry("old")], window, cx));
            let name = SharedString::from("items");
            let kept = &page.kept.lists["items"];
            let entity = kept.entity.clone();
            match &entity {
                Shown::List(list) => list.update(cx, |list, cx| list.pick(Some("b".into()), cx)),
                Shown::Grid(grid) => grid.update(cx, |grid, cx| grid.pick(Some("b".into()), cx)),
            }
            let old_files = row_files(kept.files.clone(), kept.prober.state());
            let drop_on = |revision| ListDone::FilesOn { id: "b".into(), revision, paths: vec![file.clone()] };
            let old_drop = drop_on(kept.ways.file_target_revision.unwrap());
            let old_menu = menu_event(page, window, cx);
            assert!(page.rows_changed("items", cx));
            page.hear_done(&name, &old_menu, window, cx);
            page.hear_list(&name, &ListEvent::Pick { id: "b".into(), at: 40 });
            assert!(actions.borrow().is_empty());
            assert!(page.put_rows("items", 0, vec![entry("new")], window, cx));
            let current_drop = drop_on(page.kept.lists["items"].ways.file_target_revision.unwrap());
            let current_menu = menu_event(page, window, cx);
            assert!(page.put_rows("items", 40, vec![row_item("a", "甲")], window, cx));
            let picked = match &entity {
                Shown::List(list) => list.read(cx).picked(),
                Shown::Grid(grid) => grid.read(cx).picked(),
            };
            assert_eq!(picked.map(SharedString::as_ref), Some("b"));
            assert!(old_files(&["b".into()], window, cx).is_empty());
            let current = &page.kept.lists["items"];
            let files = row_files(current.files.clone(), current.prober.state());
            assert_eq!(files(&["b".into()], window, cx), [(file.clone(), false)]);
            page.hear_done(&name, &old_menu, window, cx);
            assert!(actions.borrow().is_empty());
            page.hear_done(&name, &old_drop, window, cx);
            page.hear_done(&name, &current_drop, window, cx);
            page.hear_done(&name, &current_menu, window, cx);
            let actions = actions.borrow();
            assert_eq!(actions.len(), 3);
            assert_eq!(actions[0].row, None);
            assert_eq!(actions[1].row.as_deref(), Some("b"));
            assert_eq!(actions[2].row.as_deref(), Some("b"));
            assert_eq!(actions[2].action, Action::of(&"new"));
            assert_eq!(actions[2].value, Some(json!(["b"])));
        }));
    }
}

fn visible_reply(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        tree.nodes.iter().any(|(_, node)| node.role() == Role::TextInput && node.label() == Some("回复"))
    })
}

#[gpui::test]
fn selected_ids_follow_the_rows_and_a_partial_menu_cannot_change_owner(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.update(|window, cx| view.update(cx, |page, cx| {
            let made = items(grid, 80).selection(Selection::Multi, "pick");
            page.set(made.into(), window, cx);
            for from in [0, 40] {
                assert!(page.put_rows("items", from, segment(from, from), window, cx));
            }
            let selected = vec![SharedString::from("r0"), SharedString::from("r40")];
            let entity = page.kept.lists["items"].entity.clone();
            match &entity {
                Shown::List(list) => list.update(cx, |list, cx| list.choose(selected.clone(), cx)),
                Shown::Grid(grid) => grid.update(cx, |grid, cx| grid.choose(selected.clone(), cx)),
            }
            assert!(page.rows_changed("items", cx));
            let batch = |from, first| {
                let mut rows = segment(from, first);
                let item = menu_item("open", "打开").on(first);
                rows[0] = row_item(format!("r{first}"), "记录").menu(menu("操作", [item]));
                rows
            };
            assert!(page.put_rows("items", 0, batch(0, 40), window, cx));
            let kept = &page.kept.lists["items"];
            let open = row_menu(kept.menus.clone(), At::top(&page.shared), kept.revision);
            let item = open(&selected, window, cx).groups[0].items[0].id.clone();
            assert!(page.put_rows("items", 40, batch(40, 0), window, cx));
            let chosen = match &entity {
                Shown::List(list) => list.read(cx).chosen(),
                Shown::Grid(grid) => grid.read(cx).chosen(),
            };
            assert_eq!(chosen, [SharedString::from("r40"), SharedString::from("r0")]);
            page.hear_done(&"items".into(), &ListDone::Menu { rows: selected, item }, window, cx);
            assert!(actions.borrow().is_empty());
        }));
    }
}

#[gpui::test]
fn a_cached_slot_cannot_draw_the_new_owners_input(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, _, cx) = open(cx);
        cx.simulate_resize(size(px(420.0), px(400.0)));
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 80).into(), window, cx);
            assert!(page.put_rows("items", 0, vec![reply("old", "answer")], window, cx));
        }));
        assert!(visible_reply(cx));
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 40, vec![reply("new", "answer")], window, cx));
            assert_eq!(text(page, "answer", cx), "new");
        }));
        assert!(!visible_reply(cx));
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.put_rows("items", 0, vec![reply("old", "different")], window, cx));
            assert_eq!(text(page, "answer", cx), "new");
        }));
        assert!(visible_reply(cx));
    }
}
