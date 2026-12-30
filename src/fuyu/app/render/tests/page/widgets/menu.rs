mod lifetime;

use app_render::Page;
use fuyu_api::Edit;
use fuyu_view::{Amount, List, Menu, Node, TableCell, button, column, input, menu, menu_item, popover, progress, row_item, table, table_column, table_row, text};
use gpui::{
    App, Entity, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Role, TestAppContext,
    VisualTestContext, Window, accesskit, point, px,
};
use serde_json::{Value, json};

use crate::support::{Seen, act, set, show};

#[derive(Clone, Copy)]
enum Runtime {
    Rust,
    Node,
}

const BOTH: [Runtime; 2] = [Runtime::Rust, Runtime::Node];

impl Runtime {
    fn menu(self, account: &str) -> Menu {
        match self {
            Self::Rust => menu("操作", [
                menu_item("more", "更多项").inside("云端", [
                    menu_item("sync:1", "同步").shortcut("Ctrl+E").on(json!({ "sync": account })),
                ]),
            ]),
            Self::Node => {
                let wire = json!({ "menu": { "name": "操作", "groups": [{ "items": [{
                    "id": "more", "label": "更多项", "inside": [{ "title": "云端", "items": [{
                        "id": "sync:1", "label": "同步", "shortcut": "Ctrl+E", "on": json!({ "sync": account }).to_string()
                    }] }]
                }] }] } });
                let Node::Menu(menu) = serde_json::from_value(wire).unwrap() else { panic!("菜单声明") };
                *menu
            }
        }
    }
}

fn sent(account: &str) -> Value {
    json!({ "action": json!({ "sync": account }).to_string() })
}

fn open(cx: &mut VisualTestContext) {
    cx.press(Role::Button, "操作");
    cx.press(Role::MenuItem, "更多项");
    cx.need(Role::MenuItem, "同步");
}

fn down(cx: &mut VisualTestContext) -> Point<Pixels> {
    let at = cx.middle(Role::MenuItem, "同步");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    at
}

fn up(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn frame(menu: Menu, value: f64) -> Node {
    column([Node::from(menu), progress("进度", Amount::Value(value)).into()]).into()
}

#[gpui::test]
fn replacing_only_the_leaf_action_cancels_the_held_click_everywhere(cx: &mut TestAppContext) {
    for runtime in BOTH {
        for slot in ["root", "stack", "content"] {
            let tree = |account| {
                let menu = runtime.menu(account);
                match slot {
                    "root" => Node::from(menu),
                    "stack" => frame(menu, 0.0),
                    _ => popover("详情", button("展开"), menu).into(),
                }
            };
            let (page, told, cx) = show(cx, tree("A"));
            if slot == "content" {
                cx.press(Role::Button, "展开");
            }
            open(cx);
            let at = down(cx);
            set(&page, cx, tree("B"));
            up(cx, at);
            assert!(told.take().is_empty(), "{slot}");
            assert!(cx.node(Role::MenuItem, "同步").is_none());
            open(cx);
            cx.press(Role::MenuItem, "同步");
            assert_eq!(told.take(), [sent("B")]);
        }
    }
}

#[gpui::test]
fn unchanged_menu_finishes_a_held_click_despite_progress_updates(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let tree = |progress| frame(runtime.menu("A"), progress);
        let (page, told, cx) = show(cx, tree(0.0));
        open(cx);
        let at = down(cx);
        set(&page, cx, tree(0.3));
        set(&page, cx, tree(0.7));
        up(cx, at);
        assert_eq!(told.take(), [sent("A")]);
    }
}

#[gpui::test]
fn search_and_focus_survive_progress_and_a_staying_checkbox_acknowledgement(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let tree = |checked, value| {
            let mut menu = runtime.menu("A").search();
            let leaf = &mut menu.groups[0].items[0].inside[0].items[0];
            leaf.checked = Some(checked);
            leaf.stays = true;
            frame(menu, value)
        };
        let (page, told, cx) = show(cx, tree(false, 0.0));
        cx.keys("tab");
        let before = cx.update(|window, cx| window.focused(cx).unwrap());
        cx.keys("enter");
        cx.simulate_input("同步");
        set(&page, cx, tree(false, 0.4));
        assert!(cx.node(Role::MenuItem, "更多项").is_none());
        cx.need(Role::MenuItemCheckBox, "同步");
        cx.keys("enter");
        let mut expected = sent("A");
        expected["value"] = json!(true);
        assert_eq!(told.take(), [expected.clone()]);
        set(&page, cx, tree(true, 0.7));
        assert!(cx.node(Role::MenuItem, "更多项").is_none());
        cx.press(Role::MenuItemCheckBox, "同步");
        expected["value"] = json!(false);
        assert_eq!(told.take(), [expected]);
        cx.keys("escape");
        assert_eq!(cx.update(|window, cx| window.focused(cx)), Some(before));
    }
}

