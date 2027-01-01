use app_kit::list::ListDone;
use fuyu_view::{Selection, SendWhen, input, menu, menu_item};
use gpui::{App, EventEmitter, Keystroke, SharedString, Subscription, VisualContext};

use super::*;

#[derive(Clone, Copy, Debug)]
enum Landing {
    Row,
    Cell,
    EmptyList,
    EmptyGrid,
}

use Landing::*;

impl Landing {
    fn row(self) -> Option<&'static str> {
        matches!(self, Row | Cell).then_some("slot")
    }

    fn dock(self, action: &str) -> List {
        let rows = self.row().map(|id| row_item(id, "工具"));
        let dock = List::of("dock", rows).name("停靠栏").takes(action);
        match self {
            Cell | EmptyGrid => dock.grid(Columns::Count(2)).look(Look::Tile),
            Row | EmptyList => dock,
        }
    }

    fn position(self, cx: &mut VisualTestContext) -> Point<Pixels> {
        match self {
            Row => center(cx, Role::ListItem, "工具"),
            Cell => center(cx, Role::GridCell, "工具"),
            EmptyList => center(cx, Role::List, "停靠栏"),
            EmptyGrid => center(cx, Role::Grid, "停靠栏"),
        }
    }

    fn submit(self, cx: &mut VisualTestContext) {
        let position = self.position(cx);
        enter(cx, position);
        cx.simulate_event(FileDropEvent::Submit { position });
    }
}

#[derive(Clone, Copy, Debug)]
enum Timing {
    OldFrame,
    Queued,
}

fn during_drop(cx: &mut VisualTestContext, page: &Entity<Page>, position: Point<Pixels>, timing: Timing, replacements: impl IntoIterator<Item = Node>) {
    enter(cx, position);
    cx.update(|window, cx| {
        let submit = || PlatformInput::FileDrop(FileDropEvent::Submit { position });
        if matches!(timing, Timing::Queued) {
            window.dispatch_event(submit(), cx);
        }
        for tree in replacements {
            page.update(cx, |page, cx| page.set(tree, window, cx));
        }
        if matches!(timing, Timing::OldFrame) {
            window.dispatch_event(submit(), cx);
        }
    });
    cx.run_until_parked();
}

type Drops = Rc<RefCell<Vec<Option<SharedString>>>>;

fn watch<T: EventEmitter<ListDone> + 'static>(entity: &Entity<T>, log: Drops, cx: &mut App) -> Subscription {
    cx.subscribe(entity, move |_, event: &ListDone, _| match event {
        ListDone::Files(_) => log.borrow_mut().push(None),
        ListDone::FilesOn { id, .. } => log.borrow_mut().push(Some(id.clone())),
        _ => {}
    })
}

fn forwarded(row: Option<&str>) -> Value {
    let mut act = expected("dock", row);
    act["action"] = json!("\"forward\"");
    act
}

#[gpui::test]
fn a_changed_receiver_discards_both_old_hits_and_queued_drops(cx: &mut TestAppContext) {
    for hit in [Row, Cell, EmptyList, EmptyGrid] {
        for timing in [Timing::OldFrame, Timing::Queued] {
            let (page, sent, cx) = show(cx, hit.dock("files"), false);
            let emitted = Drops::default();
            let _heard = cx.update(|_, cx| {
                let page = page.read(cx);
                if let Some(list) = page.list("dock") {
                    watch(&list, emitted.clone(), cx)
                } else {
                    watch(&page.grid("dock").unwrap(), emitted.clone(), cx)
                }
            });
            let position = hit.position(cx);
            during_drop(cx, &page, position, timing, [hit.dock("forward").into()]);
            let row = match timing {
                Timing::Queued => hit.row(),
                Timing::OldFrame => None,
            };
            assert_eq!(emitted.take(), [row.map(SharedString::from)], "{hit:?} {timing:?}");
            assert!(sent.take().is_empty(), "{hit:?} {timing:?}");
            hit.submit(cx);
            assert_eq!(sent.take(), [forwarded(hit.row())], "{hit:?} {timing:?}");
        }
    }
}

