use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering};

use app_kernel::{Patience, Why};
use app_kit::{Spec, Theme, icon::IconSource};
use app_shell_core::desktop::{cards::Cards, frame::Frame, settings::Saved};
use app_shell_native::{Desk, Pixels, Row, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::Eyes};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};

use super::{Arc, Bridge};
use crate::offer::fake;

const CLOCK: &str = "@a/time";
const SECOND: &str = "@a/zones";
const POINTS: &str = r#"points = [{ kind = "widget/v2", id = "clock", title = { zh = "钟", en = "Clock" }, settings = true }]"#;

async fn install(world: &fake::World, plugin: &str, script: &str, node: bool) {
    world.fakes.script(script, fake::quiet);
    if node {
        world.fakes.node.store(true, Ordering::SeqCst);
        let folder = world.package(plugin, "1.0.0", script, &format!("runtime = \"node\"\n{POINTS}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
    } else {
        world.install(plugin, script, POINTS).await;
    }
    world.up(plugin).await;
}

fn kind(plugin: &'static str) -> WidgetKind {
    WidgetKind {
        plugin: plugin.into(),
        widget: "clock".into(),
        title: plugin.into(),
        maker: Default::default(),
        icon: IconSource::Name("clock".into()),
        sizes: Vec::new(),
        standing: Standing::Starting,
        settings: true,
    }
}

fn command(rows: &[Row], name: &str) -> Option<String> {
    rows.iter().find_map(|row| match row {
        Row::Command { id, label, enabled: true, .. } if label.starts_with(name) => Some(id.clone()),
        Row::More { rows, .. } => command(rows, name),
        _ => None,
    })
}

struct DesktopMenu {
    bridge: Rc<Bridge>,
    rows: Rc<RefCell<Vec<Row>>>,
}

impl DesktopMenu {
    fn new(world: &fake::World, cx: &mut TestAppContext) -> Self {
        let (bridge, _) = Bridge::new(false);
        *bridge.kernel.borrow_mut() = Some(world.kernel.clone());
        let rows = Rc::default();
        let this = Self { bridge, rows };
        cx.update(|cx| {
            app_kit::install(Theme::new(&Spec::default()), cx);
            cx.set_quit_mode(gpui::QuitMode::Explicit);
        });
        this.attach(cx);
        this
    }

    fn attach(&self, cx: &mut TestAppContext) {
        let area = Pixels::new(0, 0, 1920, 1080);
        let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
        let rows = self.rows.clone();
        let eyes = Eyes {
            desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
            menu: Rc::new(move |items, _, _| *rows.borrow_mut() = items),
            cursor: Rc::new(|| None),
            points: false,
        };
        let mut saved = Saved::default();
        saved.settings.on = true;
        for top in [16.0, 400.0] {
            let frame = Frame::new(16.0, top, 320.0, 176.0);
            saved.cards.add(CLOCK, "clock", Default::default(), frame).unwrap();
        }
        saved.cards.items[0].click_through = true;
        cx.update(|cx| {
            self.bridge.keeps_desktop(eyes, |_| {}, cx);
            self.bridge.set_desktop(saved, cx);
        });
        self.offer(&[CLOCK, SECOND], cx);
    }

    fn offer(&self, plugins: &[&'static str], cx: &mut TestAppContext) {
        let kinds: Vec<_> = plugins.iter().copied().map(kind).collect();
        cx.update(|cx| self.bridge.furnish_desktop(&kinds, cx));
        cx.run_until_parked();
    }

    fn open(&self, id: &str, name: &str, cx: &mut TestAppContext) -> String {
        let window = cx.read(|cx| self.bridge.desktop_window(id, cx)).unwrap();
        let mut pane = VisualTestContext::from_window(window, cx);
        pane.run_until_parked();
        pane.simulate_mouse_down(point(px(80.0), px(80.0)), MouseButton::Right, Modifiers::default());
        command(&self.rows.take(), name).expect("menu command")
    }

    fn pick(&self, row: &str, cx: &mut TestAppContext) {
        assert!(cx.update(|cx| self.bridge.desktop_picked(row, cx)));
        cx.run_until_parked();
    }

    fn cards(&self, cx: &mut TestAppContext) -> Cards {
        cx.read(|cx| self.bridge.desktop().unwrap().read(cx).cards().clone())
    }
}

#[gpui::test]
fn replacement_of_either_package_invalidates_the_original_choice(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        install(&world, CLOCK, "one", false).await;
        install(&world, SECOND, "two", true).await;
        world
    });
    let menu = DesktopMenu::new(&world, cx);
    let cards = menu.cards(cx);
    let settings = Rc::new(RefCell::new(Vec::new()));
    let heard = settings.clone();
    menu.bridge.on_widget_settings(move |selection| heard.borrow_mut().push(selection));
    for (choice, plugin, script, node) in [
        ("移除", CLOCK, "same-version", false),
        ("点穿", CLOCK, "same-name", false),
        ("组件设置", CLOCK, "new-clock", false),
        (SECOND, SECOND, "new-zones", true),
        (SECOND, CLOCK, "new-source", false),
    ] {
        let row = menu.open("1", choice, cx);
        runtime.block_on(install(&world, plugin, script, node));
        menu.pick(&row, cx);
        assert_eq!(menu.cards(cx), cards);
        assert!(settings.borrow().is_empty());
    }
    let old = menu.open("1", "移除", cx);
    runtime.block_on(async {
        world.kernel.uninstall(CLOCK, false).await.unwrap();
        install(&world, CLOCK, "changed-runtime", true).await;
    });
    menu.pick(&old, cx);
    assert_eq!(menu.cards(cx), cards);
    let withdrawn = menu.open("2", SECOND, cx);
    menu.offer(&[CLOCK], cx);
    menu.pick(&withdrawn, cx);
    assert_eq!(menu.cards(cx), cards);
    let settings_row = menu.open("2", "组件设置", cx);
    runtime.block_on(install(&world, SECOND, "unrelated", true));
    menu.pick(&settings_row, cx);
    menu.pick(&settings_row, cx);
    let selections = settings.take();
    assert_eq!(selections.len(), 1);
    assert_eq!(selections[0].as_ref().unwrap().identity.sdk_instance, "desktop/2");
    menu.offer(&[CLOCK, SECOND], cx);
    let add = menu.open("2", SECOND, cx);
    menu.offer(&[SECOND, CLOCK], cx);
    menu.pick(&add, cx);
    menu.pick(&add, cx);
    let after = menu.cards(cx);
    assert_eq!(after.items.len(), 3);
    assert_eq!(after.items[2].plugin, SECOND);
    let off = menu.open("1", "点穿", cx);
    runtime.block_on(world.kernel.turn_off(CLOCK, Why::User)).unwrap();
    menu.offer(&[SECOND], cx);
    menu.pick(&off, cx);
    let mut expected = after;
    assert!(expected.set_click_through("1", false));
    assert_eq!(menu.cards(cx), expected);
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn a_missing_package_must_stay_missing_and_a_new_desktop_owns_its_own_rows(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async { fake::World::new() });
    let menu = DesktopMenu::new(&world, cx);
    menu.offer(&[], cx);
    let cards = menu.cards(cx);
    let old = menu.open("1", "移除", cx);
    menu.attach(cx);
    menu.offer(&[], cx);
    let off = menu.open("1", "点穿", cx);
    menu.pick(&old, cx);
    assert_eq!(menu.cards(cx), cards);
    menu.pick(&off, cx);
    let mut expected = cards;
    assert!(expected.set_click_through("1", false));
    assert_eq!(menu.cards(cx), expected);
    let remove = menu.open("1", "移除", cx);
    runtime.block_on(install(&world, CLOCK, "arrived", false));
    menu.pick(&remove, cx);
    assert_eq!(menu.cards(cx), expected);
    runtime.block_on(world.kernel.uninstall(CLOCK, false)).unwrap();
    let remove = menu.open("2", "移除", cx);
    menu.pick(&remove, cx);
    expected.remove("2").unwrap();
    assert_eq!(menu.cards(cx), expected);
    runtime.block_on(world.kernel.close());
}
