mod cards;
mod keys;
mod menu;
mod opening;
mod styles;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use app_kit::{Lang, Spec, Theme, install};
use app_shell_core::{
    place::Rect,
    tray::{Command, Deed, Display, TraySettings, TrayStyle},
};
use app_shell_native::Pixels;
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Entity, IntoElement, KeyUpEvent, Keystroke,
    Modifiers, MouseButton, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled,
    TestAppContext, VisualTestContext, Window, accesskit, div, point, prelude::InteractiveElement,
    px,
};

use super::{Card, Choice, Feature, Page, Sight, Switch, TrayCard, TrayHost, TrayState};
use crate::{Standing, popup::Looked};

const NOTEPAD: isize = 7;

#[derive(Default)]
struct Told {
    deeds: RefCell<Vec<Deed>>,
    seen: RefCell<Vec<Vec<SharedString>>>,
    menus: Cell<usize>,
    blind: Cell<bool>,
    tall: Cell<f32>,
}

impl TrayHost for Told {
    fn deed(&self, deed: Deed, _: &mut App) {
        self.deeds.borrow_mut().push(deed);
    }

    fn card(&self, plugin: &str, _: &mut Window, _: &mut App) -> AnyElement {
        let name = format!("{plugin} body");
        div()
            .id(SharedString::from(name.clone()))
            .role(Role::Group)
            .aria_label(name)
            .h(px(self.tall.get()))
            .child("body")
            .into_any_element()
    }

    fn cards_seen(&self, plugins: &[SharedString], _: &mut App) {
        self.seen.borrow_mut().push(plugins.to_vec());
    }

    fn menu_wanted(&self, _: &mut App) {
        self.menus.set(self.menus.get() + 1);
    }

    fn can_draw(&self) -> bool {
        !self.blind.get()
    }
}

struct Bench<'a> {
    card: Entity<TrayCard>,
    host: Rc<Told>,
    looked: Rc<Cell<Looked>>,
    sight: Rc<RefCell<Sight>>,
    cx: &'a mut TestAppContext,
}

fn screen() -> Sight {
    Sight {
        pointer: (1710, 1060),
        displays: vec![(
            Display {
                area: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1040),
                scale: 1.0,
            },
            1.0,
        )],
    }
}

fn bench(cx: &mut TestAppContext) -> Bench<'_> {
    let host = Rc::new(Told::default());
    host.tall.set(40.0);
    let looked = Rc::new(Cell::new(Looked {
        window: Some(NOTEPAD),
        ..Looked::default()
    }));
    let sight = Rc::new(RefCell::new(screen()));
    let card = cx.update(|cx| {
        let spec = Spec {
            lang: Lang::En,
            ..Spec::default()
        };
        install(Theme::new(&spec), cx);
        let (eyes, seen) = (Rc::clone(&looked), Rc::clone(&sight));
        let (host, eyes) = (Rc::clone(&host), Rc::new(move || eyes.get()));
        let sights = Rc::new(move || seen.borrow().clone());
        cx.new(|cx| TrayCard::build(host, sights, Some(eyes), cx))
    });
    let mut bench = Bench {
        card,
        host,
        looked,
        sight,
        cx,
    };
    bench.state(|state| *state = full());
    bench
}

fn feature(id: &str, name: &str, on: bool) -> Feature {
    Feature {
        plugin: "ann.tools".into(),
        id: SharedString::from(id.to_owned()),
        name: SharedString::from(name.to_owned()),
        icon: "camera".into(),
        shortcut: "Ctrl+1".into(),
        on,
        settings: "Tools".into(),
        choices: Vec::new(),
    }
}

fn plugin_card(plugin: &str) -> Card {
    Card {
        plugin: SharedString::from(plugin.to_owned()),
        from: "Ann".into(),
        title: format!("Card {plugin}").into(),
        standing: Standing::Ready,
        empty: false,
    }
}