#[gpui::test]
fn a_new_paint_cannot_adopt_a_queued_drop_on_the_group_heading(cx: &mut TestAppContext) {
    for hit in [Row, Cell] {
        let grouped = |action| hit.dock(action).group("tools", "常用", 1);
        let (page, sent, cx) = show(cx, grouped("files"), false);
        let position = center(cx, Role::Button, "常用");
        enter(cx, position);
        cx.update(|window, cx| {
            window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Submit { position }), cx);
            page.update(cx, |page, cx| page.set(grouped("forward").into(), window, cx));
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        assert!(sent.take().is_empty());
        let position = center(cx, Role::Button, "常用");
        enter(cx, position);
        cx.simulate_event(FileDropEvent::Submit { position });
        assert_eq!(sent.take(), [forwarded(None)]);
    }
}

#[gpui::test]
fn returning_to_the_same_action_does_not_restore_old_drops(cx: &mut TestAppContext) {
    for hit in [Row, EmptyGrid] {
        let (page, sent, cx) = show(cx, hit.dock("files"), false);
        for timing in [Timing::OldFrame, Timing::Queued] {
            let mut closed = hit.dock("files");
            closed.takes = false;
            for middle in [hit.dock("forward"), closed, List::of("other", [])] {
                let position = hit.position(cx);
                during_drop(cx, &page, position, timing, [middle.into(), hit.dock("files").into()]);
                assert!(sent.take().is_empty(), "{hit:?} {timing:?}");
                hit.submit(cx);
                assert_eq!(sent.take(), [expected("dock", hit.row())]);
            }
        }
    }
}

#[gpui::test]
fn only_a_fresh_non_receiver_passes_files_to_the_outer_target(cx: &mut TestAppContext) {
    for hit in [Cell, EmptyList] {
        for timing in [Timing::OldFrame, Timing::Queued] {
            let (page, sent, cx) = show(cx, hit.dock("files"), false);
            let mut closed = hit.dock("files");
            closed.takes = false;
            let position = hit.position(cx);
            during_drop(cx, &page, position, timing, [closed.into()]);
            assert!(sent.take().is_empty());
            hit.submit(cx);
            assert_eq!(sent.take(), [json!("outer")]);
        }
    }
}

#[gpui::test]
fn replacing_the_list_with_a_grid_detaches_even_a_still_live_list(cx: &mut TestAppContext) {
    for (old, new) in [(Row, Cell), (EmptyList, EmptyGrid)] {
        for timing in [Timing::OldFrame, Timing::Queued] {
            let (page, sent, cx) = show(cx, old.dock("files"), false);
            let list = cx.update(|_, cx| page.read(cx).list("dock").unwrap());
            let emitted = Drops::default();
            let _heard = cx.update(|_, cx| watch(&list, emitted.clone(), cx));
            let position = old.position(cx);
            during_drop(cx, &page, position, timing, [new.dock("forward").into()]);
            assert_eq!(emitted.take(), [old.row().map(SharedString::from)]);
            assert!(sent.take().is_empty());
            new.submit(cx);
            assert_eq!(sent.take(), [forwarded(new.row())]);
        }
    }
}

#[gpui::test]
fn the_same_receiver_keeps_blank_and_stale_drops_while_a_neighbor_changes(cx: &mut TestAppContext) {
    for hit in [Row, Cell, EmptyList, EmptyGrid] {
        let pair = |action| column([hit.dock("files"), List::of("other", [row_item("slot", "旁边")]).takes(action)]);
        let (page, sent, cx) = show(cx, pair("files"), false);
        for (timing, action) in [(Timing::OldFrame, "forward"), (Timing::Queued, "files")] {
            let position = hit.position(cx);
            during_drop(cx, &page, position, timing, [pair(action).into()]);
            assert_eq!(sent.take(), [expected("dock", None)], "{hit:?} {timing:?}");
            hit.submit(cx);
            assert_eq!(sent.take(), [expected("dock", hit.row())]);
        }
    }
}

