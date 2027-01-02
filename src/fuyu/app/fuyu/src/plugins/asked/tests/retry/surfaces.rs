use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

use app_kernel::{
    Patience, Refusal, Status,
    SwitchAction::Disable,
    SwitchOutcome::DisabledCleanupFailed,
};
use app_kit::{Lang, Spec, Theme};
use app_shell_core::{
    board::size::WidgetSize,
    pages::layout::{Dock, PageLayout},
    wing::WingSettings,
};
use app_shell_ui::{Host, Island, PageEntry, RetryOffer, Room, Standing};
use fuyu_api::PluginRuntime::Node;
use gpui::{Entity, Role, TestAppContext, VisualTestContext, px, size};
use tokio::runtime::{Builder, Runtime};

use super::{Bridge, NODE, World, lock, mark, package, snapshot};
use crate::offer::fake::quiet;

const BOTH: &str = r#"
points = [
  { kind = "island.page/v2", id = "main", title = { zh = "钟页", en = "Clock Page" } },
  { kind = "widget/v2", id = "face", title = { zh = "钟卡", en = "Clock Card" }, sizes = ["m"] }
]
"#;

const PAGE_KEY: &str = "@south/clock#main";

fn suspend(world: &World) {
    lock(&world.fakes.refuse).push(Refusal::Suspended("host dropped".into()));
}

async fn broken(world: &World, id: &str) {
    world
        .until(|w| matches!(w.kernel.status(id), Some(Status::Broken { .. })))
        .await;
}

struct Rig {
    runtime: Runtime,
    world: World,
    bridge: std::rc::Rc<Bridge>,
    island: Entity<Island>,
    view: VisualTestContext,
    _folder: tempfile::TempDir,
}

fn setup(cx: &mut TestAppContext, chinese: bool) -> Rig {
    cx.executor().allow_parking();
    let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = World::new();
        world.fakes.node.store(true, SeqCst);
        world.fakes.script("first", quiet);
        let folder = package(&world, NODE, Node, "first", BOTH);
        let manifest = folder.join("plugin.toml");
        let named = std::fs::read_to_string(&manifest).unwrap()
            .replace("[title]\nzh = \"甲\"\nen = \"A\"", "[title]\nzh = \"南钟\"\nen = \"South Clock\"");
        std::fs::write(manifest, named).unwrap();
        suspend(&world);
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        broken(&world, NODE).await;
        world
    });
    cx.update(|cx| {
        let lang = if chinese { Lang::Zh } else { Lang::En };
        app_kit::install(Theme::new(&Spec { lang, ..Spec::default() }), cx);
    });
    let folder = tempfile::tempdir().unwrap();
    let (bridge, teller) = Bridge::new(chinese);
    bridge.keeps_board(folder.path().join("home.json"), || None);
    let host = bridge.clone();
    let handle = cx.add_window(move |_, _| {
        Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
    });
    let island = handle.update(cx, |island, window, cx| {
        bridge.begin_home(|_| {}, island, window, cx);
        cx.entity()
    }).unwrap();
    cx.update(|cx| bridge.feed(handle, cx));
    teller.ready(world.kernel.clone());
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.simulate_resize(size(px(1000.0), px(700.0)));
    view.simulate_accessibility_activation();
    view.run_until_parked();
    let board = bridge.board().unwrap();
    view.update(|window, cx| {
        island.update(cx, |island, cx| {
            let mut layout = app_shell_core::board::layout::Layout::default();
            layout.add(NODE, "face", WidgetSize::M).unwrap();
            board.update(cx, |board, cx| {
                board.set_layout(layout, cx);
                board.set_shown(true, cx);
            });
            bridge.book(island, cx);
        });
        window.refresh();
    });
    view.run_until_parked();
    Rig { runtime, world, bridge, island, view, _folder: folder }
}

