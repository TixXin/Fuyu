use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering, time::Duration};

use app_kernel::{Patience, PluginRecord, Status, Which, Why};
use app_kit::{Spec, Theme, icon::IconSource};
use app_shell_core::{
    board::size::WidgetSize,
    desktop::{cards::Cards, frame::Frame, settings::Saved},
};
use app_shell_native::{Desk, Pixels, Row, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::{Eyes, MenuAction}};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use tokio::{runtime::Runtime, sync::oneshot};

use super::{Arc, Bridge};
use crate::offer::fake;

impl super::Approval {
    pub(in crate::plugins::desktop) fn simulated_enable(bridge: &Bridge, card: &app_shell_core::desktop::cards::Card) -> Self {
        let kernel = bridge.kernel().unwrap();
        let desks = bridge.desktop.borrow();
        let state = &desks.as_ref().unwrap().state;
        Self {
            candidates: Rc::new(state.candidates(&card.plugin, &card.widget)),
            action: MenuAction::Through(true),
            expected: kernel.plugin_states(),
            kernel: Arc::downgrade(&kernel),
        }
    }
}

const CLOCK: &str = "@a/time";
const SECOND: &str = "@a/zones";
const POINTS: &str = r#"points = [{ kind = "widget/v2", id = "clock", title = { zh = "钟", en = "Clock" }, settings = true }]"#;
const TIMER: &str = r#"points = [{ kind = "widget/v2", id = "timer", title = { zh = "计时器", en = "Timer" } }]"#;

fn test_runtime() -> Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

async fn install(world: &fake::World, plugin: &str, script: &str, node: bool) {
    install_points(world, plugin, script, node, POINTS).await;
}

