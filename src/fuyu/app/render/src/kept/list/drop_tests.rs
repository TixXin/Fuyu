use std::{cell::RefCell, rc::Rc};

use app_kit::{Spec, Theme, install, stage};
use fuyu_view::{Columns, List, Look, Node, column, list, row_item};
use gpui::{
    AppContext, Context, Entity, ExternalPaths, FileDropEvent, InteractiveElement, IntoElement,
    ParentElement, Pixels, PlatformInput, Point, Render, Role, Styled, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
};
use serde_json::{Value, json};

use crate::{Event, Page};

mod receiver;

#[derive(Default)]
struct Events {
    actions: Vec<Value>,
    requests: Vec<(String, u32, u32)>,
}

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Events>>);

impl Log {
    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut self.0.borrow_mut().actions)
    }

    fn requests(&self) -> Vec<(String, u32, u32)> {
        std::mem::take(&mut self.0.borrow_mut().requests)
    }
}

struct Outer {
    page: Entity<Page>,
    picture: bool,
    log: Log,
}

impl Render for Outer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let inner = if self.picture {
            Page::picture_of(&self.page, window, cx)
        } else {
            Some(self.page.clone().into_any_element())
        };
        let outer = div().id("outer").size_full().on_drop(move |_: &ExternalPaths, _, _| {
            log.0.borrow_mut().actions.push(json!("outer"));
        });
        stage(Theme::of(cx), outer.children(inner))
    }
}

fn show(cx: &mut TestAppContext, tree: impl Into<Node>, picture: bool) -> (Entity<Page>, Log, &mut VisualTestContext) {
    let log = Log::default();
    let (sent, outer) = (log.clone(), log.clone());
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (root, cx) = cx.add_window_view(|_, cx| {
        let page = cx.new(|_| Page::new(move |event| {
            match event {
                Event::Act(act) => sent.0.borrow_mut().actions.push(serde_json::to_value(act).unwrap()),
                Event::Rows { list, from, to } => sent.0.borrow_mut().requests.push((list, from, to)),
                _ => {}
            }
        }));
        Outer { page, picture, log: outer }
    });
    cx.simulate_resize(size(px(420.0), px(500.0)));
    cx.simulate_accessibility_activation();
    let page = cx.update(|window, cx| {
        let page = root.read(cx).page.clone();
        page.update(cx, |page, cx| page.set(tree.into(), window, cx));
        page
    });
    cx.run_until_parked();
    (page, log, cx)
}

fn center(cx: &mut VisualTestContext, role: Role, label: &str) -> Point<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let node = tree.nodes.iter().find(|(_, node)| node.role() == role && node.label() == Some(label)).unwrap();
        let b = node.1.bounds().unwrap();
        let scale = f64::from(window.scale_factor());
        point(px(((b.x0 + b.x1) / (2.0 * scale)) as f32), px(((b.y0 + b.y1) / (2.0 * scale)) as f32))
    })
}

fn enter(cx: &mut VisualTestContext, position: Point<Pixels>) {
    let paths = ExternalPaths(vec!["z.txt".into(), "甲 图.png".into(), "z.txt".into()].into());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    cx.simulate_event(FileDropEvent::Pending { position });
}

fn expected(list: &str, row: Option<&str>) -> Value {
    let mut act = json!({ "action": "\"files\"", "list": list, "value": ["z.txt", "甲 图.png", "z.txt"] });
    if let Some(row) = row {
        act["row"] = json!(row);
    }
    act
}

#[gpui::test]
fn only_the_list_under_submit_tells_the_plugin_and_keeps_path_order(cx: &mut TestAppContext) {
    let first = List::of("first", [row_item("same", "第一行")]).takes("files");
    let dock = List::of("dock", [row_item("same", "左边"), row_item("editor", "右边")])
        .grid(Columns::Count(2)).look(Look::Tile).takes("files");
    let empty = List::of("empty", []).name("空列表").takes("files");
    let plain = List::of("plain", [row_item("plain", "普通行")]);
    let (_, log, cx) = show(cx, column([first, dock, empty, plain]), false);
    let left = center(cx, Role::GridCell, "左边");
    let right = center(cx, Role::GridCell, "右边");
    let row = center(cx, Role::ListItem, "第一行");
    let empty = center(cx, Role::List, "空列表");
    let plain = center(cx, Role::ListItem, "普通行");
    for (position, want) in [
        (right, expected("dock", Some("editor"))),
        (row, expected("first", Some("same"))),
        (left, expected("dock", Some("same"))),
        (empty, expected("empty", None)),
        (plain, json!("outer")),
    ] {
        enter(cx, left);
        cx.simulate_event(FileDropEvent::Submit { position });
        assert_eq!(log.take(), [want]);
    }
}

#[gpui::test]
fn a_reused_id_waits_for_its_new_frame_and_pending_pages_have_no_row(cx: &mut TestAppContext) {
    let grid = list("dock", 1).grid(Columns::Count(1)).takes("files").with_rows(vec![row_item("slot", "旧图标")]);
    let (page, log, cx) = show(cx, grid, false);
    let position = center(cx, Role::GridCell, "旧图标");
    enter(cx, position);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            assert!(page.put_rows("dock", 0, vec![row_item("slot", "新图标")], window, cx));
        });
        window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Submit { position }), cx);
    });
    cx.run_until_parked();
    assert_eq!(log.take(), [expected("dock", None)]);
    let position = center(cx, Role::GridCell, "新图标");
    enter(cx, position);
    cx.simulate_event(FileDropEvent::Submit { position });
    assert_eq!(log.take(), [expected("dock", Some("slot"))]);
    cx.update(|_, cx| page.update(cx, |page, cx| assert!(page.rows_changed("dock", cx))));
    cx.run_until_parked();
    enter(cx, position);
    cx.simulate_event(FileDropEvent::Submit { position });
    assert_eq!(log.take(), [expected("dock", None)]);
}

#[gpui::test]
fn a_drop_already_queued_for_the_page_cannot_target_a_reused_id(cx: &mut TestAppContext) {
    let dock = |title| List::of("dock", [row_item("slot", title)]).takes("files");
    let (page, log, cx) = show(cx, dock("原图标"), false);
    let position = center(cx, Role::ListItem, "原图标");
    enter(cx, position);
    cx.update(|window, cx| {
        window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Submit { position }), cx);
        page.update(cx, |page, cx| page.set(dock("替换图标").into(), window, cx));
    });
    cx.run_until_parked();
    assert_eq!(log.take(), [expected("dock", None)]);
    let position = center(cx, Role::ListItem, "替换图标");
    enter(cx, position);
    cx.simulate_event(FileDropEvent::Submit { position });
    assert_eq!(log.take(), [expected("dock", Some("slot"))]);
}

#[gpui::test]
fn a_picture_neither_receives_files_nor_blocks_the_outer_drop(cx: &mut TestAppContext) {
    let list = List::of("dock", [row_item("a", "图标")]).takes("files");
    let (_, log, cx) = show(cx, list, true);
    let position = center(cx, Role::ListItem, "图标");
    enter(cx, position);
    cx.simulate_event(FileDropEvent::Submit { position });
    assert_eq!(log.take(), [json!("outer")]);
}
