use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use app_kernel::{Patience, Why};
use app_shell_core::{
    pages::layout::{Dock, PageLayout},
    place::Rect,
    settings::IslandSettings,
    tray::{Deed as TrayDeed, Display, TraySettings, TrayStyle},
    wing::WingSettings,
};
use app_shell_native::Pixels;
use app_shell_ui::tray::{CARD_ROOM, TrayCard, TrayHost};
use fuyu_api::{Inbound, Outbound, Point};
use fuyu_view::Node;
use gpui::{AppContext, Entity, Modifiers, TestAppContext, VisualContext, VisualTestContext, point as spot, px};
use serde_json::json;

use crate::{
    asks::{Rig, point},
    fake,
    lined::seen,
};

#[path = "tray/empty.rs"]
mod empty;
#[path = "tray/visit.rs"]
mod visit;

fn icon() -> Pixels {
    Pixels::new(1700, 1050, 24, 24)
}

fn cards() -> fake::Act {
    let pressed = Arc::new(AtomicUsize::new(0));
    Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Act { surface, .. } if surface.point == Point::Tray => {
                pressed.fetch_add(1, Ordering::SeqCst);
                out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
            }
            Inbound::Render { id, surface, frame } => {
                let label = format!("tray:{}:{}:{}:{}", surface.id, frame.width, frame.height, pressed.load(Ordering::SeqCst));
                let tree: Node = if surface.point == Point::Tray {
                    fuyu_view::button(label).on("CardPressed").into()
                } else {
                    fuyu_view::text(label).into()
                };
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

fn display() -> Display {
    Display {
        area: Rect::new(0, 0, 1920, 1080),
        work: Rect::new(0, 0, 1920, 1040),
        scale: 1.0,
    }
}

fn tray_window(rig: &Rig, cx: &TestAppContext) -> VisualTestContext {
    let island = rig.window.window_handle();
    let handle = cx.windows().into_iter().find(|window| *window != island).expect("the tray card window");
    let mut there = VisualTestContext::from_window(handle, cx);
    there.simulate_accessibility_activation();
    there
}

fn tray_frame(rig: &mut Rig, cx: &mut TestAppContext) -> String {
    rig.frame(cx);
    let mut there = tray_window(rig, cx);
    there.update(|window, _| window.refresh());
    there.run_until_parked();
    there.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default())
}

fn see_tray(rig: &mut Rig, cx: &mut TestAppContext, what: &str, ready: impl Fn(&str, &fake::World) -> bool) -> String {
    let began = Instant::now();
    loop {
        let frame = tray_frame(rig, cx);
        if ready(&frame, &rig.world) {
            return frame;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "{what} did not happen: {frame}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn press_in_tray(rig: &mut Rig, cx: &mut TestAppContext, label: &str) {
    press_occurrence(rig, cx, label, 0);
}

fn press_occurrence(rig: &mut Rig, cx: &mut TestAppContext, label: &str, index: usize) {
    for _ in 0..30 {
        tray_frame(rig, cx);
    }
    let mut there = tray_window(rig, cx);
    let (x, y) = there.update(|window, _| {
        let scale = f64::from(window.scale_factor());
        let tree = window.last_a11y_tree_update().expect("a tree of what is drawn");
        let bounds = tree.nodes.iter().filter(|(_, node)| node.label() == Some(label)).nth(index).and_then(|(_, node)| node.bounds()).expect("drawn");
        (((bounds.x0 + bounds.x1) / 2.0 / scale) as f32, ((bounds.y0 + bounds.y1) / 2.0 / scale) as f32)
    });
    there.simulate_click(spot(px(x), px(y)), Modifiers::default());
    there.run_until_parked();
}

#[gpui::test]
fn tray_cards_draw_when_open_forward_presses_hide_on_close_drop_when_stopped_and_skip_disabled_ones(cx: &mut TestAppContext) {
    let one = [point("tray.card/v2", "one", ""), point("island.page/v2", "main", "")];
    let two = [point("tray.card/v2", "two", "")];
    let off_in_tray = [point("tray.card/v2", "three", "")];
    let mut rig = Rig::with(cx, cards, &[("@a/one", &one), ("@a/two", &two), ("@a/three", &off_in_tray)], |_| {});

    let menus = Rc::new(Cell::new(0_usize));
    let deeds = Rc::new(RefCell::new(Vec::<TrayDeed>::new()));
    rig.bridge.on_tray_deed({
        let deeds = Rc::clone(&deeds);
        move |deed, _| deeds.borrow_mut().push(deed)
    });
    rig.bridge.on_tray_menu({
        let menus = Rc::clone(&menus);
        move |_| menus.set(menus.get() + 1)
    });

    let card: Entity<TrayCard> = cx.update(|cx| {
        rig.bridge.set_tray_layout(PageLayout::default(), cx);
        let host = rig.bridge.clone();
        let card = cx.new(|cx| {
            let mut card = TrayCard::headless(host, vec![display()], (1710, 1060), cx);
            card.set_settings(
                TraySettings {
                    visible: true,
                    style: TrayStyle::Entry,
                    cards: vec!["@a/two".into(), "@a/one".into()],
                },
                cx,
            );
            card
        });
        rig.bridge.set_tray(card.clone(), cx);
        card
    });
    rig.ready(cx);
    rig.frame(cx);

    assert_eq!(seen(&rig.world, "@a/one", "one", true), 0);
    assert_eq!(seen(&rig.world, "@a/two", "two", true), 0);
    assert_eq!(seen(&rig.world, "@a/three", "three", true), 0);
    assert_eq!(rig.world.heard("@a/three", r#""id":"three""#), 0);

    cx.update(|cx| {
        let host = rig.bridge.clone();
        let nowhere = cx.new(|cx| TrayCard::headless(host, Vec::new(), (1710, 1060), cx));
        nowhere.update(cx, |card, cx| card.clicked(icon(), cx));
        assert!(!nowhere.read(cx).is_open(cx));
    });
    cx.run_until_parked();
    assert_eq!(menus.get(), 1);

    cx.update(|cx| card.update(cx, |card, cx| card.clicked(icon(), cx)));
    cx.run_until_parked();
    assert!(cx.read(|cx| card.read(cx).is_open(cx)));

    let (wide, tall) = CARD_ROOM;
    let first_one = format!("tray:one:{wide}:{tall}:0");
    let first_two = format!("tray:two:{wide}:{tall}:0");
    let frame = see_tray(&mut rig, cx, "both enabled cards drawn", |frame, world| {
        frame.contains(&first_one)
            && frame.contains(&first_two)
            && seen(world, "@a/one", "one", true) == 1
            && seen(world, "@a/two", "two", true) == 1
    });
    assert!(frame.find(&first_two).unwrap() < frame.find(&first_one).unwrap());
    assert_eq!(seen(&rig.world, "@a/three", "three", true), 0);
    assert_eq!(rig.world.heard("@a/three", r#""id":"three""#), 0);

    press_in_tray(&mut rig, cx, &first_one);
    let pressed_one = format!("tray:one:{wide}:{tall}:1");
    see_tray(&mut rig, cx, "the button press reaching the plugin and redrawing", |frame, world| {
        world.heard("@a/one", "CardPressed") == 1 && frame.contains(&pressed_one)
    });
    assert_eq!(rig.world.heard("@a/two", "CardPressed"), 0);

    rig.runtime.block_on(rig.world.kernel.turn_off("@a/two", Why::User)).expect("turned off");
    see_tray(&mut rig, cx, "the stopped plugin removed from the tray card", |frame, _| {
        !frame.contains("tray:two:") && frame.contains(&pressed_one)
    });

    press_in_tray(&mut rig, cx, "打开main");
    cx.run_until_parked();
    assert!(!cx.read(|cx| card.read(cx).is_open(cx)));
    let sent = deeds.take();
    assert!(matches!(sent.as_slice(), [TrayDeed::BoundPage { key, .. }] if key == "@a/one#main"));
    assert_eq!(sent, [cx.read(|cx| card.read(cx).state().pages[0].deed())]);
    let began = Instant::now();
    while seen(&rig.world, "@a/one", "one", false) != 1 {
        rig.frame(cx);
        assert!(began.elapsed() < Duration::from_secs(10), "the plugin was not told its card closed");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(rig.world.heard("@a/three", r#""id":"three""#), 0);

    close_tray(rig, card, cx);
}

fn close_tray(rig: Rig, card: Entity<TrayCard>, cx: &mut TestAppContext) {
    let extra: Vec<_> = cx
        .windows()
        .into_iter()
        .filter(|window| *window != rig.window.window_handle())
        .collect();
    drop(card);
    for window in extra {
        drop(cx.update(|cx| cx.update_window(window, |_, window, _| window.remove_window())));
    }
    rig.close(cx);
}

const RUST: &str = "@a/rail";
const NODE: &str = "@b/bus";
const RAIL: &str = "@a/rail#stop";
const BUS: &str = "@b/bus#stop";
const STOP: &str = r#"points = [{ kind = "island.page/v2", id = "stop", title = { zh = "到站", en = "Arrival" } }]"#;

fn arrival(label: &'static str) -> fake::Act {
    Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, .. } => {
                let body: Node = fuyu_view::text(label).into();
                out.done(*id, serde_json::to_value(body).unwrap());
            }
            _ => {}
        }
        Ok(())
    })
}

fn install(rig: &Rig, plugin: &str, script: &str, node: bool) {
    install_pages(rig, plugin, script, node, STOP);
}

fn install_pages(rig: &Rig, plugin: &str, script: &str, node: bool, points: &str) {
    let runtime = if node { "node" } else { "rust" };
    let more = format!("runtime = \"{runtime}\"\n{points}");
    let folder = rig.world.package(plugin, "1.0.0", script, &more);
    if node {
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    let before = fake::lock(&rig.world.fakes.heard).len();
    rig.runtime.block_on(rig.world.kernel.install(folder, false, Patience::User)).unwrap();
    rig.runtime.block_on(rig.world.up(plugin));
    forget_first_looks(rig, before);
}

fn forget_first_looks(rig: &Rig, before: usize) {
    let mut at = 0;
    fake::lock(&rig.world.fakes.heard).retain(|(_, text)| {
        at += 1;
        at <= before || !matches!(serde_json::from_str::<Inbound>(text), Ok(Inbound::Render { .. }))
    });
}

struct Arrivals {
    rig: Rig,
    card: Entity<TrayCard>,
    queued: Rc<RefCell<Vec<TrayDeed>>>,
    shows: usize,
}

impl Arrivals {
    fn new(cx: &mut TestAppContext) -> Self {
        let mut rig = Rig::with(cx, cards, &[], |_| {});
        rig.world.fakes.node.store(true, Ordering::SeqCst);
        rig.world.fakes.script("rail", || arrival("列车正文"));
        rig.world.fakes.script("bus", || arrival("公交正文"));
        rig.world.fakes.script("new", || arrival("新包正文"));
        install(&rig, RUST, "rail", false);
        install(&rig, NODE, "bus", true);
        let queued = Rc::new(RefCell::new(Vec::new()));
        let sent = queued.clone();
        rig.bridge.on_tray_deed(move |deed, _| sent.borrow_mut().push(deed));
        let card = cx.update(|cx| {
            let layout = PageLayout { order: vec![RAIL.into(), BUS.into()], ..PageLayout::default() };
            rig.bridge.set_tray_layout(layout, cx);
            let card = cx.new(|cx| TrayCard::headless(rig.bridge.clone(), vec![display()], (1710, 1060), cx));
            rig.bridge.set_tray(card.clone(), cx);
            card
        });
        rig.ready(cx);
        rig.frame(cx);
        cx.read(|cx| {
            let pages = &card.read(cx).state().pages;
            let rows: Vec<_> = pages.iter().map(|page| (page.key.as_str(), page.name.as_str())).collect();
            assert_eq!(rows, [(RAIL, "到站"), (BUS, "到站")]);
        });
        Self { rig, card, queued, shows: 0 }
    }

    fn row(&self, key: &str, cx: &TestAppContext) -> TrayDeed {
        cx.read(|cx| self.card.read(cx).state().pages.iter().find(|page| page.key == key).unwrap().deed())
    }

    fn press(&mut self, index: usize, cx: &mut TestAppContext) -> TrayDeed {
        cx.update(|cx| self.card.update(cx, |card, cx| card.clicked(icon(), cx)));
        see_tray(&mut self.rig, cx, "two arrival buttons", |frame, _| frame.matches("打开到站").count() >= 2);
        press_occurrence(&mut self.rig, cx, "打开到站", index);
        assert!(!cx.read(|cx| self.card.read(cx).is_open(cx)));
        let mut queued = self.queued.take();
        assert_eq!(queued.len(), 1);
        let sent = queued.pop().unwrap();
        assert_eq!(sent, self.row([RAIL, BUS][index], cx));
        sent
    }

    fn layout(&self, layout: PageLayout, cx: &mut TestAppContext) {
        let settings = IslandSettings { layout: layout.clone(), ..IslandSettings::default() }.cleaned();
        self.rig.island.update(cx, |island, _, cx| {
            island.set_settings(settings, cx);
            self.rig.bridge.set_tray_layout(layout, cx);
            island.set_sides(self.rig.bridge.wing_sides(), cx);
        }).unwrap();
    }

    fn deliver(&mut self, deed: &TrayDeed, cx: &mut TestAppContext) -> Option<Dock> {
        cx.update(|cx| self.deliver_now(deed, cx))
    }

    fn deliver_now(&mut self, deed: &TrayDeed, cx: &mut gpui::App) -> Option<Dock> {
        self.rig.island.update(cx, |island, window, cx| {
            self.rig.bridge.open_tray_page(deed, true, island, window, cx, |island, window, cx| {
                self.shows += 1;
                island.show(true, window, cx);
            })
        }).unwrap()
    }

    fn active(&self, cx: &mut TestAppContext) -> Option<String> {
        self.rig.island.read_with(cx, |island, _| island.active_page().map(ToString::to_string)).unwrap()
    }

    fn reject(&mut self, deed: &TrayDeed, cx: &mut TestAppContext) {
        let before = (self.shows, self.rig.is_open(cx), self.active(cx));
        assert_eq!(self.deliver(deed, cx), None);
        assert_eq!((self.shows, self.rig.is_open(cx), self.active(cx)), before);
    }

    fn close(self, cx: &mut TestAppContext) {
        close_tray(self.rig, self.card, cx);
    }
}

#[gpui::test]
fn the_drawn_arrival_button_keeps_its_owner_through_a_title_change(cx: &mut TestAppContext) {
    for (index, key, body, owner, other) in [(0, RAIL, "列车正文", RUST, NODE), (1, BUS, "公交正文", NODE, RUST)] {
        let mut test = Arrivals::new(cx);
        let deed = test.press(index, cx);
        let mut layout = PageLayout::default();
        layout.set_name(key, Some("新标题"));
        test.layout(layout, cx);
        assert!(cx.read(|cx| test.card.read(cx).state().pages.iter().any(|page| page.key == key && page.name == "新标题")));
        assert_eq!(deed, test.row(key, cx));
        assert_eq!(test.deliver(&deed, cx), Some(Dock::Top));
        assert_eq!(test.shows, 1);
        assert_eq!(test.active(cx).as_deref(), Some(key));
        test.rig.see(cx, "the selected plugin body", |frame, _| frame.contains(body));
        assert_eq!(seen(&test.rig.world, owner, "stop", true), 1);
        assert_eq!(seen(&test.rig.world, other, "stop", true), 0);
        test.close(cx);
    }
}

#[gpui::test]
fn a_queued_page_cannot_follow_a_same_version_replacement_even_before_a_redraw(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    let rust = test.press(0, cx);
    let node = test.row(BUS, cx);
    for (plugin, key, old) in [(RUST, RAIL, rust), (NODE, BUS, node)] {
        let before = test.rig.world.kernel.plugins();
        install(&test.rig, plugin, "new", false);
        assert_eq!(test.row(key, cx), old);
        test.reject(&old, cx);
        test.rig.frame(cx);
        let fresh = test.row(key, cx);
        assert_ne!(fresh, old);
        test.reject(&old, cx);
        drop(before);
    }
    assert_eq!(test.shows, 0);
    assert_eq!(seen(&test.rig.world, RUST, "stop", true), 0);
    assert_eq!(seen(&test.rig.world, NODE, "stop", true), 0);
    let fresh = test.row(BUS, cx);
    assert_eq!(test.deliver(&fresh, cx), Some(Dock::Top));
    assert_eq!(test.shows, 1);
    test.rig.see(cx, "the replacement opened by its own button", |frame, _| frame.contains("新包正文"));
    assert_eq!(seen(&test.rig.world, NODE, "stop", true), 1);
    test.close(cx);
}

#[gpui::test]
fn withdrawn_pages_and_unbound_or_crossed_keys_cannot_reveal_the_island(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    let rail = test.press(0, cx);
    let bus = test.row(BUS, cx);
    test.rig.island.update(cx, |island, window, cx| island.show(false, window, cx)).unwrap();
    let bare = TrayDeed::Page { key: BUS.into() };
    let mut simulated = cx.read(|cx| test.card.read(cx).state().pages[1].clone());
    simulated.binding = None;
    assert_eq!(simulated.deed(), bare);
    cx.update(|cx| test.rig.bridge.deed(bare.clone(), cx));
    assert!(test.queued.take().is_empty());
    test.reject(&bare, cx);
    let TrayDeed::BoundPage { binding, .. } = rail.clone() else { panic!() };
    test.reject(&TrayDeed::BoundPage { key: BUS.into(), binding }, cx);
    let mut layout = PageLayout::default();
    layout.set_hidden(RAIL, true);
    test.layout(layout, cx);
    assert_eq!(cx.read(|cx| test.card.read(cx).state().pages.len()), 1);
    test.reject(&rail, cx);
    test.layout(PageLayout::default(), cx);
    assert_ne!(rail, test.row(RAIL, cx));
    test.reject(&rail, cx);
    let again = test.row(RAIL, cx);
    test.rig.runtime.block_on(test.rig.world.kernel.turn_off(RUST, Why::User)).unwrap();
    test.reject(&again, cx);
    test.rig.runtime.block_on(test.rig.world.kernel.uninstall(NODE, false)).unwrap();
    test.reject(&bus, cx);
    test.rig.frame(cx);
    assert!(cx.read(|cx| test.card.read(cx).state().pages.is_empty()));
    test.reject(&bus, cx);
    assert_eq!(test.shows, 0);
    assert!(test.rig.island.read_with(cx, |island, _| island.is_hidden() && !island.is_open()).unwrap());
    test.close(cx);
}

#[gpui::test]
fn only_the_applied_docks_route_a_queued_page_including_the_last_slot(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    let bus = test.press(1, cx);
    let saved = Rc::new(RefCell::new(Vec::new()));
    let changed = saved.clone();
    test.rig.bridge.keeps_wings(move |settings, _| changed.borrow_mut().push(settings), |_| {}, |_, _, _, _| {});
    let mut wings = WingSettings::default();
    wings.left.on = true;
    wings.right.on = true;
    cx.update(|cx| test.rig.bridge.set_wings(wings.clone(), cx));

    let mut layout = PageLayout::default();
    for i in 0..63 {
        layout.set_dock(&format!("@a/offline#{i}"), Dock::Left);
    }
    layout.set_dock(RAIL, Dock::Left);
    layout.set_dock(BUS, Dock::Right);
    test.layout(layout.clone(), cx);
    layout.set_dock(RAIL, Dock::Top);
    assert_eq!(test.deliver(&bus, cx), Some(Dock::Top));
    assert_eq!(test.active(cx).as_deref(), Some(BUS));
    assert_eq!(test.shows, 1);
    assert!(saved.borrow().is_empty());
    test.rig.fold(cx);

    test.layout(layout.clone(), cx);
    assert_eq!(test.row(BUS, cx), bus);
    layout.set_dock(BUS, Dock::Left);
    assert_eq!(test.deliver(&bus, cx), Some(Dock::Right));
    cx.run_until_parked();
    assert!(!test.rig.is_open(cx));
    let changes = saved.take();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].right.last_page.as_deref(), Some(BUS));
    assert!(changes[0].left.last_page.is_none());

    test.layout(layout.clone(), cx);
    assert_eq!(test.deliver(&bus, cx), Some(Dock::Left));
    cx.run_until_parked();
    assert!(!test.rig.is_open(cx));
    let changes = saved.take();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].left.last_page.as_deref(), Some(BUS));
    assert_eq!(test.shows, 1);

    layout.set_hidden(BUS, true);
    test.layout(layout.clone(), cx);
    test.reject(&bus, cx);
    assert!(saved.take().is_empty());
    layout.set_hidden(BUS, false);
    test.layout(layout, cx);
    let back = test.row(BUS, cx);
    wings.left.on = false;
    cx.update(|cx| test.rig.bridge.set_wings(wings, cx));
    test.rig.island.update(cx, |island, _, cx| island.set_sides(test.rig.bridge.wing_sides(), cx)).unwrap();
    test.reject(&bus, cx);
    assert_eq!(test.deliver(&back, cx), Some(Dock::Top));
    assert_eq!(test.active(cx).as_deref(), Some(BUS));
    assert_eq!(test.shows, 2);
    cx.update(|cx| test.rig.bridge.set_wings(WingSettings::default(), cx));
    test.close(cx);
}

#[gpui::test]
fn home_and_the_tray_visibility_policy_do_not_authorize_a_missing_page(cx: &mut TestAppContext) {
    let mut test = Arrivals::new(cx);
    test.rig.island.update(cx, |island, window, cx| {
        test.rig.bridge.begin_home(|_| {}, island, window, cx);
    }).unwrap();
    test.rig.told(cx, app_kernel::News::Plugins);
    let home = test.row("fuyu#home", cx);
    let rail = test.row(RAIL, cx);
    let card = test.card.clone();
    let set = |style, visible, cx: &mut TestAppContext| {
        cx.update(|cx| card.update(cx, |card, cx| {
            card.set_settings(TraySettings { style, visible, ..TraySettings::default() }, cx);
        }));
    };
    set(TrayStyle::Status, true, cx);
    test.reject(&rail, cx);
    set(TrayStyle::Entry, false, cx);
    test.reject(&rail, cx);
    set(TrayStyle::Entry, true, cx);
    test.rig.runtime.block_on(test.rig.world.kernel.uninstall(RUST, false)).unwrap();
    test.reject(&rail, cx);
    assert_eq!(test.shows, 0);
    assert_eq!(test.deliver(&home, cx), Some(Dock::Top));
    assert_eq!(test.active(cx).as_deref(), Some("fuyu#home"));
    test.reject(&rail, cx);
    assert_eq!(test.shows, 1);
    let mut hidden = PageLayout::default();
    hidden.set_hidden("fuyu#home", true);
    test.layout(hidden, cx);
    test.reject(&home, cx);
    test.close(cx);
}
