#[path = "../src/plugins/mod.rs"]
mod plugins;
#[path = "../../kernel/tests/fake/mod.rs"]
mod fake;

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, News, Options, Package, Patience, Runner, Running, Status, Which, Why};
use app_kit::{Spec, Theme, icon::IconSource, install};
use app_sandbox::Sandbox;
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use app_shell_ui::{Deed, Host, Island, PageEntry, Room, Standing};
use app_system_base::{Result, poll::Poller, subscription::Subscription, timer::DueSink};
use app_system_machine::device::{DeviceService, Devices, Report, Sensors};
use fuyu_api::{Inbound, Point, Surface, UserAct};
use fuyu_system_base::timer::{Due, Notice};
use fuyu_system_machine::device::{DeviceV1, InUse};
use fuyu_view::{Action, Clock, Trail};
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
fn without_an_open_pop_up_nothing_leaves_and_nothing_opens(cx: &mut TestAppContext) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let home = tempfile::tempdir().expect("a folder");
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("plugins"),
        runner: Arc::new(Sandbox::new(app_sandbox::Options { program: "no-such-program".into(), args: Vec::new(), reopen: None, note: Arc::new(|_| {}) })),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    }));
    assert_eq!(plugins::popup_of(&kernel, "@me/gone", "open"), None);
    let (bridge, teller): (_, plugins::Teller) = plugins::Bridge::new(true);
    let host = bridge.clone();
    let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
    cx.update(|cx| bridge.feed(island, cx));
    teller.ready(kernel);
    cx.run_until_parked();
    cx.update(|cx| bridge.press_popup("@me/gone", "popup", cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    let left = cx.update(|cx| bridge.leave("@me/gone", cx));
    assert!(!cx.foreground_executor().block_test(left));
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

#[derive(Debug, Clone, PartialEq)]
enum Bell {
    Rang { id: String, due: i64 },
    Hushed { id: String },
}

#[derive(Default)]
struct Bells(Mutex<Vec<Bell>>);

impl DueSink for Bells {
    fn due(&self, _: &str, due: &Due, _: &Notice) {
        self.0.lock().unwrap().push(Bell::Rang { id: due.id.clone(), due: due.due_ms });
    }

    fn dismiss(&self, _: &str, id: &str) {
        self.0.lock().unwrap().push(Bell::Hushed { id: id.to_owned() });
    }
}

impl Bells {
    fn rang(&self, id: &str) -> Vec<i64> {
        let heard = self.0.lock().unwrap();
        heard.iter().filter_map(|bell| match bell {
            Bell::Rang { id: rung, due } if rung == id => Some(*due),
            _ => None,
        }).collect()
    }

    fn taken_back(&self, id: &str) -> bool {
        let heard = self.0.lock().unwrap();
        let rang = heard.iter().position(|bell| matches!(bell, Bell::Rang { id: rung, .. } if rung == id));
        rang.is_some_and(|at| heard[at..].contains(&Bell::Hushed { id: id.to_owned() }))
    }
}

struct SlowFirstLook {
    sandbox: Arc<Sandbox>,
    by_ms: Arc<AtomicU64>,
}

struct SlowCopy {
    copy: Arc<dyn Running>,
    by: Duration,
    turns: AtomicUsize,
}

impl Runner for SlowFirstLook {
    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let by = Duration::from_millis(self.by_ms.load(Ordering::SeqCst));
        Box::pin(async move {
            let copy = self.sandbox.launch(launch, hears).await?;
            Ok(Arc::new(SlowCopy { copy, by, turns: AtomicUsize::new(0) }) as Arc<dyn Running>)
        })
    }
}

impl Running for SlowCopy {
    fn turn(&self, messages: u32, batch: Vec<u8>) {
        if self.turns.fetch_add(1, Ordering::SeqCst) != 1 || self.by.is_zero() {
            return self.copy.turn(messages, batch);
        }
        let (copy, by) = (self.copy.clone(), self.by);
        std::thread::spawn(move || {
            std::thread::sleep(by);
            copy.turn(messages, batch);
        });
    }

    fn stop(&self) {
        self.copy.stop();
    }
}

const PAGE_KEY: &str = "@fuyu/timer#main";
const ON_THE_PAGE: &str = "开秒表";
const LOADING: &str = "加载中";
const PAUSE: &str = "暂停";
const OVER: &str = "时间到";

struct Bench {
    home: tempfile::TempDir,
    package: PathBuf,
    id: Arc<str>,
    runtime: tokio::runtime::Runtime,
    kernel: Arc<Kernel>,
    sandbox: Arc<Sandbox>,
    bells: Arc<Bells>,
    slow_ms: Arc<AtomicU64>,
    in_step: Arc<AtomicBool>,
    told: mpsc::Receiver<(News, mpsc::Sender<()>)>,
    teller: plugins::Teller,
    island: WindowHandle<Island>,
    window: VisualTestContext,
}

impl Bench {
    fn open(cx: &mut TestAppContext) -> Self {
        let package = PathBuf::from(std::env::var_os("FUYU_TEST_PLUGINS").expect("FUYU_TEST_PLUGINS is set")).join("timer");
        let id = Package::read(&package).expect("a packaged plugin").id;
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
        let slow_ms = Arc::new(AtomicU64::new(0));
        let in_step = Arc::new(AtomicBool::new(false));
        let (tell, told) = mpsc::channel::<(News, mpsc::Sender<()>)>();
        let (tells, stepping) = (teller.clone(), in_step.clone());
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("plugins"),
            runner: Arc::new(SlowFirstLook { sandbox: sandbox.clone(), by_ms: slow_ms.clone() }),
            tells: Arc::new(move |news| {
                if !stepping.load(Ordering::SeqCst) {
                    return tells.news(news);
                }
                let (done, handled) = mpsc::channel();
                if tell.send((news, done)).is_ok() {
                    let _ = handled.recv_timeout(Duration::from_secs(5));
                }
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 480),
            fallback: BTreeSet::new(),
            limits: Limits::default(),
            runtime: runtime.handle().clone(),
        }));
        let bells = Arc::new(Bells::default());
        {
            let _inside = runtime.enter();
            app_system_all::timer(&kernel, home.path().join("timers.json"), bells.clone()).expect("timers");
        }
        runtime.block_on(kernel.start(Which::All));
        runtime.block_on(kernel.install(package.clone(), false, Patience::User)).expect("installed");

        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
        cx.update(|cx| bridge.feed(island, cx));
        teller.ready(kernel.clone());
        let mut window = VisualTestContext::from_window(island.into(), cx);
        window.simulate_resize(size(px(1000.0), px(700.0)));
        window.simulate_accessibility_activation();
        let bench = Self { home, package, id, runtime, kernel, sandbox, bells, slow_ms, in_step, told, teller, island, window };
        until(cx, "the plugin running", |_| bench.kernel.status(&bench.id) == Some(Status::Running));
        bench
    }

    fn frame(&mut self) -> String {
        self.window.executor().advance_clock(Duration::from_millis(16));
        self.window.run_until_parked();
        self.window.update(|window, _| window.refresh());
        self.window.run_until_parked();
        self.window.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default())
    }

    fn see(&mut self, cx: &mut TestAppContext, what: &str, mut ready: impl FnMut(&str) -> bool) -> String {
        let began = Instant::now();
        loop {
            cx.run_until_parked();
            let frame = self.frame();
            if ready(&frame) {
                return frame;
            }
            assert!(began.elapsed() < Duration::from_secs(40), "{what} did not show: {frame}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn unfold(&mut self, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| island.open_at(Some(PAGE_KEY), OpenedBy::Click, window, cx)).expect("the island window is there");
    }

    fn fold(&mut self, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| island.fold(window, cx)).expect("the island window is there");
    }

    fn act(&self, action: &str) {
        let act = UserAct { action: Action(action.into()), ..UserAct::default() };
        self.kernel.act(&self.id, Surface::new(Point::IslandPage, "main"), act);
    }

    fn trail(&self) -> Option<Trail> {
        let placed = self.kernel.placed(Point::Collapsed).into_iter().find(|placed| placed.plugin == self.id)?;
        serde_json::from_str(placed.content.get()).ok()
    }

    fn end(&self) -> Option<i64> {
        match self.trail()?.time? {
            Clock::Countdown(until) => i64::try_from(until).ok(),
            _ => None,
        }
    }

    fn set_to_ring_at(&self, id: &str) -> Option<i64> {
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(self.home.path().join("timers.json")).ok()?).ok()?;
        let slip = saved["timers"].as_array()?.iter().find(|slip| slip["id"] == id)?;
        Some(slip["sinceMs"].as_i64()? + slip["millis"].as_i64()?)
    }

    fn folder(&self) -> PathBuf {
        self.kernel.plugins().into_iter().find(|plugin| plugin.id == self.id).expect("installed").folder
    }

    fn install_again(&mut self, cx: &mut TestAppContext) -> Vec<String> {
        let before = self.folder();
        let mut frames = vec![self.frame()];
        self.in_step.store(true, Ordering::SeqCst);
        let (kernel, package) = (self.kernel.clone(), self.package.clone());
        let task = self.runtime.spawn(async move { kernel.install(package, false, Patience::User).await });
        let began = Instant::now();
        let mut finished = None;
        while finished.is_none_or(|at: Instant| at.elapsed() < Duration::from_secs(1)) {
            assert!(began.elapsed() < Duration::from_secs(30), "the install did not finish");
            match self.told.recv_timeout(Duration::from_millis(5)) {
                Ok((news, done)) => {
                    self.teller.news(news);
                    cx.run_until_parked();
                    frames.push(self.frame());
                    let _ = done.send(());
                }
                Err(_) => {
                    cx.run_until_parked();
                    frames.push(self.frame());
                }
            }
            if finished.is_none() && task.is_finished() {
                finished = Some(Instant::now());
            }
        }
        self.in_step.store(false, Ordering::SeqCst);
        while let Ok((news, done)) = self.told.try_recv() {
            self.teller.news(news);
            let _ = done.send(());
        }
        self.runtime.block_on(task).expect("the install ran").expect("installed again");
        assert_ne!(self.folder(), before, "the new copy is in its own folder");
        frames.push(self.frame());
        frames
    }

    fn close(mut self, cx: &mut TestAppContext) {
        self.window.update(|window, _| window.remove_window());
        cx.run_until_parked();
        self.runtime.block_on(self.kernel.close());
        self.sandbox.close();
    }
}