#[gpui::test]
fn one_window_changing_its_receiver_does_not_rebind_another_dock(cx: &mut TestAppContext) {
    let (_, other_log, other) = show(cx, Cell.dock("files"), false);
    let handle = other.window_handle();
    let mut other = VisualTestContext::from_window(handle, cx);
    let (page, sent, here) = show(cx, Cell.dock("files"), false);
    let position = Cell.position(here);
    during_drop(here, &page, position, Timing::Queued, [Cell.dock("forward").into()]);
    assert!(sent.take().is_empty());
    Cell.submit(&mut other);
    assert_eq!(other_log.take(), [expected("dock", Some("slot"))]);
    Cell.submit(here);
    assert_eq!(sent.take(), [forwarded(Some("slot"))]);
    assert!(other_log.take().is_empty());
}

#[gpui::test]
fn switching_file_actions_preserves_the_editor_selection_paging_menu_and_sort(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let editing = |action| {
            let pin = menu_item("pin", "置顶").shortcut("Delete").on("pin");
            let field = input("note", "备注").send(SendWhen::Enter).on("write");
            let rows = vec![
                row_item("slot", "工具").menu(menu("操作", [pin])),
                row_item("other", "其他").extra(field),
            ];
            let dock = list("dock", 3).with_rows(rows).selection(Selection::Multi, "pick").sorts("move").takes(action);
            if grid { dock.grid(Columns::Count(1)).look(Look::Tile) } else { dock }
        };
        let (page, sent, cx) = show(cx, editing("files"), false);
        let selected = vec![SharedString::from("other")];
        cx.update(|window, cx| page.update(cx, |page, cx| {
            page.input("note").unwrap().update(cx, |field, cx| field.insert("草稿", window, cx));
            if let Some(list) = page.list("dock") {
                list.update(cx, |list, cx| list.choose(selected.clone(), cx));
            } else {
                page.grid("dock").unwrap().update(cx, |grid, cx| grid.choose(selected.clone(), cx));
            }
        }));
        assert!(sent.requests().contains(&("dock".into(), 2, 3)));
        let hit = if grid { Cell } else { Row };
        let position = hit.position(cx);
        during_drop(cx, &page, position, Timing::Queued, [editing("forward").into()]);
        assert!(sent.take().is_empty());
        assert!(sent.requests().contains(&("dock".into(), 2, 3)));
        cx.update(|window, cx| page.update(cx, |page, cx| {
            assert!(page.put_rows("dock", 2, vec![row_item("end", "最后")], window, cx));
            assert_eq!(page.input("note").unwrap().read(cx).text(cx).as_ref(), "草稿");
            if let Some(list) = page.list("dock") {
                assert_eq!(list.read(cx).chosen(), selected);
            } else {
                assert_eq!(page.grid("dock").unwrap().read(cx).chosen(), selected);
            }
        }));
        let position = hit.position(cx);
        during_drop(cx, &page, position, Timing::OldFrame, [editing("forward").into()]);
        assert_eq!(sent.take(), [forwarded(None)]);
        cx.update(|window, cx| page.update(cx, |page, cx| {
            assert!(page.put_rows("dock", 2, vec![row_item("end", "最后")], window, cx));
            for key in ["delete", "alt-down"] {
                let stroke = Keystroke::parse(key).unwrap();
                let handled = if let Some(list) = page.list("dock") {
                    list.update(cx, |list, cx| list.steer(&stroke, window, cx))
                } else {
                    page.grid("dock").unwrap().update(cx, |grid, cx| grid.steer(&stroke, window, cx))
                };
                assert!(handled);
            }
        }));
        assert_eq!(sent.take(), [
            json!({ "action": "\"pin\"", "list": "dock", "row": "slot", "value": ["slot"] }),
            json!({ "action": "\"move\"", "list": "dock", "row": "slot", "value": "end" }),
        ]);
    }
}
