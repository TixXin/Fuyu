mod edit;
mod fixes;
mod hand;
mod menu_undo;
mod picture;
mod shown;
mod welcome;

use std::{cell::RefCell, rc::Rc, time::Duration};

use app_kit::{Lang, Spec, Theme, icon::IconSource, install};
use app_shell_core::board::{layout::Layout, size::WidgetSize};
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, Modifiers, MouseButton,
    ParentElement, Pixels, Point, Role, ScrollDelta, ScrollEvent, StatefulInteractiveElement,
    Styled, TestAppContext, VisualTestContext, Window, accesskit::Node, div, point, px, size,
};

use super::{Board, BoardDeed, BoardHost, Piece, WidgetKind};
use crate::host::Standing;

pub const STEP: f32 = 128.0;

#[derive(Default)]
pub struct Told {
    deeds: RefCell<Vec<BoardDeed>>,
    presses: Rc<RefCell<Vec<String>>>,
}

impl BoardHost for Told {
    fn widget(&self, piece: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        let presses = Rc::clone(&self.presses);
        let id = piece.id.to_string();
        div()
            .id("inside")
            .role(Role::Button)
            .aria_label(format!("inside {}", piece.id))
            .size_full()
            .on_click(move |_, _, _| presses.borrow_mut().push(id.clone()))
            .child("words")
            .into_any_element()
    }

    fn told(&self, deed: BoardDeed, _: &mut App) {
        self.deeds.borrow_mut().push(deed);
    }
}

pub fn kind(widget: &str, sizes: &[&str]) -> WidgetKind {
    WidgetKind {
        plugin: "maker".into(),
        widget: widget.to_owned().into(),
        title: format!("The {widget}").into(),
        maker: "Maker".into(),
        icon: IconSource::Name("timer".into()),
        sizes: sizes
            .iter()
            .filter_map(|name| WidgetSize::named(name))
            .collect(),
        standing: Standing::Ready,
        settings: false,
    }
}

pub fn layout(items: &[(&str, &str)]) -> Layout {
    let mut made = Layout::default();
    for (widget, size) in items {
        made.add("maker", widget, WidgetSize::named(size).unwrap())
            .unwrap();
    }
    made
}

pub struct Bench<'a> {
    pub board: Entity<Board>,
    pub host: Rc<Told>,
    pub cx: &'a mut VisualTestContext,
}

pub fn bench<'a>(cx: &'a mut TestAppContext, items: &[(&str, &str)]) -> Bench<'a> {
    cx.update(|cx| {
        let spec = Spec {
            lang: Lang::En,
            ..Spec::default()
        };
        install(Theme::new(&spec), cx);
    });
    let host = Rc::new(Told::default());
    let given = Rc::clone(&host);
    let layout = layout(items);
    let (board, cx) = cx.add_window_view(move |window, cx| {
        let mut board = Board::new(given, layout, window, cx);
        board.set_room(size(760.0, 250.0), cx);
        let every = ["s", "m", "l", "w"];
        board.set_kinds(
            ["a", "b", "c", "d", "e"]
                .map(|name| kind(name, &every))
                .into(),
            cx,
        );
        board
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    cx.simulate_accessibility_activation();
    let mut bench = Bench { board, host, cx };
    bench.wait(1000);
    bench
}

impl Bench<'_> {
    pub fn ask<R>(&mut self, work: impl FnOnce(&mut Board, &mut Context<Board>) -> R) -> R {
        let board = self.board.clone();
        let made = self.cx.update(|_, cx| board.update(cx, work));
        self.redraw();
        made
    }

    pub fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    pub fn wait(&mut self, millis: u64) {
        self.cx
            .executor()
            .advance_clock(Duration::from_millis(millis));
        self.cx.run_until_parked();
        self.redraw();
    }

    pub fn edit(&mut self) {
        self.ask(|board, cx| board.edit(true, cx));
        self.focus();
    }

    pub fn focus(&mut self) {
        let focus = self
            .board
            .read_with(self.cx, |board, _| board.focus.clone());
        self.cx.update(|window, cx| window.focus(&focus, cx));
        self.redraw();
    }

    pub fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.redraw();
    }

    pub fn nodes(&mut self) -> Vec<Node> {
        self.redraw();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update();
            tree.map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect())
                .unwrap_or_default()
        })
    }

    pub fn labels(&mut self) -> Vec<String> {
        let nodes = self.nodes();
        let labels = nodes.iter().filter_map(|node| node.label());
        labels.map(str::to_owned).collect()
    }

    pub fn shows(&mut self, label: &str) -> bool {
        self.labels().iter().any(|found| found == label)
    }

    pub fn middle(&mut self, label: &str) -> Point<Pixels> {
        self.middle_for(label, None)
    }

    fn middle_for(&mut self, label: &str, role: Option<Role>) -> Point<Pixels> {
        let nodes = self.nodes();
        let Some(node) = nodes.iter().find(|node| {
            node.label() == Some(label) && role.is_none_or(|role| node.role() == role)
        }) else {
            panic!("no {label:?} in {:?}", self.labels());
        };
        let bounds = node.bounds().expect("a drawn node has bounds");
        let scale = self.cx.update(|window, _| f64::from(window.scale_factor()));
        let middle = |from: f64, to: f64| px(((from + to) / 2.0 / scale) as f32);
        point(middle(bounds.x0, bounds.x1), middle(bounds.y0, bounds.y1))
    }

    pub fn press(&mut self, label: &str) {
        let at = self.middle(label);
        self.cx.simulate_click(at, Modifiers::default());
        self.wait(500);
    }

    pub fn down(&mut self, at: Point<Pixels>) {
        self.cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        self.redraw();
    }

    pub fn drag_to(&mut self, at: Point<Pixels>) {
        self.cx
            .simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        self.redraw();
    }

    pub fn up(&mut self, at: Point<Pixels>) {
        self.cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        self.wait(1000);
    }

    pub fn wheel(&mut self, down: f32) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(300.0), px(100.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-down))),
            ..ScrollEvent::default()
        });
        self.wait(1000);
    }

    pub fn order(&mut self) -> String {
        self.ask(|board, _| {
            let widgets = board.layout().items.iter().map(|item| item.widget.as_str());
            widgets.collect::<Vec<_>>().join("")
        })
    }

    pub fn sizes(&mut self) -> String {
        self.ask(|board, _| {
            let sizes = board.layout().items.iter().map(|item| item.size.name());
            sizes.collect::<Vec<_>>().join("")
        })
    }

    pub fn here(&mut self) -> Option<String> {
        self.ask(|board, _| {
            let item = board.layout().item(board.at.as_deref()?)?;
            Some(item.widget.clone())
        })
    }

    pub fn page(&mut self) -> usize {
        self.ask(|board, _| board.page())
    }

    pub fn deeds(&mut self) -> Vec<BoardDeed> {
        std::mem::take(&mut self.host.deeds.borrow_mut())
    }

    pub fn saved(&mut self) -> Vec<Layout> {
        let deeds = self.deeds().into_iter();
        let saved = deeds.filter_map(|deed| match deed {
            BoardDeed::Changed(layout) => Some(layout),
            _ => None,
        });
        saved.collect()
    }

    pub fn showing(&mut self) -> Option<Vec<Piece>> {
        let deeds = self.deeds().into_iter().rev();
        let mut showing = deeds.filter_map(|deed| match deed {
            BoardDeed::Showing(pieces) => Some(pieces),
            _ => None,
        });
        showing.next()
    }

    pub fn presses(&self) -> Vec<String> {
        std::mem::take(&mut self.host.presses.borrow_mut())
    }
}
