use std::rc::Rc;

use app_kit::{Size, Theme, glass::plate, scope, unit};
use fuyu_view::Node;
use gpui::{AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, RenderOnce, Styled, Window, div};

use super::Page;
use crate::{at::At, draw, leaving::inside};

const BETWEEN: f32 = 6.0;

fn gives_way(node: &Node) -> bool {
    match node {
        Node::Stack(row) => row.across && row.on.is_empty() && row.children.iter().all(gives_way),
        _ => matches!(node, Node::Text(_) | Node::TimeText(_) | Node::Icon(_) | Node::Badge(_)),
    }
}

#[derive(IntoElement)]
struct Capsule(Vec<AnyElement>);

impl RenderOnce for Capsule {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let tall = theme.control_height(Size::M);
        let words = self.0.into_iter().map(|word| div().h(tall).flex().flex_none().items_center().whitespace_nowrap().child(word));
        let line = div().h(tall).min_w_0().flex().flex_wrap().content_start().justify_center().gap_x(theme.space(Size::M)).overflow_hidden().children(words);
        plate(div().min_w_0().h(tall).px(theme.space(Size::M)).rounded_full(), &theme, cx).child(line)
    }
}

impl Page {
    pub fn lift_foot(&self, lifted: bool) {
        self.shared.is_foot_lifted.set(lifted);
    }

    pub fn foot(page: &Entity<Self>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let (shared, tree) = {
            let page = page.read(cx);
            (Rc::clone(&page.shared), page.tree.clone()?)
        };
        let Node::Stack(root) = tree.as_ref() else { return None };
        let index = draw::foot(root)?;
        let Node::Stack(row) = &root.children[index] else { return None };
        let name = draw::names("", &root.children).into_iter().nth(index)?;
        let mut at = At::top(&shared);
        at.path = at.path.map(|path| inside(&path, &name));
        let theme = Theme::of(cx);
        let (mut words, mut stays) = (Vec::new(), Vec::new());
        for (name, child) in draw::names("", &row.children).into_iter().zip(&row.children) {
            let drawn = draw::node(child, name, &at, window, cx);
            if gives_way(child) {
                words.push(drawn);
            } else {
                stays.push(div().flex_none().child(drawn));
            }
        }
        let foot = div().id((gpui::ElementId::from(("foot", page.entity_id())), name)).min_w_0().flex().items_center().gap(unit(BETWEEN));
        let foot = foot.children((!words.is_empty()).then_some(Capsule(words))).children(stays);
        let foot = scope(Rc::clone(&theme), foot).circles();
        if shared.is_plain.get() {
            return Some(scope(Rc::new(theme.plainly()), foot).into_any_element());
        }
        Some(foot.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use app_kit::{Spec, install};
    use fuyu_view::{button, column, row, text};
    use gpui::{AppContext, Context, Render, TestAppContext, px, size};

    use super::*;

    struct Panel {
        page: Entity<Page>,
        room: f32,
        lifts: bool,
    }

    impl Render for Panel {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.page.read(cx).lift_foot(self.lifts);
            let foot = if self.lifts { Page::foot(&self.page, window, cx) } else { None };
            let bar = div().id("bar").flex().max_w(px(self.room)).children(foot);
            div().size_full().flex().flex_col().justify_between().child(self.page.clone()).child(bar)
        }
    }

    fn tops(lifts: bool, room: f32, cx: &mut TestAppContext) -> Vec<(String, f64, f64)> {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let tree = column([Node::from(text("正文")), row([text("三个等你").into(), text("九个已完成").into(), Node::from(button("更多").on("more"))]).foot().into()]);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| {
                let mut page = Page::new(|_| {});
                page.set(tree.into(), window, cx);
                page
            });
            Panel { page, room, lifts }
        });
        cx.simulate_resize(size(px(600.0), px(400.0)));
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let scale = f64::from(window.scale_factor());
            let named = tree.nodes.iter().filter_map(|(_, node)| Some((node.label()?.to_owned(), node.bounds()?)));
            named.map(|(name, at)| (name, at.y0 / scale, at.x1 / scale)).collect()
        })
    }

    fn of(all: &[(String, f64, f64)], name: &str) -> (f64, f64) {
        let found: Vec<_> = all.iter().filter(|one| one.0 == name).collect();
        assert_eq!(found.len(), 1, "{name}: {all:?}");
        (found[0].1, found[0].2)
    }

    #[gpui::test]
    fn the_last_line_goes_to_the_bar_of_the_panel_or_stays_where_it_is(cx: &mut TestAppContext) {
        let stays = tops(false, 300.0, cx);
        assert!(of(&stays, "三个等你").0 < 100.0 && of(&stays, "更多").0 < 100.0);
        let lifted = tops(true, 300.0, cx);
        assert!(of(&lifted, "正文").0 < 100.0);
        assert!(of(&lifted, "三个等你").0 > 300.0 && of(&lifted, "更多").0 > 300.0);
    }

    #[gpui::test]
    fn words_give_way_and_the_button_stays_in_the_room(cx: &mut TestAppContext) {
        let all = tops(true, 130.0, cx);
        assert!(of(&all, "更多").1 <= 130.5, "{all:?}");
        let first = of(&all, "三个等你");
        let second = of(&all, "九个已完成");
        assert!(second.0 > first.0, "the second word is on a line that is cut off: {all:?}");
    }
}