impl Rig {
    fn until(&mut self, what: &str, ready: impl Fn(&mut Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !ready(self) {
            assert!(Instant::now() < end, "{what}: {}", self.a11y_text());
            self.view.executor().advance_clock(Duration::from_millis(1));
            self.view.run_until_parked();
            self.runtime.block_on(tokio::task::yield_now());
            std::thread::sleep(Duration::from_millis(2));
        }
        self.view.run_until_parked();
    }

    fn a11y_text(&mut self) -> String {
        self.view.update(|window, _| window.refresh());
        self.view.run_until_parked();
        self.view.update(|window, _| {
            window
                .last_a11y_tree_update()
                .map(|tree| format!("{:?}", tree.nodes))
                .unwrap_or_default()
        })
    }

    fn shows(&mut self, words: &str) {
        self.until(words, |rig| {
            let frame = rig.a11y_text();
            frame.contains("南钟") && frame.contains(words)
        });
    }

    fn has_retry_button(&mut self, label: &str) -> bool {
        self.view.update(|window, _| window.refresh());
        self.view.run_until_parked();
        self.view.update(|window, _| {
            window.last_a11y_tree_update().is_some_and(|tree| {
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.role() == Role::Button && node.label() == Some(label))
            })
        })
    }

    fn sync_book(&mut self) {
        self.view.update(|_, cx| {
            self.island.update(cx, |island, cx| self.bridge.book(island, cx));
        });
        self.view.run_until_parked();
    }

    fn open_page(&mut self, key: &str) {
        self.view.update(|window, cx| {
            self.island.update(cx, |island, cx| {
                island.open_at(Some(key), app_shell_core::open::session::OpenedBy::Click, window, cx);
            });
        });
        self.view.run_until_parked();
    }

