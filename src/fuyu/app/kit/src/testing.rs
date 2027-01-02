use std::{cell::RefCell, collections::HashMap, rc::{Rc, Weak}};

use gpui::{AnyElement, App, Context, Entity, Global, Hsla, IntoElement, KeyUpEvent, Keystroke, Modifiers, Pixels, Point, Render, Role, TestAppContext, VisualTestContext, Window, accesskit, point, px, size};

use crate::{Press, Spec, Theme, install, stage};

type Draw = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

type Read = dyn Fn(&mut Window, &mut App);

#[derive(Default)]
pub struct Readers(HashMap<(i32, i32), Weak<Read>>);

impl Global for Readers {}

impl Readers {
    fn key(at: Point<Pixels>) -> (i32, i32) {
        (f32::from(at.x).round() as i32, f32::from(at.y).round() as i32)
    }

    pub fn note(at: Point<Pixels>, read: Press, cx: &mut App) {
        cx.default_global::<Self>().0.insert(Self::key(at), Rc::downgrade(&read));
    }

    fn at(at: Point<Pixels>, cx: &App) -> Option<Press> {
        let (x, y) = Self::key(at);
        let held = cx.try_global::<Self>()?;
        (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy))).find_map(|near| held.0.get(&near).and_then(Weak::upgrade))
    }
}

pub struct Shown {
    draw: Draw,
}

impl Shown {
    pub fn of<E: IntoElement>(draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        Self { draw: Box::new(move |window, cx| draw(window, cx).into_any_element()) }
    }
}

impl Render for Shown {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let child = (self.draw)(window, cx);
        stage(Theme::of(cx), child)
    }
}

pub fn show<E: IntoElement>(cx: &mut TestAppContext, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> &mut VisualTestContext {
    show_as(cx, &Spec::default(), draw).1
}

pub fn strong() -> Spec {
    Spec { contrast: true, ..Spec::default() }
}

pub fn show_as<'a, E: IntoElement>(cx: &'a mut TestAppContext, spec: &Spec, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> (Entity<Shown>, &'a mut VisualTestContext) {
    let theme = Theme::new(spec);
    cx.update(|cx| install(theme, cx));
    let (view, cx) = cx.add_window_view(|_, _| Shown { draw: Box::new(move |window, cx| draw(window, cx).into_any_element()) });
    cx.simulate_resize(size(px(360.0), px(400.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    (view, cx)
}

pub struct Log<T>(Rc<RefCell<Vec<T>>>);

impl<T> Clone for Log<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> Default for Log<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T: 'static> Log<T> {
    pub fn add(&self, item: T) {
        self.0.borrow_mut().push(item);
    }

    pub fn take(&self) -> Vec<T> {
        std::mem::take(&mut self.0.borrow_mut())
    }
}

pub trait Seen {
    fn redraw(&mut self);
    fn drawn(&mut self) -> Vec<accesskit::Node>;
    fn nodes(&mut self) -> Vec<accesskit::Node>;
    fn node(&mut self, role: Role, label: &str) -> Option<accesskit::Node>;
    fn press(&mut self, role: Role, label: &str);
    fn reader_press(&mut self, role: Role, label: &str);
    fn wait(&mut self, millis: u64);
    fn keys(&mut self, keys: &'static str);
    fn edges(&mut self, role: Role, label: &str) -> Vec<Hsla>;

    fn need(&mut self, role: Role, label: &str) -> accesskit::Node {
        let there: Vec<_> = self.nodes().iter().map(|node| format!("{:?} {:?}", node.role(), node.label())).collect();
        self.node(role, label).unwrap_or_else(|| panic!("no {role:?} {label:?} in {there:?}"))
    }
}

impl Seen for VisualTestContext {
    fn redraw(&mut self) {
        self.update(|window, _| window.refresh());
        self.run_until_parked();
    }

    fn nodes(&mut self) -> Vec<accesskit::Node> {
        self.redraw();
        self.drawn()
    }

    fn drawn(&mut self) -> Vec<accesskit::Node> {
        self.update(|window, _| window.last_a11y_tree_update().map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect()).unwrap_or_default())
    }

    fn node(&mut self, role: Role, label: &str) -> Option<accesskit::Node> {
        self.nodes().into_iter().find(|node| node.role() == role && node.label() == Some(label))
    }

    fn press(&mut self, role: Role, label: &str) {
        let bounds = self.need(role, label).bounds().expect("a drawn node has bounds");
        let scale = self.update(|window, _| f64::from(window.scale_factor()));
        let middle = point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32));
        self.simulate_click(middle, Modifiers::default());
        self.run_until_parked();
    }

    fn reader_press(&mut self, role: Role, label: &str) {
        let bounds = self.need(role, label).bounds().expect("a drawn node has bounds");
        let scale = self.update(|window, _| f64::from(window.scale_factor()));
        let middle = point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32));
        match self.update(|_, cx| Readers::at(middle, cx)) {
            Some(read) => self.update(|window, cx| read(window, cx)),
            None => self.simulate_click(middle, Modifiers::default()),
        }
        self.run_until_parked();
    }

    fn keys(&mut self, keys: &'static str) {
        let os = self.update(|_, cx| cx.platform_info().os);
        for key in keys.split(' ') {
            self.simulate_keystrokes(key);
            let keystroke = Keystroke::parse_with_os(key, os).unwrap_or_else(|_| panic!("no key {key}"));
            self.simulate_event(KeyUpEvent { keystroke });
            self.run_until_parked();
        }
    }

    fn edges(&mut self, role: Role, label: &str) -> Vec<Hsla> {
        let there = self.need(role, label).bounds().expect("a drawn node has bounds");
        let near = |one: f32, other: f64| (f64::from(one) - other).abs() < 8.0;
        let mut found: Vec<_> = self
            .update(|window, _| window.painted_quads())
            .into_iter()
            .filter(|quad| {
                let (from, to) = (quad.bounds.origin, quad.bounds.bottom_right());
                near(from.x.0, there.x0) && near(from.y.0, there.y0) && near(to.x.0, there.x1) && near(to.y.0, there.y1)
            })
            .filter(|quad| quad.border_widths.top.0 > 0.0 && quad.border_color.a > 0.0)
            .map(|quad| quad.border_color)
            .collect();
        found.dedup();
        found
    }

    fn wait(&mut self, millis: u64) {
        self.executor().advance_clock(std::time::Duration::from_millis(millis));
        self.run_until_parked();
    }
}