async fn install_points(world: &fake::World, plugin: &str, script: &str, node: bool, points: &str) {
    world.fakes.script(script, fake::quiet);
    if node {
        world.fakes.node.store(true, Ordering::SeqCst);
        let folder = world.package(plugin, "1.0.0", script, &format!("runtime = \"node\"\n{points}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
    } else {
        world.install(plugin, script, points).await;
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
    saves: Rc<RefCell<Vec<Saved>>>,
}

impl DesktopMenu {
    fn new(world: &fake::World, cx: &mut TestAppContext) -> Self {
        let (bridge, _) = Bridge::new(false);
        *bridge.kernel.borrow_mut() = Some(world.kernel.clone());
        let rows = Rc::default();
        let this = Self { bridge, rows, saves: Rc::default() };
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
        let saves = self.saves.clone();
        cx.update(|cx| {
            self.bridge.keeps_desktop(eyes, move |proposal| saves.borrow_mut().push(proposal), cx);
            self.bridge.set_desktop(saved, cx);
        });
        self.offer(&[CLOCK, SECOND], cx);
    }

    fn offer(&self, plugins: &[&'static str], cx: &mut TestAppContext) {
        let kinds: Vec<_> = plugins.iter().copied().map(kind).collect();
        cx.update(|cx| self.bridge.furnish_desktop(&kinds, cx));
        cx.run_until_parked();
    }

    fn refresh(&self, cx: &mut TestAppContext) {
        let kernel = self.bridge.kernel().unwrap();
        cx.update(|cx| {
            self.bridge.furnish(&kernel, &kernel.plugins(), &mut Vec::new(), &mut Vec::new(), cx);
        });
        cx.run_until_parked();
    }

    fn ask(&self, id: &str, cx: &mut TestAppContext) -> Vec<Row> {
        let window = cx.read(|cx| self.bridge.desktop_window(id, cx)).unwrap();
        let mut pane = VisualTestContext::from_window(window, cx);
        pane.run_until_parked();
        pane.simulate_mouse_down(point(px(80.0), px(80.0)), MouseButton::Right, Modifiers::default());
        self.rows.take()
    }

    fn open(&self, id: &str, name: &str, cx: &mut TestAppContext) -> String {
        command(&self.ask(id, cx), name).expect("menu command")
    }

    fn pick(&self, row: &str, cx: &mut TestAppContext) {
        assert!(cx.update(|cx| self.bridge.desktop_picked(row, cx)));
        cx.run_until_parked();
    }

    fn cards(&self, cx: &mut TestAppContext) -> Cards {
        self.snapshot(cx).cards
    }

    fn snapshot(&self, cx: &mut TestAppContext) -> Saved {
        let desktop = self.bridge.desktop().unwrap();
        cx.read(|cx| {
            let now = desktop.read(cx);
            Saved { settings: now.settings(), cards: now.cards().clone() }
        })
    }

    fn unchanged(&self, expected: &Saved, cx: &mut TestAppContext) {
        assert_eq!(&self.snapshot(cx), expected);
        assert!(self.saves.borrow().is_empty());
    }

    fn requested_once(&self, expected: &Saved, cx: &mut TestAppContext) {
        assert_eq!(&self.snapshot(cx), expected);
        assert_eq!(self.saves.take().as_slice(), std::slice::from_ref(expected));
    }
}

#[gpui::test]
fn replacement_of_either_package_invalidates_the_original_choice(cx: &mut TestAppContext) {
    let runtime = test_runtime();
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
    let runtime = test_runtime();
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

fn recover_withdrawn_widget(node: bool, cx: &mut TestAppContext) {
    let runtime = test_runtime();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        install(&world, CLOCK, "original", node).await;
        world
    });
    let menu = DesktopMenu::new(&world, cx);
    let mut expected = menu.snapshot(cx);
    let old = menu.open("1", "点穿", cx);
    runtime.block_on(install_points(&world, CLOCK, "timer", node, TIMER));
    menu.pick(&old, cx);
    menu.unchanged(&expected, cx);
    assert!(menu.ask("2", cx).is_empty());
    menu.refresh(cx);

    let desktop = menu.bridge.desktop().unwrap().entity_id();
    let guard = super::guard(&Rc::downgrade(&menu.bridge), desktop, CLOCK, "clock", false).unwrap();
    for action in [
        MenuAction::Settings,
        MenuAction::Through(true),
        MenuAction::Lock(true),
        MenuAction::Lock(false),
        MenuAction::Size(WidgetSize::W),
        MenuAction::Add { plugin: CLOCK.into(), widget: "timer".into() },
    ] {
        assert!(!guard(&action));
    }
    for label in ["Timer", "锁定位置"] {
        let rows = menu.ask("2", cx);
        assert!(command(&rows, "移除").is_some());
        assert!(command(&rows, "组件设置").is_none());
        if let Some(row) = command(&rows, label) {
            menu.pick(&row, cx);
            menu.unchanged(&expected, cx);
        }
    }

    let stale = menu.open("2", "移除", cx);
    let off = menu.open("1", "点穿", cx);
    menu.pick(&stale, cx);
    menu.unchanged(&expected, cx);
    expected.cards.items[0].frame.left += 32.0;
    assert!(expected.cards.set_click_through("2", true));
    cx.update(|cx| menu.bridge.set_desktop(expected.clone(), cx));
    menu.pick(&off, cx);
    menu.pick(&off, cx);
    assert!(expected.cards.set_click_through("1", false));
    menu.requested_once(&expected, cx);

    let expired = menu.open("2", "移除", cx);
    cx.executor().advance_clock(Duration::from_secs(121));
    menu.pick(&expired, cx);
    menu.unchanged(&expected, cx);
    let remove = menu.open("2", "移除", cx);
    menu.pick(&remove, cx);
    menu.pick(&remove, cx);
    expected.cards.remove("2").unwrap();
    menu.requested_once(&expected, cx);
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn rust_withdrawal_allows_only_recovery_on_the_chosen_copy(cx: &mut TestAppContext) {
    recover_withdrawn_widget(false, cx);
}

#[gpui::test]
fn node_withdrawal_allows_only_recovery_on_the_chosen_copy(cx: &mut TestAppContext) {
    recover_withdrawn_widget(true, cx);
}

fn timer_desktop(node: bool, cx: &mut TestAppContext) -> (Runtime, fake::World, DesktopMenu) {
    let runtime = test_runtime();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        install_points(&world, CLOCK, "timer", node, TIMER).await;
        world
    });
    let menu = DesktopMenu::new(&world, cx);
    menu.refresh(cx);
    (runtime, world, menu)
}

#[gpui::test]
fn recovery_rows_cannot_follow_a_replacement_or_cross_a_missing_package(cx: &mut TestAppContext) {
    let (runtime, world, menu) = timer_desktop(false, cx);
    let mut expected = menu.snapshot(cx);

    let old = menu.open("1", "移除", cx);
    *menu.bridge.kernel.borrow_mut() = Some(Arc::new(world.kernel.downgrade().upgrade().unwrap()));
    menu.pick(&old, cx);
    menu.unchanged(&expected, cx);
    *menu.bridge.kernel.borrow_mut() = Some(world.kernel.clone());

    for (script, node) in [("same-version", false), ("changed-runtime", true)] {
        let old = menu.open("1", "点穿", cx);
        runtime.block_on(install_points(&world, CLOCK, script, node, TIMER));
        menu.pick(&old, cx);
        menu.unchanged(&expected, cx);
    }

    let reinstalled = menu.open("2", "移除", cx);
    runtime.block_on(async {
        world.kernel.uninstall(CLOCK, false).await.unwrap();
        install_points(&world, CLOCK, "reinstalled", true, TIMER).await;
    });
    menu.pick(&reinstalled, cx);
    menu.unchanged(&expected, cx);

    let installed = menu.open("2", "移除", cx);
    runtime.block_on(world.kernel.uninstall(CLOCK, false)).unwrap();
    menu.pick(&installed, cx);
    menu.unchanged(&expected, cx);
    let missing = menu.open("2", "移除", cx);
    runtime.block_on(install_points(&world, CLOCK, "returned", true, TIMER));
    menu.pick(&missing, cx);
    menu.unchanged(&expected, cx);

    let fresh = menu.open("2", "移除", cx);
    menu.pick(&fresh, cx);
    expected.cards.remove("2").unwrap();
    menu.requested_once(&expected, cx);
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn declaring_the_widget_again_invalidates_recovery_before_the_list_refreshes(cx: &mut TestAppContext) {
    let (runtime, world, menu) = timer_desktop(true, cx);
    let expected = menu.snapshot(cx);
    let old = menu.open("2", "移除", cx);
    runtime.block_on(install(&world, CLOCK, "restored", true));
    menu.pick(&old, cx);
    menu.unchanged(&expected, cx);

    let settings = Rc::new(RefCell::new(Vec::new()));
    let heard = settings.clone();
    menu.bridge.on_widget_settings(move |selection| heard.borrow_mut().push(selection));
    menu.offer(&[CLOCK], cx);
    let fresh = menu.open("2", "组件设置", cx);
    menu.pick(&fresh, cx);
    menu.pick(&fresh, cx);
    let selections = settings.take();
    assert_eq!(selections.len(), 1);
    assert_eq!(selections[0].as_ref().unwrap().identity.sdk_instance, "desktop/2");
    menu.unchanged(&expected, cx);
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn an_update_blocks_both_the_outstanding_choice_and_a_new_menu(cx: &mut TestAppContext) {
    let (runtime, world, menu) = timer_desktop(false, cx);
    let mut expected = menu.snapshot(cx);
    let old = menu.open("1", "点穿", cx);

    let (entered, waiting) = oneshot::channel();
    let (finish, resume) = oneshot::channel();
    *fake::lock(&world.fakes.stopping) = Some(Box::pin(async move {
        entered.send(()).unwrap();
        resume.await.unwrap();
    }));
    let next = world.package(CLOCK, "2.0.0", "timer", TIMER);
    let kernel = world.kernel.clone();
    let update = runtime.spawn(async move { kernel.install(next, false, Patience::User).await });
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), waiting).await.unwrap().unwrap();
    });
    assert!(matches!(
        world.kernel.plugin_states().get(CLOCK),
        Some(PluginRecord::Installed(owner)) if owner.status == Some(Status::Updating)
            && owner.declares_widget("clock") == Some(false)
    ));
    menu.pick(&old, cx);
    menu.unchanged(&expected, cx);
    assert!(menu.ask("1", cx).is_empty());

    finish.send(()).unwrap();
    runtime.block_on(update).unwrap().unwrap();
    menu.pick(&old, cx);
    menu.unchanged(&expected, cx);
    let fresh = menu.open("1", "点穿", cx);
    menu.pick(&fresh, cx);
    assert!(expected.cards.set_click_through("1", false));
    menu.requested_once(&expected, cx);
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn a_manifest_that_no_longer_matches_the_installation_cannot_authorize_recovery(cx: &mut TestAppContext) {
    let runtime = test_runtime();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        let folder = world.package(CLOCK, "1.0.0", "timer", TIMER);
        world.kernel.install_off(folder, false, Patience::User).await.unwrap();
        world
    });
    let menu = DesktopMenu::new(&world, cx);
    menu.refresh(cx);
    let expected = menu.snapshot(cx);
    let old = menu.open("2", "移除", cx);
    let other = world.package(CLOCK, "2.0.0", "timer", TIMER);
    let folder = world.kernel.plugins().remove(0).folder;
    std::fs::copy(other.join("plugin.toml"), folder.join("plugin.toml")).unwrap();
    runtime.block_on(world.kernel.start(Which::All));
    assert!(matches!(
        world.kernel.plugin_states().get(CLOCK),
        Some(PluginRecord::Installed(owner)) if owner.declares_widget("clock").is_none()
    ));
    menu.pick(&old, cx);
    menu.unchanged(&expected, cx);
    assert!(menu.ask("2", cx).is_empty());
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn an_unreadable_roster_entry_is_not_a_missing_package(cx: &mut TestAppContext) {
    let runtime = test_runtime();
    let world = runtime.block_on(async {
        let home = Arc::new(tempfile::tempdir().unwrap());
        let plugins = home.path().join("plugins");
        std::fs::create_dir(&plugins).unwrap();
        let roster = r#"{"plugins":{"@a/time":{"runtime":"unknown","version":"1.0.0","folder":"time"}}}"#;
        std::fs::write(plugins.join("roster.json"), roster).unwrap();
        fake::World::at(home, Arc::default(), fake::quick())
    });
    assert!(matches!(world.kernel.plugin_states().get(CLOCK), Some(PluginRecord::Unknown)));
    let menu = DesktopMenu::new(&world, cx);
    menu.refresh(cx);
    assert!(menu.ask("1", cx).is_empty());
    assert!(menu.saves.borrow().is_empty());
    runtime.block_on(world.kernel.close());
}
