use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use app_kernel::{News, Status, Why};
use app_kit::{Spec, Theme, install};
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use app_shell_ui::{Deed, Host, Island, Room};
use fuyu_api::{Inbound, Point};
use gpui::{TestAppContext, VisualTestContext, WindowHandle, px, size};
use serde_json::json;

use crate::{fake, plugins};

#[path = "asks/inspect.rs"]
mod inspect;
#[path = "asks/scoped.rs"] mod scoped;
#[path = "asks/live_run.rs"] mod live_run;

pub struct Rig {
    pub runtime: tokio::runtime::Runtime,
    pub world: fake::World,
    pub bridge: Rc<plugins::Bridge>,
    teller: plugins::Teller,
    pub island: WindowHandle<Island>,
    pub window: VisualTestContext,
}

fn drawing() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, frame } => {
                let said = format!("drawn:{}:{}", surface.id, frame.height);
                let tree: fuyu_view::Node = if surface.point == Point::Header { fuyu_view::button(said).on("Pressed").into() } else { fuyu_view::text(said).into() };
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

pub fn point(kind: &str, id: &str, more: &str) -> String {
    format!(r#"{{ kind = "{kind}", id = "{id}", title = {{ zh = "{id}", en = "{id}" }}{more} }}"#)
}

impl Rig {
    fn new(cx: &mut TestAppContext, plugins_of: &[(&str, &[String])]) -> Self {
        Self::with(cx, drawing, plugins_of, |_| {})
    }

    pub fn with(cx: &mut TestAppContext, script: fn() -> fake::Act, plugins_of: &[(&str, &[String])], before: impl FnOnce(&Rc<plugins::Bridge>)) -> Self {
        let said: Vec<_> = plugins_of.iter().map(|(id, points)| (*id, format!("points = [{}]", points.join(", ")))).collect();
        Self::said(cx, script, &said, before)
    }

    pub fn said(cx: &mut TestAppContext, script: fn() -> fake::Act, plugins_of: &[(&str, String)], before: impl FnOnce(&Rc<plugins::Bridge>)) -> Self {
        cx.executor().allow_parking();
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime");
        let world = {
            let _inside = runtime.enter();
            fake::World::new()
        };
        world.fakes.script("drawing", script);
        for (id, more) in plugins_of {
            runtime.block_on(world.install(id, "drawing", more));
        }
        runtime.block_on(world.until(|world| world.kernel.plugins().iter().all(|plugin| !matches!(plugin.status, Status::Off { .. }))));
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let (bridge, teller): (_, plugins::Teller) = plugins::Bridge::new(true);
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
        before(&bridge);
        cx.update(|cx| bridge.feed(island, cx));
        let mut window = VisualTestContext::from_window(island.into(), cx);
        window.simulate_resize(size(px(1000.0), px(700.0)));
        window.simulate_accessibility_activation();
        Self { runtime, world, bridge, teller, island, window }
    }

    pub fn ready(&self, cx: &mut TestAppContext) {
        self.teller.ready(self.world.kernel.clone());
        cx.run_until_parked();
    }

    pub fn frame(&mut self, cx: &mut TestAppContext) -> String {
        for news in fake::lock(&self.world.news).drain(..) {
            self.teller.news(news);
        }
        cx.run_until_parked();
        self.window.executor().advance_clock(Duration::from_millis(16));
        self.window.update(|window, _| window.refresh());
        self.window.run_until_parked();
        self.window.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default())
    }

    pub fn see(&mut self, cx: &mut TestAppContext, what: &str, ready: impl Fn(&str, &fake::World) -> bool) -> String {
        self.see_in(cx, what, |frame, rig| ready(frame, &rig.world))
    }

    pub fn see_in(&mut self, cx: &mut TestAppContext, what: &str, ready: impl Fn(&str, &mut Self) -> bool) -> String {
        let began = Instant::now();
        loop {
            let frame = self.frame(cx);
            if ready(&frame, self) {
                return frame;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "{what} did not happen: {frame}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn open(&self, cx: &mut TestAppContext, page: &str) {
        self.island.update(cx, |island, window, cx| island.open_at(Some(page), OpenedBy::Click, window, cx)).expect("the island window is there");
    }

    pub fn fold(&self, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| island.fold(window, cx)).expect("the island window is there");
    }

    pub fn press_outside(&self, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| island.pressed_outside(window, cx)).expect("the island window is there");
    }

    pub fn is_open(&self, cx: &mut TestAppContext) -> bool {
        self.island.update(cx, |island, _, _| island.is_open()).expect("the island window is there")
    }

    pub fn told(&self, cx: &mut TestAppContext, news: News) {
        self.teller.news(news);
        cx.run_until_parked();
    }

    pub fn middle_of(&mut self, label: &str) -> gpui::Point<gpui::Pixels> {
        let (x, y) = self.window.update(|window, _| {
            let scale = f64::from(window.scale_factor());
            let tree = window.last_a11y_tree_update().expect("a tree of what is drawn");
            let bounds = tree.nodes.iter().find(|(_, node)| node.label() == Some(label)).and_then(|(_, node)| node.bounds()).expect("drawn");
            (((bounds.x0 + bounds.x1) / 2.0 / scale) as f32, ((bounds.y0 + bounds.y1) / 2.0 / scale) as f32)
        });
        gpui::point(px(x), px(y))
    }

    pub fn press(&mut self, cx: &mut TestAppContext, label: &str) {
        for _ in 0..60 {
            self.frame(cx);
        }
        let middle = self.middle_of(label);
        self.window.simulate_click(middle, gpui::Modifiers::default());
        self.window.run_until_parked();
    }

    pub fn close(mut self, cx: &mut TestAppContext) {
        self.window.update(|window, _| window.remove_window());
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn a_header_of_a_plugin_shows_on_the_pages_it_names_and_goes_with_the_plugin(cx: &mut TestAppContext) {
    let agents = [point("island.page/v2", "main", "")];
    let awake = [point("island.header/v2", "button", r#", pages = ["agents"]"#), point("island.page/v2", "own", "")];
    let always = [point("island.header/v2", "always", "")];
    let lost = [point("island.header/v2", "lost", r#", pages = ["nobody"]"#)];
    let mut rig = Rig::new(cx, &[("@a/agents", &agents), ("@a/awake", &awake), ("@a/always", &always), ("@a/lost", &lost)]);
    rig.ready(cx);
    let told = |world: &fake::World, plugin: &str, id: &str, visible: bool| world.heard(plugin, &format!(r#""id":"{id}"}},"visible":{visible}"#));
    let button = |world: &fake::World, visible: bool| told(world, "@a/awake", "button", visible);
    let always = |world: &fake::World, visible: bool| told(world, "@a/always", "always", visible);

    rig.open(cx, "@a/awake#own");
    rig.see(cx, "the button for every page", |frame, _| frame.contains("drawn:always:34") && frame.contains("drawn:own"));
    assert_eq!((always(&rig.world, true), button(&rig.world, true), told(&rig.world, "@a/lost", "lost", true)), (1, 0, 0));

    rig.open(cx, "@a/agents#main");
    let frame = rig.see(cx, "the button of the named page", |frame, _| frame.contains("drawn:button:34") && frame.contains("drawn:always:34"));
    assert!(!frame.contains("drawn:lost") && !frame.contains("插件设置"));
    assert_eq!((button(&rig.world, true), button(&rig.world, false)), (1, 0));
    rig.press(cx, "drawn:button:34");
    rig.see(cx, "the press reaching the plugin", |_, world| world.heard("@a/awake", "Pressed") == 1);

    rig.open(cx, "@a/awake#own");
    rig.see(cx, "the named button leaving", |frame, world| !frame.contains("drawn:button") && button(world, false) == 1);

    rig.fold(cx);
    rig.see(cx, "nothing seen while folded", |_, world| always(world, false) == 1);

    rig.open(cx, "@a/agents#main");
    rig.see(cx, "both buttons again", |frame, _| frame.contains("drawn:button:34") && frame.contains("drawn:always:34"));
    rig.runtime.block_on(rig.world.kernel.turn_off("@a/awake", Why::User)).expect("turned off");
    rig.see(cx, "the button going with its plugin", |frame, _| !frame.contains("drawn:button") && frame.contains("drawn:always") && frame.contains("drawn:main"));
    rig.close(cx);
}

#[gpui::test]
fn a_plugin_that_opens_the_island_by_itself_is_counted_and_the_user_is_not(cx: &mut TestAppContext) {
    let page = [point("island.page/v2", "main", "")];
    let rig = Rig::new(cx, &[("@a/one", &page)]);
    rig.ready(cx);
    let asks = |by_user: bool| News::Open { plugin: "@a/one".into(), page: "main".into(), by_user };
    let opened = (0..8)
        .filter(|_| {
            rig.told(cx, asks(false));
            let open = rig.is_open(cx);
            rig.fold(cx);
            open
        })
        .count();
    assert!((1..8).contains(&opened), "it opened {opened} times of 8");
    rig.told(cx, asks(true));
    assert!(rig.is_open(cx));
    rig.close(cx);
}

#[gpui::test]
fn only_the_user_brings_an_island_that_is_off_back(cx: &mut TestAppContext) {
    let wanted = Rc::new(Cell::new(0));
    let page = [point("island.page/v2", "main", "")];
    let counted = Rc::clone(&wanted);
    let rig = Rig::with(cx, drawing, &[("@a/one", &page)], move |bridge| bridge.on_wanted(move || counted.set(counted.get() + 1)));
    rig.ready(cx);
    rig.island.update(cx, |island, window, cx| island.show(false, window, cx)).expect("the island");
    cx.run_until_parked();
    let asks = |by_user: bool| News::Open { plugin: "@a/one".into(), page: "main".into(), by_user };
    rig.told(cx, asks(false));
    assert_eq!((rig.is_open(cx), wanted.get()), (false, 0));
    rig.told(cx, asks(true));
    assert_eq!((rig.is_open(cx), wanted.get()), (true, 1));
    rig.close(cx);
}

#[gpui::test]
fn a_busy_page_stays_open_until_it_is_done_or_its_plugin_stops(cx: &mut TestAppContext) {
    let page = [point("island.page/v2", "main", "")];
    let mut rig = Rig::new(cx, &[("@a/one", &page)]);
    rig.ready(cx);
    let hold = |held: bool| News::Hold { plugin: "@a/one".into(), page: "main".into(), held };
    let done = [hold(false), News::Status { plugin: "@a/one".into(), status: Status::Idle }];
    for ending in done {
        rig.open(cx, "@a/one#main");
        rig.see(cx, "the page", |frame, world| frame.contains("drawn:main") && world.kernel.status("@a/one") == Some(Status::Running));
        rig.told(cx, hold(true));
        rig.frame(cx);
        rig.press_outside(cx);
        assert!(rig.is_open(cx));
        rig.told(cx, ending);
        rig.frame(cx);
        rig.press_outside(cx);
        assert!(!rig.is_open(cx));
    }
    rig.close(cx);
}

#[gpui::test]
fn trying_again_reads_a_plugin_that_could_not_be_read(cx: &mut TestAppContext) {
    let page = [point("island.page/v2", "main", "")];
    let mut rig = Rig::new(cx, &[("@a/one", &page)]);
    let folder = rig.world.kernel.plugins()[0].folder.clone();
    let manifest = std::fs::read(folder.join("plugin.toml")).expect("a manifest");
    std::fs::write(folder.join("plugin.toml"), "not a manifest").expect("written");
    let Rig { runtime, world, bridge, teller, island, window } = rig;
    let world = runtime.block_on(world.again());
    rig = Rig { runtime, world, bridge, teller, island, window };
    assert!(matches!(rig.world.kernel.status("@a/one"), Some(Status::Broken { .. })));
    rig.ready(cx);
    std::fs::write(folder.join("plugin.toml"), manifest).expect("written back");
    let tab = r#"label: "main""#;
    rig.open(cx, "@a/one#main");
    let frame = rig.see(cx, "the island without the page", |frame, _| frame.contains(r#"label: "设置""#));
    assert!(!frame.contains(tab));
    cx.update(|cx| rig.bridge.told(Deed::Retry { plugin: "@a/one".into() }, cx));
    rig.see(cx, "the plugin running again with its page", |frame, world| frame.contains(tab) && world.kernel.status("@a/one") == Some(Status::Running));
    rig.open(cx, "@a/one#main");
    rig.see(cx, "its page", |frame, _| frame.contains("drawn:main"));
    rig.close(cx);
}

pub fn searching() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, .. } => {
                let boxes = [fuyu_view::input("note", "备注").on("noted"), fuyu_view::input("search", "搜索").autofocus().on("typed")];
                out.done(*id, serde_json::to_value(fuyu_view::Node::from(fuyu_view::column(boxes))).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

#[gpui::test]
fn stay_keeps_the_island_from_tucking_while_a_plugin_is_busy(cx: &mut TestAppContext) {
    let page = [point("island.page/v2", "main", "")];
    let mut rig = Rig::new(cx, &[("@a/one", &page)]);
    rig.ready(cx);
    let mut settings = IslandSettings::default();
    settings.tuck.idle_seconds = 5.0;
    settings.scenes.when_idle = true;
    settings.scenes.choose(app_shell_core::open::scenes::When::Idle);
    rig.island
        .update(cx, |island, window, cx| {
            island.set_settings(settings, cx);
            island.set_quiet(true, window, cx);
        })
        .expect("the island");
    rig.window.simulate_mouse_move(gpui::point(px(20.0), px(680.0)), None, gpui::Modifiers::default());
    rig.told(cx, News::Stay { plugin: "@a/one".into(), on: true });
    rig.island
        .update(cx, |island, window, cx| island.set_quiet(false, window, cx))
        .expect("the island");
    rig.window.executor().advance_clock(Duration::from_secs(360));
    rig.frame(cx);
    assert!(!rig.island.update(cx, |island, _, _| island.is_tucked()).expect("the island"));

    rig.told(cx, News::Stay { plugin: "@a/one".into(), on: false });
    rig.window.executor().advance_clock(Duration::from_secs(3));
    rig.frame(cx);
    assert!(!rig.island.update(cx, |island, _, _| island.is_tucked()).expect("the island"));
    rig.window.executor().advance_clock(Duration::from_secs(3));
    rig.frame(cx);
    assert!(rig.island.update(cx, |island, _, _| island.is_tucked()).expect("the island"));
    rig.close(cx);
}

fn notifying() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => {
                out.done(start.id, json!({ "serves": [] }));
                let cards = [("acted", "acted card", "CardOpened"), ("toasted", "toast card", "ToastActed"), ("paged", "page card", "")];
                let some = if start.data_dir.contains("bare") { &cards[..0] } else { &cards[..] };
                for &(id, title, on) in some {
                    let banner = fuyu_view::Banner::new().with_title(title.into()).with_level(fuyu_view::Level::Urgent).with_on(fuyu_view::Action::new(on.into()));
                    let content = fuyu_api::raw(&serde_json::to_value(banner).expect("a banner")).expect("raw");
                    out.said.push(fuyu_api::Outbound::Put { surface: fuyu_api::Surface::new(Point::Banner, id), content });
                }
            }
            Inbound::Stop { id } => out.done(*id, json!(null)),
            Inbound::Render { id, surface, .. } => {
                let tree: fuyu_view::Node = fuyu_view::text(format!("drawn:{}", surface.id)).into();
                out.done(*id, serde_json::to_value(tree).expect("a tree"));
            }
            _ => {}
        }
        Ok(())
    })
}

#[gpui::test]
fn the_box_that_asked_for_it_has_the_keyboard_every_time_its_page_opens(cx: &mut TestAppContext) {
    let page = [point("island.page/v2", "main", "")];
    let mut rig = Rig::with(cx, searching, &[("@a/one", &page)], |_| {});
    rig.ready(cx);
    let held = |rig: &mut Rig| {
        rig.window.update(|window, _| {
            let tree = window.last_a11y_tree_update()?;
            let (_, node) = tree.nodes.iter().find(|(id, node)| *id == tree.focus && node.role() == gpui::Role::TextInput)?;
            node.label().map(str::to_owned)
        })
    };
    let search_focused = |_: &str, rig: &mut Rig| held(rig).as_deref() == Some("搜索");
    rig.open(cx, "@a/one#main");
    rig.see_in(cx, "the search box taking focus", search_focused);
    rig.frame(cx);
    assert_eq!(held(&mut rig).as_deref(), Some("搜索"));
    rig.press(cx, "备注");
    rig.frame(cx);
    assert_eq!(held(&mut rig).as_deref(), Some("备注"));
    rig.fold(cx);
    rig.see(cx, "the page hidden", |frame, _| frame.contains("展开浮屿") && !frame.contains("搜索") && !frame.contains("备注"));
    rig.open(cx, "@a/one#main");
    rig.see_in(cx, "the search box taking focus again", search_focused);
    rig.frame(cx);
    assert_eq!(held(&mut rig).as_deref(), Some("搜索"));
    rig.close(cx);
}

#[gpui::test]
fn the_home_page_is_named_in_the_language_just_chosen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("board.json");
    let mut rig = Rig::with(cx, drawing, &[("@a/one", &[point("island.page/v2", "main", "")])], move |bridge| bridge.keeps_board(file, || None));
    rig.ready(cx);
    rig.open(cx, "@a/one#main");
    let (zh, en) = (r#"label: "首页""#, r#"label: "Home""#);
    rig.see(cx, "the page in Chinese", |frame, _| frame.contains(zh) && !frame.contains(en));
    rig.bridge.speak(false);
    rig.see(cx, "the page in English", |frame, _| frame.contains(en) && !frame.contains(zh));
    rig.close(cx);
}

#[gpui::test]
fn pressing_a_plugin_banner_or_its_toast_acts_or_opens_its_page(cx: &mut TestAppContext) {
    let wanted = Rc::new(Cell::new(0));
    let counted = Rc::clone(&wanted);
    let paged = [point("island.page/v2", "main", ""), point("island.banner/v2", "acted", ""), point("island.banner/v2", "toasted", ""), point("island.banner/v2", "paged", "")];
    let bare = [point("island.banner/v2", "paged", "")];
    let mut rig = Rig::with(cx, notifying, &[("@a/paged", &paged), ("@a/bare", &bare)], move |bridge| bridge.on_wanted(move || counted.set(counted.get() + 1)));
    rig.ready(cx);
    rig.see(cx, "the banner on the island", |frame, _| frame.contains("acted card"));
    rig.see(cx, "one delivery per posted banner", |_, world| world.heard("@a/paged", r#""delivery""#) == 3);
    assert_eq!(rig.world.heard("@a/paged", r#""shown""#), 1);
    assert_eq!(rig.world.heard("@a/paged", r#""queued""#), 2);
    rig.press(cx, "acted card");
    rig.see(cx, "the banner press reaching the plugin", |_, world| world.heard("@a/paged", "CardOpened") == 1);

    rig.island.update(cx, |island, window, cx| island.show(false, window, cx)).expect("the island");
    rig.frame(cx);
    rig.island.update(cx, |island, window, cx| {
        island.toast_pressed("@a/paged", "toasted", None, window, cx);
        island.toast_pressed("@a/paged", "toasted", None, window, cx);
    }).expect("the island");
    rig.see(cx, "the toast press delivering the same action", |_, world| world.heard("@a/paged", "ToastActed") == 1);
    assert_eq!((rig.is_open(cx), wanted.get()), (false, 0));

    rig.island
        .update(cx, |island, window, cx| {
            island.withdraw("@a/paged", "paged", window, cx);
            assert!(island.desk().banners().banner("@a/paged", "paged").is_none());
            island.toast_pressed("@a/paged", "paged", None, window, cx);
        })
        .expect("the island");
    rig.see(cx, "the request to show the hidden island", |_, _| wanted.get() == 1);
    rig.island.update(cx, |island, window, cx| island.show(true, window, cx)).unwrap();
    rig.see(cx, "a toast whose banner left the queue opening the plugin page", |frame, _| frame.contains("drawn:main"));
    assert_eq!((rig.is_open(cx), wanted.get()), (true, 1));

    rig.island
        .update(cx, |island, window, cx| {
            island.show(true, window, cx);
            island.fold(window, cx);
            island.toast_pressed("@a/bare", "paged", None, window, cx);
        })
        .expect("the island");
    rig.frame(cx);
    assert!(!rig.is_open(cx));
    rig.close(cx);
}

fn tall_page() -> fake::Act {
    let mut usual = drawing();
    Box::new(move |message, out| {
        if let Inbound::Render { id, frame, .. } = message {
            let rows = (0..65).map(|n| fuyu_view::button(format!("row-{n}-{}", frame.width)).on(n));
            let tree: fuyu_view::Node = fuyu_view::column(rows).into();
            out.done(*id, serde_json::to_value(tree).unwrap());
            return Ok(());
        }
        usual(message, out)
    })
}

#[gpui::test]
fn page_down_scrolls_the_real_plugin_page_and_up_returns_to_its_start(cx: &mut TestAppContext) {
    let points = [point("island.page/v2", "main", "")];
    let mut rig = Rig::with(cx, tall_page, &[("@a/one", &points)], |_| {});
    rig.ready(cx);
    rig.open(cx, "@a/one#main");
    rig.see(cx, "the plugin list", |frame, _| frame.contains("row-0-780"));
    let position = |rig: &mut Rig| rig.window.update(|window, _| {
        let tree = window.last_a11y_tree_update()?;
        tree.nodes.iter().find(|(_, node)| node.label() == Some("row-0-780"))?.1.bounds().map(|bounds| bounds.y0)
    });
    let top = position(&mut rig).expect("the first row is visible");
    rig.window.simulate_keystrokes("pagedown");
    rig.frame(cx);
    assert!(position(&mut rig).is_none_or(|y| y < top));
    rig.window.simulate_keystrokes("up");
    rig.frame(cx);
    assert!(rig.is_open(cx));
    assert_eq!(position(&mut rig), Some(top));
    rig.close(cx);
}

#[gpui::test]
fn a_width_change_repaints_the_active_page_without_a_plugin_change(cx: &mut TestAppContext) {
    let points = [point("island.page/v2", "main", "")];
    let mut rig = Rig::with(cx, tall_page, &[("@a/one", &points)], |_| {});
    rig.ready(cx);
    rig.open(cx, "@a/one#main");
    rig.see(cx, "the initial content width", |frame, _| frame.contains("row-0-780"));
    rig.island.update(cx, |island, _, cx| {
        let mut settings = IslandSettings::default();
        settings.panel.width = 600.0;
        island.set_settings(settings, cx);
    }).unwrap();
    rig.see(cx, "the new content width", |frame, _| frame.contains("row-0-580"));
    rig.close(cx);
}

fn reading_price() -> fake::Act {
    let mut usual = drawing();
    Box::new(move |message, out| {
        if let Inbound::Command { id, input: Some(batch), .. } = message {
            out.said.extend(serde_json::from_value::<Vec<fuyu_api::Outbound>>(batch.clone()).unwrap());
            out.done(*id, json!(null));
            return Ok(());
        }
        if let Inbound::Render { id, .. } = message {
            let metric = fuyu_view::Metric::of(fuyu_view::Figure::Live("price".into())).caption("Price");
            out.done(*id, serde_json::to_value(fuyu_view::Node::from(metric)).unwrap());
            return Ok(());
        }
        usual(message, out)
    })
}

#[gpui::test]
fn live_values_follow_visibility_and_owner_without_asking_for_a_new_tree(cx: &mut TestAppContext) {
    let points = [point("island.page/v2", "main", "")];
    let mut rig = Rig::with(cx, reading_price, &[("@a/one", &points), ("@a/two", &points)], |_| {});
    rig.ready(cx);
    rig.open(cx, "@a/one#main");
    rig.see(cx, "the bound metric", |frame, _| frame.contains("Price"));
    let renders = rig.world.heard("@a/one", "render");
    live_run::publish(&rig, "@a/one", [(2, 34.0), (1, 21.0)]);
    live_run::publish(&rig, "@a/two", [(3, 65.0)]);
    rig.see(cx, "the current price", |frame, _| frame.contains("Price 34"));
    assert_eq!(rig.world.heard("@a/one", "render"), renders);
    rig.fold(cx);
    rig.frame(cx);
    live_run::publish(&rig, "@a/one", [(4, 55.0)]);
    rig.frame(cx);
    rig.open(cx, "@a/one#main");
    rig.see(cx, "the price that arrived while hidden", |frame, _| frame.contains("Price 55"));
    rig.close(cx);
}