#[gpui::test]
fn an_open_submenu_cannot_confirm_a_new_binding_by_key(cx: &mut TestAppContext) {
    for runtime in BOTH {
        for key in ["enter", "secondary-e"] {
            let (page, told, cx) = show(cx, runtime.menu("A"));
            open(cx);
            set(&page, cx, runtime.menu("B"));
            cx.keys(key);
            assert!(told.take().is_empty());
            if cx.node(Role::MenuItem, "更多项").is_none() {
                cx.press(Role::Button, "操作");
            }
            cx.press(Role::MenuItem, "更多项");
            cx.keys(key);
            assert_eq!(told.take(), [sent("B")]);
        }
    }
}

#[gpui::test]
fn a_same_named_neighbour_cannot_take_over_or_cancel_the_unchanged_choice(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let pair = |first, second| column([runtime.menu(first), runtime.menu(second)]);
        let (page, told, cx) = show(cx, pair("A", "B"));
        open(cx);
        let at = down(cx);
        set(&page, cx, pair("A", "C"));
        up(cx, at);
        assert_eq!(told.take(), [sent("A")]);
        cx.wait(1000);
        open(cx);
        let at = down(cx);
        set(&page, cx, pair("C", "A"));
        up(cx, at);
        assert!(told.take().is_empty());
        let buttons: Vec<_> = cx.nodes().into_iter().filter(|node| node.role() == Role::Button && node.label() == Some("操作")).collect();
        assert_eq!(buttons.len(), 2);
        let bounds = buttons[1].bounds().unwrap();
        let at = cx.update(|window, _| center(bounds, window));
        cx.simulate_click(at, Modifiers::default());
        cx.press(Role::MenuItem, "更多项");
        cx.press(Role::MenuItem, "同步");
        assert_eq!(told.take(), [sent("A")]);
    }
}

fn center(bounds: accesskit::Rect, window: &Window) -> Point<Pixels> {
    let scale = f64::from(window.scale_factor());
    point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
}

fn target(cx: &mut VisualTestContext) -> accesskit::NodeId {
    cx.redraw();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (id, node) = tree.nodes.iter().find(|(_, node)| node.role() == Role::MenuItem && node.label() == Some("同步")).unwrap();
        assert!(node.supports_action(accesskit::Action::Click));
        *id
    })
}

fn activate(id: accesskit::NodeId, window: &mut Window, cx: &mut App) -> bool {
    let tree = window.last_a11y_tree_update().unwrap();
    let Some((_, node)) = tree.nodes.iter().find(|(key, _)| *key == id) else { return false };
    let position = center(node.bounds().unwrap(), window);
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    window.dispatch_event(MouseDownEvent { position, modifiers, button, click_count: 1, first_mouse: false }.to_platform_input(), cx);
    window.dispatch_event(MouseUpEvent { position, modifiers, button, click_count: 1 }.to_platform_input(), cx);
    true
}

#[gpui::test]
fn accessibility_clicks_are_scoped_to_the_displayed_action(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let (page, told, cx) = show(cx, runtime.menu("A"));
        open(cx);
        let old = target(cx);
        set(&page, cx, runtime.menu("A"));
        assert_eq!(target(cx), old);
        set(&page, cx, runtime.menu("B"));
        open(cx);
        let new = target(cx);
        assert_ne!(new, old);
        cx.update(|window, cx| assert!(!activate(old, window, cx)));
        assert!(told.take().is_empty());
        cx.update(|window, cx| assert!(activate(new, window, cx)));
        cx.run_until_parked();
        assert_eq!(told.take(), [sent("B")]);
    }
}

fn before_delivery(page: &Entity<Page>, cx: &mut VisualTestContext, next: Vec<Node>, redraw: bool) {
    let target = target(cx);
    let page = page.clone();
    cx.update(|window, cx| {
        assert!(activate(target, window, cx));
        window.defer(cx, move |window, cx| {
            page.update(cx, |page, cx| {
                for tree in next {
                    page.set(tree, window, cx);
                }
            });
            if redraw {
                window.refresh();
                window.draw(cx).clear(cx);
            }
        });
    });
    cx.run_until_parked();
}

#[gpui::test]
fn losing_an_identical_neighbour_cancels_a_queued_top_level_pick(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let mut menu = runtime.menu("A");
        menu.groups = std::mem::take(&mut menu.groups[0].items[0].inside);
        let (page, told, cx) = show(cx, column([menu.clone(), menu.clone()]));
        cx.press(Role::Button, "操作");
        before_delivery(&page, cx, vec![column([menu.clone()]).into()], false);
        assert!(told.take().is_empty());
        cx.press(Role::Button, "操作");
        before_delivery(&page, cx, vec![column([menu]).into()], true);
        assert_eq!(told.take(), [sent("A")]);
    }
}