fn command(id: &str, name: &str) -> Command {
    Command {
        plugin: "ann.tools".to_owned(),
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

fn full() -> TrayState {
    let choice = |id: &'static str, name: &'static str| Choice {
        id: id.into(),
        name: name.into(),
    };
    TrayState {
        version: "9.1.0".into(),
        features: vec![
            Feature {
                choices: vec![choice("3", "3 s"), choice("5", "5 s")],
                ..feature("shoot", "Shoot", true)
            },
            feature("look-up", "Look up", false),
            feature("past", "Past", true),
            feature("fourth", "Fourth", true),
        ],
        pages: vec![Page {
            key: "ann.tools/main".into(),
            binding: None,
            name: "Tools".into(),
            icon: "wrench".into(),
        }],
        switches: vec![Switch {
            plugin: "ann.tools".into(),
            id: "hold".into(),
            name: "Hold it".into(),
            icon: "pause".into(),
            on: false,
        }],
        quiet: Some(false),
        starts_with_system: Some(true),
        cards: vec![plugin_card("a"), plugin_card("b")],
        commands: vec![command("tidy", "Tidy up")],
        ..TrayState::default()
    }
}

impl Bench<'_> {
    fn state(&mut self, change: impl FnOnce(&mut TrayState)) {
        self.cx.update(|cx| {
            self.card.update(cx, |card, cx| {
                let mut state = card.state.clone();
                change(&mut state);
                card.set_state(state, cx);
            });
        });
        self.cx.run_until_parked();
    }

    fn settings(&mut self, style: TrayStyle, cards: &[&str]) {
        let settings = TraySettings {
            style,
            cards: cards.iter().map(|card| (*card).to_owned()).collect(),
            ..TraySettings::default()
        };
        self.cx.update(|cx| {
            self.card
                .update(cx, |card, cx| card.set_settings(settings, cx));
        });
        self.cx.run_until_parked();
    }

    fn warm(&mut self) {
        self.cx.update(|cx| self.card.update(cx, TrayCard::warm));
        self.cx.run_until_parked();
    }

    fn click(&mut self) {
        let icon = Pixels::new(1700, 1050, 24, 24);
        self.cx
            .update(|cx| self.card.update(cx, |card, cx| card.clicked(icon, cx)));
        self.cx.run_until_parked();
    }

    fn open(&mut self) -> bool {
        self.cx.read(|cx| self.card.read(cx).is_open(cx))
    }

    fn wait(&mut self, millis: u64) {
        self.cx
            .executor()
            .advance_clock(Duration::from_millis(millis));
        self.cx.run_until_parked();
    }

    fn deeds(&self) -> Vec<Deed> {
        self.host.deeds.take()
    }

    fn window(&self) -> Option<AnyWindowHandle> {
        self.cx.windows().first().copied()
    }

    fn there(&mut self) -> VisualTestContext {
        let window = self.window().expect("no window");
        let mut there = VisualTestContext::from_window(window, self.cx);
        there.simulate_accessibility_activation();
        there.update(|window, _| window.refresh());
        there.run_until_parked();
        there
    }

    fn nodes(&mut self) -> Vec<accesskit::Node> {
        self.there().update(|window, _| {
            let tree = window.last_a11y_tree_update();
            tree.map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect())
                .unwrap_or_default()
        })
    }

    fn labels(&mut self) -> Vec<String> {
        let nodes = self.nodes();
        let labels = nodes.iter().filter_map(|node| node.label());
        labels.map(str::to_owned).collect()
    }

    fn node(&mut self, label: &str) -> accesskit::Node {
        let nodes = self.nodes();
        let found = nodes.iter().find(|node| node.label() == Some(label));
        found.cloned().unwrap_or_else(|| {
            let there: Vec<_> = nodes.iter().filter_map(|node| node.label()).collect();
            panic!("no {label:?} in {there:?}")
        })
    }

    fn focused(&mut self) -> Option<String> {
        self.there().update(|window, _| {
            let tree = window.last_a11y_tree_update()?;
            let mut nodes = tree.nodes.iter();
            let (_, node) = nodes.find(|(id, _)| *id == tree.focus)?;
            node.label().map(str::to_owned)
        })
    }

    fn press_with(&mut self, label: &str, button: MouseButton) {
        let bounds = self.node(label).bounds().expect("it is drawn");
        let mut there = self.there();
        let scale = there.update(|window, _| f64::from(window.scale_factor()));
        let middle = |from: f64, to: f64| px(((from + to) / 2.0 / scale) as f32);
        let at = point(middle(bounds.x0, bounds.x1), middle(bounds.y0, bounds.y1));
        there.simulate_mouse_down(at, button, Modifiers::default());
        there.simulate_mouse_up(at, button, Modifiers::default());
        there.run_until_parked();
    }

    fn press(&mut self, label: &str) {
        self.press_with(label, MouseButton::Left);
    }

    fn keys(&mut self, keys: &'static str) {
        for key in keys.split(' ') {
            let mut there = self.there();
            there.simulate_keystrokes(key);
            let keystroke = Keystroke::parse(key).expect("a key");
            there.simulate_event(KeyUpEvent { keystroke });
            self.cx.run_until_parked();
        }
    }
}
