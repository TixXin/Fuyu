#[path = "../src/plugins/mod.rs"]
mod plugins;

use std::{
    collections::BTreeSet,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use app_kernel::{Kernel, Limits, Options, Package, Patience, Status, Which};
use app_kit::{Spec, Theme, icon::IconSource, install};
use app_sandbox::Sandbox;
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    settings::IslandSettings,
};
use app_shell_ui::{Deed, Host, Island, PageEntry, Room, Standing};
use app_system_base::{Result, poll::Poller, subscription::Subscription};
use app_system_machine::device::{DeviceService, Devices, Report, Sensors};
use fuyu_system_machine::device::{DeviceV1, InUse};
use gpui::{Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, WindowHandle, px, size};

#[derive(Default)]
struct Keyboard {
    caps: AtomicBool,
}

impl Sensors for Keyboard {
    fn in_use(&self) -> Result<InUse> {
        Ok(InUse::default())
    }

    fn caps_lock(&self) -> bool {
        self.caps.load(Ordering::SeqCst)
    }

    fn num_lock(&self) -> bool {
        false
    }

    fn set_caps_lock(&self, on: bool) -> Result<()> {
        self.caps.store(on, Ordering::SeqCst);
        Ok(())
    }

    fn watch_in_use(&self, _: Report) -> Result<Subscription> {
        Ok(Subscription::new(|| {}))
    }
}

fn keyboard(kernel: &Kernel, fake: Arc<Keyboard>) -> std::result::Result<(), String> {
    let devices = Arc::new(Devices::new(fake, Poller::default()));
    kernel.system(
        "device",
        |_| {},
        move |ctx| {
            let (in_use, caps, num) = (devices.clone(), devices.clone(), devices.clone());
            ctx.provide::<DeviceV1>(Arc::new(DeviceService(devices)))
                .state(DeviceV1::in_use(), move |_, (), out| in_use.watch_in_use(out))
                .state(DeviceV1::caps_lock(), move |_, (), out| caps.watch_caps_lock(out))
                .state(DeviceV1::num_lock(), move |_, (), out| num.watch_num_lock(out));
            Ok(())
        },
    )
}

fn until(cx: &mut TestAppContext, what: &str, mut ready: impl FnMut(&mut TestAppContext) -> bool) {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(20) {
        cx.run_until_parked();
        if ready(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("{what} did not happen");
}

fn shown(cx: &mut TestAppContext, island: WindowHandle<Island>) -> Option<(String, String)> {
    let look = |island: &mut Island| island.desk().banners().shown().map(|banner| (banner.plugin.clone(), banner.id.clone()));
    island.update(cx, |island, _, _| look(island)).expect("the island window is there")
}

struct Shows(Rc<plugins::Bridge>);

impl Render for Shows {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = PageEntry { key: "@me/first#main".into(), plugin: "@me/first".into(), title: "first".into(), icon: IconSource::Name("timer".into()), rank: None, height: None, standing: Standing::Ready };
        self.0.page(&page, size(px(400.0), px(300.0)), window, cx)
    }
}

#[gpui::test]
fn a_failed_build_shows_on_that_plugins_page_until_one_succeeds(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (bridge, teller): (_, plugins::Teller) = plugins::Bridge::new(true);
    let host = bridge.clone();
    let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
    cx.update(|cx| bridge.feed(island, cx));
    let shows = bridge.clone();
    let (_, page) = cx.add_window_view(|_, _| Shows(shows));
    page.simulate_accessibility_activation();
    let said = |page: &mut VisualTestContext| {
        page.run_until_parked();
        page.update(|window, _| window.refresh());
        page.run_until_parked();
        page.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default())
    };
    teller.built("@me/first", Some("error[E0425]: cannot find value".into()));
    assert!(said(page).contains("E0425"));
    teller.built("@me/first", None);
    assert!(!said(page).contains("E0425"));
}

#[gpui::test]
#[ignore = "needs FUYU_TEST_PLUGINS, a folder holding a packaged system-indicators"]
fn caps_lock_reaches_the_island_and_the_badge_turns_it_off(cx: &mut TestAppContext) {
    let built = PathBuf::from(std::env::var_os("FUYU_TEST_PLUGINS").expect("FUYU_TEST_PLUGINS is set")).join("system-indicators");
    let id = Package::read(&built).expect("a packaged plugin").id;
    cx.executor().allow_parking();
    let home = tempfile::tempdir().expect("a folder");
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime");
    let sandbox = Arc::new(Sandbox::new(app_sandbox::Options {
        program: env!("CARGO_BIN_EXE_fuyu").into(),
        args: vec!["--plugins".into()],
        reopen: None,
        note: Arc::new(|line| eprintln!("{line}")),
    }));
    let (bridge, teller): (_, plugins::Teller) = plugins::Bridge::new(true);
    let tells = teller.clone();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("plugins"),
        runner: sandbox.clone(),
        tells: Arc::new(move |news| {
            eprintln!("{news:?}");
            tells.news(news);
        }),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    }));
    let fake = Arc::new(Keyboard::default());
    {
        let _inside = runtime.enter();
        keyboard(&kernel, fake.clone()).expect("the fake keyboard");
        app_system_all::sound(&kernel).expect("sound");
        app_system_all::screen(&kernel).expect("screens");
        app_system_all::desktop(&kernel).expect("the focused field");
    }
    runtime.block_on(kernel.start(Which::All));
    runtime.block_on(kernel.install(built, true, Patience::User)).expect("installed");
    for (key, value) in [("capsLock", true), ("passwordWarn", false), ("levelPopup", false), ("deviceUseIndicator", false)] {
        kernel.set(&id, key, Some(value.into())).expect("a setting");
    }

    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let host = bridge.clone();
    let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
    cx.update(|cx| bridge.feed(island, cx));
    teller.ready(kernel.clone());

    until(cx, "the plugin running", |_| kernel.status(&id) == Some(Status::Running));
    std::thread::sleep(Duration::from_millis(600));
    fake.caps.store(true, Ordering::SeqCst);
    until(cx, "a caps lock banner", |cx| shown(cx, island) == Some((id.to_string(), "caps-lock".to_owned())));

    let badge = format!("{id}#caps-badge").into();
    until(cx, "caps lock turned off from the badge", |cx| {
        cx.update(|cx| bridge.told(Deed::TrailPressed { key: Clone::clone(&badge) }, cx));
        std::thread::sleep(Duration::from_millis(100));
        !fake.caps.load(Ordering::SeqCst)
    });

    drop(island.update(cx, |_, window, _| window.remove_window()));
    cx.run_until_parked();
    runtime.block_on(kernel.close());
    sandbox.close();
}