#[gpui::test]
fn a_queued_choice_expires_even_if_the_original_declaration_returns_before_paint(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let mut blocked = runtime.menu("A");
        blocked.groups[0].items[0].disabled = true;
        let mut moved = runtime.menu("A");
        moved.groups[0].items[0].id = "other".into();
        let mut off = runtime.menu("A");
        off.groups[0].items[0].inside[0].items[0].disabled = true;
        for change in [Node::from(runtime.menu("B")), text("已移除").into(), blocked.into(), moved.into(), off.into()] {
            let (page, told, cx) = show(cx, runtime.menu("A"));
            open(cx);
            before_delivery(&page, cx, vec![change, runtime.menu("A").into()], false);
            assert!(told.take().is_empty());
            open(cx);
            cx.press(Role::MenuItem, "同步");
            assert_eq!(told.take(), [sent("A")]);
        }
    }
}

#[gpui::test]
fn a_held_choice_expires_across_intermediate_trees_even_without_a_frame(cx: &mut TestAppContext) {
    for runtime in BOTH {
        for change in [Node::from(runtime.menu("B")), text("已移除").into()] {
            let (page, told, cx) = show(cx, runtime.menu("A"));
            open(cx);
            let at = down(cx);
            cx.update(|window, cx| page.update(cx, |page, cx| {
                page.set(change, window, cx);
                page.set(runtime.menu("A").into(), window, cx);
            }));
            cx.redraw();
            up(cx, at);
            assert!(told.take().is_empty());
            open(cx);
            cx.keys("enter");
            assert_eq!(told.take(), [sent("A")]);
        }
    }
}

#[gpui::test]
fn moving_the_same_menu_to_another_stack_rejects_only_the_pending_choice(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let tree = |key| Node::from(column([runtime.menu("A")]).key(key));
        let (page, told, cx) = show(cx, tree("left"));
        open(cx);
        before_delivery(&page, cx, vec![tree("right")], false);
        assert!(told.take().is_empty());
        open(cx);
        cx.keys("enter");
        set(&page, cx, text("已移除"));
        assert_eq!(told.take(), [sent("A")]);
    }
}

#[gpui::test]
fn only_a_current_deferred_pick_hands_over_the_neighbouring_draft(cx: &mut TestAppContext) {
    for runtime in BOTH {
        for redraw in [false, true] {
            let tree = |account| column([Node::from(runtime.menu(account)), input("draft", "备注").on("edit").into()]).into();
            let (page, told, cx) = show(cx, tree("A"));
            open(cx);
            cx.update(|window, cx| page.update(cx, |page, cx| {
                assert!(page.edit("draft", Edit::Insert("草稿".into()), window, cx));
            }));
            before_delivery(&page, cx, vec![tree("B")], redraw);
            assert!(told.take().is_empty());
            open(cx);
            before_delivery(&page, cx, vec![tree("B")], redraw);
            assert_eq!(told.take(), [act("edit", "草稿"), sent("B")]);
        }
    }
}

#[gpui::test]
fn an_inline_row_menu_checks_the_row_and_the_list_refresh(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let row = |id, account| row_item(id, "条目").trail(runtime.menu(account));
        let (page, told, cx) = show(cx, List::of("files", [row("first", "A")]));
        open(cx);
        let at = down(cx);
        super::put(&page, cx, "files", vec![row("second", "A")]);
        up(cx, at);
        assert!(told.take().is_empty());
        open(cx);
        let target = target(cx);
        cx.update(|window, cx| {
            assert!(activate(target, window, cx));
            page.update(cx, |page, cx| {
                assert!(page.rows_changed("files", cx));
                assert!(page.put_rows("files", 0, vec![row("second", "A")], window, cx));
            });
        });
        cx.redraw();
        assert!(told.take().iter().all(|event| event.get("rows").is_some()));
        open(cx);
        cx.press(Role::MenuItem, "同步");
        let mut expected = sent("A");
        expected["list"] = json!("files");
        expected["row"] = json!("second");
        assert_eq!(told.take(), [expected]);
    }
}

#[gpui::test]
fn a_copied_table_cell_keeps_its_row_but_drops_old_choices(cx: &mut TestAppContext) {
    for runtime in BOTH {
        let tree = |account| table("jobs", [table_column("task", "任务")]).rows([
            table_row("one", [TableCell::default().node(column([runtime.menu(account)]))]),
        ]);
        let (page, told, cx) = show(cx, tree("A"));
        open(cx);
        let at = down(cx);
        set(&page, cx, tree("B"));
        up(cx, at);
        assert!(told.take().is_empty());
        open(cx);
        cx.press(Role::MenuItem, "同步");
        let mut expected = sent("B");
        expected["list"] = json!("jobs");
        expected["row"] = json!("one");
        assert_eq!(told.take(), [expected]);
    }
}
