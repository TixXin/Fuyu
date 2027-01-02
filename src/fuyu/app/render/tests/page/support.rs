use std::{cell::RefCell, rc::Rc, time::Duration};

use app_kit::{Spec, Theme, image::Trouble, install, stage, textarea::Pasted};
use app_render::{DriveValue, Event, Page};
use fuyu_view::Node;
use gpui::{
    App, AppContext, Context, Entity, IntoElement, KeyUpEvent, Keystroke, Modifiers, ParentElement, Render, Role, Styled, Task, TestAppContext, VisualTestContext,
    Pixels, Point, Window, accesskit, div, point, px, size,
};
use serde_json::{Value, json};

struct Root {
    page: Entity<Page>,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toasts = self.page.read(cx).toasts();
        stage(Theme::of(cx), div().relative().size_full().child(self.page.clone()).children(toasts))
    }
}

#[derive(Clone, Default)]
pub struct Told(Rc<RefCell<Vec<Event>>>);

impl Told {
    pub fn push(&self, event: Event) {
        self.0.borrow_mut().push(event);
    }

    pub fn take(&self) -> Vec<Value> {
        self.events().into_iter().map(plain).collect()
    }

    pub fn events(&self) -> Vec<Event> {
        self.0.take()
    }
}

fn plain(event: Event) -> Value {
    match event {
        Event::Act(act) => serde_json::to_value(act).expect("an act is json"),
        Event::Press { act, seal } => json!({ "act": act, "seal": seal }),
        Event::Rows { list, from, to } => json!({ "rows": list, "from": from, "to": to }),
        Event::Drive { channel, value: DriveValue::Form(value), final_value: true } => json!({ "drive": channel, "value": value, "final": true }),
        Event::Drive { channel, value: DriveValue::Form(value), final_value: false } => json!({ "drive": channel, "value": value }),
        Event::Drive { channel, value: DriveValue::Slide(event), final_value } => json!({
            "drive": channel, "value": event.value, "final": final_value, "phase": format!("{:?}", event.phase), "origin": event.origin,
        }),
        Event::Link(url) => json!({ "link": url }),
    }
}

pub fn act(action: &str, value: impl Into<Value>) -> Value {
    json!({ "action": format!("\"{action}\""), "value": value.into() })
}

fn keep(pasted: Pasted, _: &mut App) -> Task<Result<u64, Trouble>> {
    Task::ready(match pasted {
        Pasted::Bytes { bytes, .. } => bytes.first().map(|id| u64::from(*id)).ok_or(Trouble::Broken),
        Pasted::File(_) => Err(Trouble::Missing),
    })
}

pub fn secondary_alt(cx: &mut VisualTestContext, key: &str) -> String {
    if cx.update(|_, cx| cx.platform_info().os == gpui::OperatingSystem::Mac) {
        format!("Alt+Cmd+{key}")
    } else {
        format!("Ctrl+Alt+{key}")
    }
}

pub fn show(cx: &mut TestAppContext, tree: impl Into<Node>) -> (Entity<Page>, Told, &mut VisualTestContext) {
    let told = Told::default();
    let given = told.clone();
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (root, cx) = cx.add_window_view(|_, cx| Root { page: cx.new(|_| Page::new(move |event| given.0.borrow_mut().push(event)).pictures(|path| Some(format!("plug/{path}").into())).keeps(keep)) });
    cx.simulate_resize(size(px(420.0), px(800.0)));
    cx.simulate_accessibility_activation();
    let page = cx.update(|_, cx| root.read(cx).page.clone());
    set(&page, cx, tree);
    (page, told, cx)
}

pub fn set(page: &Entity<Page>, cx: &mut VisualTestContext, tree: impl Into<Node>) {
    let tree = tree.into();
    cx.update(|window, cx| page.update(cx, |page, cx| page.set(tree, window, cx)));
    cx.run_until_parked();
    cx.redraw();
}

pub trait Seen {
    fn redraw(&mut self);
    fn nodes(&mut self) -> Vec<accesskit::Node>;
    fn node(&mut self, role: Role, label: &str) -> Option<accesskit::Node>;
    fn middle(&mut self, role: Role, label: &str) -> Point<Pixels>;
    fn press(&mut self, role: Role, label: &str);
    fn wait(&mut self, millis: u64);
    fn keys(&mut self, keys: &'static str);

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
        self.update(|window, _| window.last_a11y_tree_update().map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect()).unwrap_or_default())
    }

    fn node(&mut self, role: Role, label: &str) -> Option<accesskit::Node> {
        self.nodes().into_iter().find(|node| node.role() == role && node.label() == Some(label))
    }

    fn middle(&mut self, role: Role, label: &str) -> Point<Pixels> {
        let bounds = self.need(role, label).bounds().expect("a drawn node has bounds");
        let scale = self.update(|window, _| f64::from(window.scale_factor()));
        point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
    }

    fn press(&mut self, role: Role, label: &str) {
        let middle = self.middle(role, label);
        self.simulate_click(middle, Modifiers::default());
        self.run_until_parked();
    }

    fn wait(&mut self, millis: u64) {
        self.executor().advance_clock(Duration::from_millis(millis));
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
}
