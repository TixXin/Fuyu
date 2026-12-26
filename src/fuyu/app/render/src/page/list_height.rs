use std::{cell::RefCell, rc::Rc};

use app_kit::{Spec, Theme, install, stage, unit};
use fuyu_view::{Columns, Node, Row, SendWhen, column, input, list, row_item};
use gpui::{AppContext, Context, Entity, IntoElement, Render, Role, TestAppContext, VisualTestContext, Window, px, size};

use super::{Event, Page};

struct Root(Entity<Page>);

impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(Theme::of(cx), self.0.clone())
    }
}

fn show(cx: &mut TestAppContext, send: impl Fn(Event) + 'static) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (root, cx) = cx.add_window_view(|_, cx| Root(cx.new(|_| Page::new(send).list_height(100.0))));
    cx.simulate_resize(size(px(420.0), px(1100.0)));
    cx.simulate_accessibility_activation();
    let page = cx.update(|_, cx| root.read(cx).0.clone());
    (page, cx)
}

fn rows(total: u32) -> Vec<Row> {
    (0..total).map(|i| row_item(format!("r{i}"), format!("第 {i} 行"))).collect()
}

fn tree(total: u32, inline: bool) -> Node {
    let items = |id| {
        let made = list(id, total).name(id);
        if inline { made.with_rows(rows(total)) } else { made }
    };
    column([
        Node::from(input("draft", "草稿").send(SendWhen::Enter)),
        items("list").into(),
        items("grid").grid(Columns::Count(2)).into(),
    ]).into()
}

fn heights(cx: &mut VisualTestContext) -> [f64; 2] {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let scale = f64::from(window.scale_factor()) * f64::from(f32::from(unit(1.0).to_pixels(window.rem_size())));
        [(Role::List, "list"), (Role::Grid, "grid")].map(|(role, name)| {
            let (_, node) = tree.nodes.iter().find(|(_, node)| node.role() == role && node.label() == Some(name)).unwrap();
            let bounds = node.bounds().unwrap();
            (bounds.y1 - bounds.y0) / scale
        })
    })
}

fn expect_height(cx: &mut VisualTestContext, expected: f64) {
    let actual = heights(cx);
    assert!(actual.iter().all(|height| (height - expected).abs() <= 1.0), "{actual:?} vs {expected}");
}

#[gpui::test]
fn the_same_list_and_grid_grow_and_shrink_without_losing_the_draft(cx: &mut TestAppContext) {
    let (page, cx) = show(cx, |_| {});
    cx.update(|window, cx| page.update(cx, |page, cx| page.set(tree(40, true), window, cx)));
    expect_height(cx, 100.0);
    let (input, list, grid) = cx.update(|window, cx| {
        let input = page.read(cx).input("draft").unwrap();
        let list = page.read(cx).list("list").unwrap();
        let grid = page.read(cx).grid("grid").unwrap();
        input.update(cx, |input, cx| input.focus(window, cx));
        list.update(cx, |list, cx| list.show(25, cx));
        (input, list, grid)
    });
    cx.run_until_parked();
    cx.simulate_input("draft");
    for height in [400.0, 100.0] {
        cx.update(|window, cx| page.update(cx, |page, cx| {
            page.set_list_height(height);
            page.set(tree(40, true), window, cx);
        }));
        expect_height(cx, f64::from(height));
        cx.update(|window, cx| {
            let page = page.read(cx);
            assert_eq!(page.list("list").unwrap().entity_id(), list.entity_id());
            assert_eq!(page.grid("grid").unwrap().entity_id(), grid.entity_id());
            assert_eq!(page.input("draft").unwrap().entity_id(), input.entity_id());
            assert!(list.read(cx).top() > 0);
            assert!(input.read(cx).is_focused(window, cx));
            assert_eq!(input.read(cx).text(cx), "draft");
        });
    }
    cx.update(|window, cx| page.update(cx, |page, cx| {
        page.set_list_height(400.0);
        page.set(tree(1, true), window, cx);
    }));
    assert!(heights(cx).iter().all(|&height| height > 0.0 && height < 100.0));
}

#[gpui::test]
fn paged_rows_keep_the_current_limit_even_after_invalidation(cx: &mut TestAppContext) {
    let requests = Rc::new(RefCell::new(Vec::new()));
    let sent = requests.clone();
    let (page, cx) = show(cx, move |event| {
        if let Event::Rows { list, from, to } = event {
            sent.borrow_mut().push((list, from, to));
        }
    });
    for height in [100.0, 400.0, 100.0] {
        cx.update(|window, cx| page.update(cx, |page, cx| {
            page.set_list_height(height);
            page.set(tree(40, false), window, cx);
        }));
        for invalidate in [false, true] {
            if invalidate {
                cx.update(|_, cx| page.update(cx, |page, cx| {
                    assert!(page.rows_changed("list", cx));
                    assert!(page.rows_changed("grid", cx));
                }));
            }
            expect_height(cx, f64::from(height));
            let mut asked = requests.take();
            asked.sort();
            assert_eq!(asked, [("grid".to_owned(), 0, 40), ("list".to_owned(), 0, 40)]);
            cx.update(|window, cx| page.update(cx, |page, cx| {
                for (id, from, to) in asked {
                    assert!(page.put_rows(&id, from, rows(to - from), window, cx));
                }
            }));
            expect_height(cx, f64::from(height));
            assert!(requests.borrow().is_empty());
        }
    }
}