fn entries(path: &Path) -> usize {
    std::fs::read_dir(path).map_or(0, |found| found.count())
}

fn every_frame(frames: &[String], what: &str, holds: impl Fn(&str) -> bool) {
    if let Some(at) = frames.iter().position(|frame| !holds(frame)) {
        panic!("{what}: frame {at} of {}: {}", frames.len(), frames[at]);
    }
}

#[gpui::test]
#[ignore = "needs FUYU_TEST_PLUGINS, a folder holding a packaged timer"]
fn a_new_copy_of_the_timer_keeps_the_countdown_and_the_island_does_not_flash(cx: &mut TestAppContext) {
    let mut bench = Bench::open(cx);
    let bells = bench.bells.clone();
    let row = "倒计时 · 00:25";
    bench.unfold(cx);
    bench.see(cx, "the timer page", |frame| frame.contains(ON_THE_PAGE));
    bench.act(r#"{"Start":25000}"#);
    bench.see(cx, "the countdown", |frame| frame.contains(row) && frame.contains(PAUSE));
    let end = bench.end().expect("a countdown on the trail");

    let frames = bench.install_again(cx);
    every_frame(&frames, "the open page stayed", |frame| frame.contains(ON_THE_PAGE) && frame.contains(row) && frame.contains(PAUSE) && !frame.contains(LOADING));
    assert_eq!(bench.end(), Some(end), "the countdown ends when it did");
    let set = bench.set_to_ring_at("t1").expect("still set");
    eprintln!("the ring moved by {} ms", set - end);
    assert!((set - end).abs() < 250, "the ring moved by {} ms", set - end);

    let buttons = |frame: &str| frame.matches(PAUSE).count();
    let alone = buttons(&frames[frames.len() - 1]);
    bench.act(r#""Stopwatch""#);
    bench.see(cx, "the new copy drawing a second row", |frame| buttons(frame) > alone && frame.contains(row));
    bench.act(r#"{"Remove":"t2"}"#);
    bench.see(cx, "the second row gone", |frame| buttons(frame) == alone);

    bench.fold(cx);
    bench.see(cx, "the countdown on the bar", |frame| frame.contains(row) && !frame.contains(ON_THE_PAGE));
    let frames = bench.install_again(cx);
    every_frame(&frames, "the trail stayed", |frame| frame.contains(row));
    assert_eq!(bench.end(), Some(end), "the countdown ends when it did");
    assert!(bells.rang("t1").is_empty(), "it rang before its time");

    bench.see(cx, "the ring", |_| !bells.rang("t1").is_empty());
    assert!((bells.rang("t1")[0] - end).abs() < 250, "it rang {} ms off", bells.rang("t1")[0] - end);
    let over = |bench: &Bench| bench.trail().is_some_and(|trail| trail.text == OVER);
    until(cx, "the bar saying time is up", |_| over(&bench));
    let frames = bench.install_again(cx);
    every_frame(&frames, "the rung trail stayed", |frame| frame.contains(row));
    let began = Instant::now();
    bench.see(cx, "a quiet second", |_| began.elapsed() > Duration::from_secs(1));
    assert!(over(&bench), "the bar stopped saying time is up");
    assert_eq!(bells.rang("t1").len(), 1, "it rang once");
    assert!(!bells.taken_back("t1"), "the notice on screen was taken back");

    bench.unfold(cx);
    bench.see(cx, "the rung row", |frame| frame.contains(ON_THE_PAGE) && frame.contains(OVER));
    let frames = bench.install_again(cx);
    every_frame(&frames, "the rung page stayed", |frame| frame.contains(ON_THE_PAGE) && frame.contains(OVER) && !frame.contains(LOADING));
    assert_eq!(bells.rang("t1").len(), 1, "it rang once");
    assert!(!bells.taken_back("t1"), "the notice on screen was taken back");

    let home = bench.home.path().join("plugins");
    let packages = entries(&home.join("packages").join(&*bench.id));
    let snapshots = entries(&home.join("snapshots").join(&*bench.id));
    let most = Limits::default().snapshots;
    assert!(snapshots <= most && packages <= most + 1, "5 installs of one version left {packages} package folders and {snapshots} snapshots");
    assert_eq!(entries(&home.join("trash")), 0, "the trash is emptied");
    assert_eq!(entries(&home.join("packages").join(".staging")), 0, "nothing is left half copied");
    bench.close(cx);
}

#[gpui::test]
#[ignore = "needs FUYU_TEST_PLUGINS, a folder holding a packaged timer"]
fn a_countdown_that_ends_while_the_new_copy_is_tried_rings_once(cx: &mut TestAppContext) {
    let mut bench = Bench::open(cx);
    let bells = bench.bells.clone();
    bench.unfold(cx);
    bench.see(cx, "the timer page", |frame| frame.contains(ON_THE_PAGE));
    bench.act(r#"{"Start":600000}"#);
    bench.see(cx, "the long countdown", |frame| frame.contains("倒计时 · 10:00"));
    let long = bench.end().expect("a countdown on the trail");
    bench.act(r#"{"Start":6000}"#);
    bench.see(cx, "the short countdown", |frame| frame.contains("倒计时 · 00:06"));

    bench.slow_ms.store(7_000, Ordering::SeqCst);
    bench.install_again(cx);
    bench.slow_ms.store(0, Ordering::SeqCst);

    bench.see(cx, "the ring", |frame| !bells.rang("t2").is_empty() && frame.contains(OVER));
    let began = Instant::now();
    bench.see(cx, "a quiet while", |_| began.elapsed() > Duration::from_secs(3));
    let moved = bench.set_to_ring_at("t1").expect("still set") - long;
    eprintln!("the other countdown moved by {moved} ms, rings of the short one: {}", bells.rang("t2").len());
    assert_eq!(bells.rang("t2").len(), 1, "it rang once");
    assert!(!bells.taken_back("t2"), "the notice on screen was taken back");
    assert!(moved.abs() < 250, "the other countdown moved by {moved} ms");
    bench.close(cx);
}

fn drawing() -> fake::Act {
    Box::new(|message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, serde_json::json!({ "serves": [] })),
            Inbound::Stop { id } => out.done(*id, serde_json::json!(null)),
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

fn press(cx: &mut TestAppContext, island: WindowHandle<Island>, label: &str) {
    let mut window = VisualTestContext::from_window(island.into(), cx);
    for _ in 0..60 {
        window.executor().advance_clock(Duration::from_millis(16));
        window.update(|window, _| window.refresh());
        window.run_until_parked();
    }
    let (x, y) = window.update(|window, _| {
        let scale = f64::from(window.scale_factor());
        let tree = window.last_a11y_tree_update().expect("a tree of what is drawn");
        let bounds = tree.nodes.iter().find(|(_, node)| node.label() == Some(label)).and_then(|(_, node)| node.bounds()).expect("drawn");
        (((bounds.x0 + bounds.x1) / 2.0 / scale) as f32, ((bounds.y0 + bounds.y1) / 2.0 / scale) as f32)
    });
    window.simulate_click(gpui::point(px(x), px(y)), gpui::Modifiers::default());
    window.run_until_parked();
}

fn point(kind: &str, id: &str, more: &str) -> String {
    format!(r#"{{ kind = "{kind}", id = "{id}", title = {{ zh = "{id}", en = "{id}" }}{more} }}"#)
}

#[gpui::test]
fn a_header_of_a_plugin_shows_on_the_pages_it_names_and_goes_with_the_plugin(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime");
    let _inside = runtime.enter();
    let world = fake::World::new();
    world.fakes.script("drawing", drawing);
    let agents = [point("island.page/v2", "main", "")];
    let awake = [point("island.header/v2", "button", r#", pages = ["agents"]"#), point("island.page/v2", "own", "")];
    let always = [point("island.header/v2", "always", "")];
    let lost = [point("island.header/v2", "lost", r#", pages = ["nobody"]"#)];
    for (id, points) in [("@a/agents", &agents[..]), ("@a/awake", &awake[..]), ("@a/always", &always[..]), ("@a/lost", &lost[..])] {
        runtime.block_on(world.install(id, "drawing", &format!("points = [{}]", points.join(", "))));
    }

    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let (bridge, teller): (_, plugins::Teller) = plugins::Bridge::new(true);
    let host = bridge.clone();
    let island = cx.add_window(move |_, _| Island::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), Room { width: 1000.0, height: 700.0 }));
    cx.update(|cx| bridge.feed(island, cx));
    teller.ready(world.kernel.clone());
    let mut window = VisualTestContext::from_window(island.into(), cx);
    window.simulate_resize(size(px(1000.0), px(700.0)));
    window.simulate_accessibility_activation();

    let mut see = |cx: &mut TestAppContext, what: &str, ready: &dyn Fn(&str) -> bool| {
        let mut frame = String::new();
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(20) {
            for news in fake::lock(&world.news).drain(..) {
                teller.news(news);
            }
            cx.run_until_parked();
            window.executor().advance_clock(Duration::from_millis(16));
            window.update(|window, _| window.refresh());
            window.run_until_parked();
            frame = window.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default());
            if ready(&frame) {
                return frame;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{what} did not show: {frame}");
    };
    let open = |cx: &mut TestAppContext, page: &str| {
        island.update(cx, |island, window, cx| island.open_at(Some(page), OpenedBy::Click, window, cx)).expect("the island window is there");
    };
    let told = |plugin: &str, id: &str, visible: bool| world.heard(plugin, &format!(r#""id":"{id}"}},"visible":{visible}"#));
    let button = |visible: bool| told("@a/awake", "button", visible);
    let always = |visible: bool| told("@a/always", "always", visible);

    cx.run_until_parked();
    open(cx, "@a/awake#own");
    see(cx, "the button for every page", &|frame| frame.contains("drawn:always:34") && frame.contains("drawn:own"));
    assert_eq!((always(true), button(true), told("@a/lost", "lost", true)), (1, 0, 0));

    open(cx, "@a/agents#main");
    let frame = see(cx, "the button of the named page", &|frame| frame.contains("drawn:button:34") && frame.contains("drawn:always:34"));
    assert!(!frame.contains("drawn:lost"));
    assert_eq!((button(true), button(false)), (1, 0));
    press(cx, island, "drawn:button:34");
    see(cx, "the press reaching the plugin", &|_| world.heard("@a/awake", "Pressed") == 1);

    open(cx, "@a/awake#own");
    see(cx, "the named button leaving", &|frame| !frame.contains("drawn:button") && button(false) == 1);

    island.update(cx, |island, window, cx| island.fold(window, cx)).expect("the island window is there");
    see(cx, "nothing seen while folded", &|_| always(false) == 1);

    open(cx, "@a/agents#main");
    see(cx, "both buttons again", &|frame| frame.contains("drawn:button:34") && frame.contains("drawn:always:34"));
    runtime.block_on(world.kernel.turn_off("@a/awake", Why::User)).expect("turned off");
    see(cx, "the button going with its plugin", &|frame| !frame.contains("drawn:button") && frame.contains("drawn:always") && frame.contains("drawn:main"));

    drop(island.update(cx, |_, window, _| window.remove_window()));
    cx.run_until_parked();
    runtime.block_on(world.kernel.close());
}