    fn close(mut self) {
        self.view.update(|window, cx| {
            self.bridge.set_wings(WingSettings::default(), cx);
            window.remove_window();
        });
        self.view.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

fn page_entry() -> PageEntry {
    PageEntry {
        key: PAGE_KEY.into(),
        plugin: NODE.into(),
        title: "Clock Page".into(),
        icon: "clock".into(),
        rank: None,
        height: None,
        takes_files: false,
        standing: Standing::Stuck,
    }
}

#[gpui::test]
fn bound_retry_starts_once_and_stale_incident_from_second_site_cannot_relaunch(cx: &mut TestAppContext) {
    let mut rig = setup(cx, true);
    let entry = page_entry();
    let (panel_retry, home_retry) = rig.view.update(|_, cx| {
        let first = match rig.bridge.page_retry(&entry, cx) {
            RetryOffer::Ready(action) => action,
            _ => panic!("expected retry offer for broken plugin"),
        };
        let second = match rig.bridge.page_retry(&entry, cx) {
            RetryOffer::Ready(action) => action,
            _ => panic!("expected second retry offer for same incident"),
        };
        assert_eq!(first.id(), second.id());
        (first, second)
    });

    let before = mark(&rig.world);
    rig.view.update(|window, cx| panel_retry.run(window, cx));
    rig.until("the plugin runs again", |rig| rig.world.kernel.status(NODE) == Some(Status::Running));
    assert_eq!(rig.world.kernel.status(NODE), Some(Status::Running));
    assert_eq!(mark(&rig.world).launches, before.launches + 1);
    assert_eq!(rig.world.heard(NODE, "\"start\""), 1);

    let running = mark(&rig.world);
    rig.view.update(|window, cx| home_retry.run(window, cx));
    rig.view.run_until_parked();
    assert_eq!(mark(&rig.world).launches, running.launches);
    assert_eq!(rig.world.heard(NODE, "\"start\""), 1);

    rig.runtime.block_on(async {
        rig.world.kernel.turn_off(NODE, super::fault()).await.unwrap();
        suspend(&rig.world);
        let outcome = rig.world.kernel.apply_plugin_switch(&snapshot(&rig.world, NODE), app_kernel::SwitchAction::Retry).await;
        assert!(outcome.is_ok());
        broken(&rig.world, NODE).await;
    });
    rig.sync_book();

    let (first_site, second_site) = rig.view.update(|_, cx| {
        let one = match rig.bridge.page_retry(&entry, cx) {
            RetryOffer::Ready(action) => action,
            _ => panic!("expected retry offer for incident 1"),
        };
        let two = match rig.bridge.page_retry(&entry, cx) {
            RetryOffer::Ready(action) => action,
            _ => panic!("expected retry offer for incident 1 on second site"),
        };
        (one, two)
    });

    suspend(&rig.world);
    let before_double = mark(&rig.world);
    let first_snap = snapshot(&rig.world, NODE);
    rig.view.update(|window, cx| first_site.run(window, cx));
    rig.until("the retry fails again", |rig| {
        rig.world.fakes.launches.load(SeqCst) > before_double.launches
            && matches!(rig.world.kernel.status(NODE), Some(Status::Broken { .. }))
            && snapshot(&rig.world, NODE) != first_snap
    });
    let after_first = mark(&rig.world);
    assert_eq!(after_first.launches, before_double.launches + 1);

    rig.open_page(PAGE_KEY);
    rig.view.update(|window, cx| second_site.run(window, cx));
    rig.shows("状态已变动");
    assert_eq!(mark(&rig.world).launches, after_first.launches);

    rig.close();
}

#[gpui::test]
fn unretryable_states_hide_buttons_and_failed_retries_show_the_reason(cx: &mut TestAppContext) {
    let mut rig = setup(cx, true);
    rig.open_page(PAGE_KEY);
    rig.until("the page offers a retry", |rig| rig.has_retry_button("重试"));

    let mut page_layout = PageLayout::default();
    page_layout.set_dock(PAGE_KEY, Dock::Right);
    let mut wing_settings = WingSettings::default();
    wing_settings.right.on = true;
    wing_settings.right.pinned = true;
    rig.view.update(|_, cx| {
        rig.bridge.set_tray_layout(page_layout, cx);
        rig.bridge.set_wings(wing_settings, cx);
    });
    rig.view.run_until_parked();
    let wing = rig.bridge.wings.all().pop().expect("right wing");
    assert!(wing.read_with(&rig.view, |wing, _| wing.has(PAGE_KEY)));

    rig.runtime.block_on(rig.world.kernel.begin_hunt()).unwrap();
    rig.sync_book();
    rig.open_page(crate::plugins::home::HOME);
    assert!(!rig.has_retry_button("重试"));
    assert!(matches!(
        rig.view.update(|_, cx| rig.bridge.page_retry(&page_entry(), cx)),
        RetryOffer::Unavailable
    ));

    rig.world.fakes.node.store(false, SeqCst);
    rig.runtime.block_on(rig.world.kernel.end_hunt()).unwrap();
    rig.until("the plugin cannot start without Node", |rig| {
        matches!(rig.world.kernel.status(NODE), Some(Status::Broken { .. })) && snapshot(&rig.world, NODE).can_retry()
    });
    rig.sync_book();

    let blocked = rig.view.update(|_, cx| match rig.bridge.page_retry(&page_entry(), cx) {
        RetryOffer::Ready(action) => action,
        _ => panic!("expected retry offer when node is missing"),
    });
    rig.open_page(crate::plugins::home::HOME);
    rig.view.update(|window, cx| blocked.run(window, cx));
    rig.shows("Node");

    let held = rig.runtime.block_on(rig.world.kernel.prepare_backup()).unwrap().unwrap();
    rig.view.update(|window, cx| blocked.run(window, cx));
    rig.shows("正忙");
    drop(held);

    rig.world.fakes.node.store(true, SeqCst);
    rig.runtime.block_on(async {
        let outcome = rig.world.kernel.apply_plugin_switch(&snapshot(&rig.world, NODE), app_kernel::SwitchAction::Retry).await;
        assert!(outcome.is_ok());
        rig.world.up(NODE).await;
    });
    let fail_release = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&fail_release);
    rig.world.kernel.system_with_result("timer", move |plugin| {
        if plugin == NODE && flag.load(SeqCst) {
            return Err("release failed".into());
        }
        Ok(())
    }, |_| Ok(())).unwrap();
    let disabled = rig.runtime.block_on(rig.world.kernel.apply_plugin_switch(&snapshot(&rig.world, NODE), Disable));
    assert_eq!(disabled, Ok(DisabledCleanupFailed));
    assert!(matches!(rig.world.kernel.status(NODE), Some(Status::Broken { .. })));
    rig.sync_book();
    rig.open_page(crate::plugins::home::HOME);
    assert!(!rig.has_retry_button("重试"));
    assert!(!wing.read_with(&rig.view, |wing, _| wing.has(PAGE_KEY)));
    assert!(matches!(
        rig.view.update(|_, cx| rig.bridge.page_retry(&page_entry(), cx)),
        RetryOffer::Unavailable
    ));

    rig.close();
}

#[gpui::test]
fn closed_wing_drawer_falls_back_to_island_toast_and_tray_omits_disabled_cleanup(
    cx: &mut TestAppContext,
) {
    use std::rc::Rc;

    use app_shell_core::place::Rect;
    use app_shell_core::wing::WingEdge;
    use app_shell_ui::{
        tray::TrayCard,
        wing::{Ground, Seen, SideWing},
    };
    use gpui::AppContext;

    let mut rig = setup(cx, true);
    rig.world.fakes.node.store(false, SeqCst);
    rig.sync_book();

    let wing = rig.view.update(|_, cx| {
        let mut layout = PageLayout::default();
        layout.set_dock(PAGE_KEY, Dock::Right);
        rig.bridge.set_tray_layout(layout, cx);
        let bridge = rig.bridge.clone();
        let wing = cx.new(|cx| {
            let host = bridge.wing_host(WingEdge::Right, cx);
            let eyes = Rc::new(|| {
                let frame = Rect::new(0, 0, 1440, 900);
                Seen {
                    screens: vec![Ground {
                        frame,
                        work: frame,
                        scale: 1.0,
                    }],
                    ..Seen::default()
                }
            });
            SideWing::seeing(eyes, WingEdge::Right, host, cx)
        });
        rig.bridge
            .wings
            .sides
            .borrow_mut()
            .insert(WingEdge::Right, wing.clone());
        let mut settings = WingSettings::default();
        settings.right.on = true;
        settings.right.pinned = true;
        rig.bridge.set_wings(settings, cx);
        wing
    });
    rig.view.run_until_parked();

    let drawer_window = rig
        .view
        .cx
        .windows()
        .into_iter()
        .find(|handle| rig.view.update(|island_window, _| *handle != island_window.window_handle()))
        .expect("wing drawer window");
    assert!(wing.read_with(&rig.view, |wing, _| wing.shows_drawer_in(drawer_window)));

    let blocked = rig.view.update(|_, cx| match rig.bridge.page_retry(&page_entry(), cx) {
        RetryOffer::Ready(action) => action,
        _ => panic!("expected retry offer when node is missing"),
    });
    rig.open_page(crate::plugins::home::HOME);
    rig.view.cx.update(|cx| {
        drawer_window
            .update(cx, |_, window, cx| blocked.run(window, cx))
            .unwrap();
        wing.update(cx, |wing, cx| wing.close(cx));
    });
    assert!(rig.view.cx.windows().contains(&drawer_window));
    assert!(!wing.read_with(&rig.view, |wing, _| wing.shows_drawer_in(drawer_window)));
    rig.shows("Node");

    rig.world.fakes.node.store(true, SeqCst);
    rig.runtime.block_on(async {
        let outcome = rig
            .world
            .kernel
            .apply_plugin_switch(&snapshot(&rig.world, NODE), app_kernel::SwitchAction::Retry)
            .await;
        assert!(outcome.is_ok());
        rig.world.up(NODE).await;
    });
    let fail_release = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&fail_release);
    rig.world
        .kernel
        .system_with_result(
            "timer",
            move |plugin| {
                if plugin == NODE && flag.load(SeqCst) {
                    return Err("release failed".into());
                }
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
    let disabled = rig
        .runtime
        .block_on(rig.world.kernel.apply_plugin_switch(&snapshot(&rig.world, NODE), Disable));
    assert_eq!(disabled, Ok(DisabledCleanupFailed));
    rig.sync_book();

    rig.view.update(|window, cx| {
        rig.bridge.set_tray_layout(PageLayout::default(), cx);
        let tray = cx.new(|cx| TrayCard::headless(rig.bridge.clone(), Vec::new(), (0, 0), cx));
        rig.bridge.set_tray(tray.clone(), cx);
        assert!(
            !tray
                .read(cx)
                .state()
                .pages
                .iter()
                .any(|row| row.key == PAGE_KEY)
        );
        let home_deed = tray
            .read(cx)
            .state()
            .pages
            .iter()
            .find(|row| row.key == crate::plugins::home::HOME)
            .unwrap()
            .deed();
        rig.island.update(cx, |island, cx| {
            let opened =
                rig.bridge
                    .open_tray_page(&home_deed, true, island, window, cx, |_, _, _| {});
            assert_eq!(opened, Some(Dock::Top));
        });
        rig.bridge.tray_card.take();
    });
    rig.view.run_until_parked();
    let after_tray = rig.a11y_text();
    assert!(!after_tray.contains("钟页"), "{after_tray}");

    rig.close();
}
