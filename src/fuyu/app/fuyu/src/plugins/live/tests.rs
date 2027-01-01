use std::{cell::RefCell, rc::Rc, sync::{Mutex, atomic::{AtomicBool, Ordering}}, time::Duration};

use app_kernel::Kernel;
use app_kit::slider::{SlideEvent, SlidePhase};
use app_render::Event;
use futures::channel::oneshot;
use fuyu_api::{BoxFuture, Failure, Inbound};
use fuyu_system_capture::screen::Screen;
use fuyu_system_sound::audio::Audio;
use fuyu_view::{Amount, Control, Field, Node, Section, column, form, progress, slider};
use gpui::{AppContext, EntityId, TestAppContext};

use super::*;
use crate::offer::fake;

mod drive;
mod owner;
mod reading;

type Sent = (At, f64, Option<f32>, bool);

struct Rig {
    bridge: Rc<Bridge>,
    host: Option<owner::Host>,
    name: &'static str,
    sent: Rc<RefCell<Vec<Sent>>>,
    hold: Rc<RefCell<Option<oneshot::Receiver<()>>>>,
}

impl Rig {
    fn new(name: &'static str) -> Self {
        let mut rig = Self::empty(name);
        if matches!(name, AUDIO | SCREEN) {
            let host = owner::Host::new();
            rig.bridge.kernel.replace(Some(host.world.kernel.clone()));
            rig.host = Some(host);
        }
        rig
    }

    fn empty(name: &'static str) -> Self {
        Self { bridge: Bridge::new(false).0, host: None, name, sent: Rc::default(), hold: Rc::default() }
    }

    fn watch(&self, at: &At, page: Entity<Page>, from: f64) {
        let mut bindings = self.bridge.bindings.borrow_mut();
        bindings.clock += 1;
        let binding = bindings.clock;
        let source = bindings.channels.entry(key(&at.plugin, self.name)).or_default();
        let owner = self.bridge.kernel().and_then(|kernel| Owner::capture(&kernel, at));
        source.watch(at, &page, binding, owner);
        source.now = Some(Live::number(from));
        self.bridge.views.borrow_mut().insert(at.clone(), page);
        self.bridge.shown.borrow_mut().insert(at.clone());
    }

    fn open(&self, plugin: &str, id: &str, from: f64, cx: &mut TestAppContext) -> At {
        self.open_at(At::new(plugin, Point::Window, id), from, cx)
    }

    fn open_at(&self, mut at: At, from: f64, cx: &mut TestAppContext) -> At {
        if !at.plugin.starts_with('@') {
            at.plugin = format!("@a/{}", at.plugin).into();
        }
        if let Some(host) = &self.host && host.world.kernel.status(&at.plugin).is_none() {
            host.install(&at.plugin, "levels", fuyu_api::PluginRuntime::Rust);
        }
        let page = cx.new(|_| Page::new(|_| {}));
        draw(&page, plain(self.name), cx);
        self.watch(&at, page, from);
        at
    }

    fn send(&self, at: &At, value: f64, finished: bool, cx: &mut TestAppContext) {
        cx.update(|cx| self.enqueue(at, value, finished, cx));
    }

    fn enqueue(&self, at: &At, value: f64, finished: bool, cx: &mut App) {
        let page = self.bridge.element(at).unwrap();
        let writer = page.read(cx).writers().active().next().unwrap().clone();
        self.submit(at, writer, value, finished, cx);
    }

    fn submit(&self, at: &At, writer: Arc<str>, value: f64, finished: bool, cx: &mut App) {
        let channel = key(&at.plugin, self.name);
        let (sent, hold) = (self.sent.clone(), self.hold.clone());
        let input = self.bridge.input(at, &channel, writer, DriveValue::Form(value), finished, cx).unwrap();
        self.bridge.queue(channel, input, cx, async move |_: &Key, input: Input| {
            sent.borrow_mut().push((input.at, input.value, input.from, input.finished));
            let waiting = hold.borrow_mut().take();
            if let Some(waiting) = waiting {
                waiting.await.unwrap();
            }
            true
        });
    }

    fn hide(&self, at: &At, cx: &mut TestAppContext) {
        self.bridge.shown.borrow_mut().remove(at);
        cx.update(|cx| self.bridge.unbind(at, cx));
    }
}

fn plain(name: &str) -> Node {
    slider("音量", 0.0, 1.0, 0.1).bind(name).on("volume").into()
}

fn draw(page: &Entity<Page>, tree: Node, cx: &mut TestAppContext) {
    let owner = cx.add_window(|_, _| Page::new(|_| {}));
    cx.update(|cx| owner.update(cx, |_, window, cx| {
        page.update(cx, |page, cx| page.set(tree, window, cx));
    }).unwrap());
}

fn later(ms: u64, cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

#[derive(Default)]
struct Requests {
    muted: AtomicBool,
    volume: Mutex<Vec<(bool, SetVolume)>>,
    brightness: Mutex<Vec<SetBrightness>>,
    hold: Mutex<Option<oneshot::Receiver<()>>>,
    successes: std::sync::atomic::AtomicUsize,
    unmutes: std::sync::atomic::AtomicUsize,
    fail: AtomicBool,
}

impl Audio for Requests {
    fn set_volume(&self, caller: Caller, request: SetVolume) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(caller.by_user);
        let muted = self.muted.load(Ordering::SeqCst);
        fake::lock(&self.volume).push((muted, request));
        self.finish(muted && (request.level == 1.0 || request.from.is_some_and(|start| request.level > start)))
    }
}

impl Screen for Requests {
    fn set_brightness(&self, caller: Caller, request: SetBrightness) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(caller.by_user);
        fake::lock(&self.brightness).push(request);
        self.finish(false)
    }
}

impl Requests {
    fn finish(&self, unmute: bool) -> BoxFuture<'_, Result<(), Failure>> {
        let hold = fake::lock(&self.hold).take();
        Box::pin(async move {
            if let Some(hold) = hold { hold.await.unwrap(); }
            if self.fail.swap(false, Ordering::SeqCst) {
                return Err(Failure::new(Failure::NOT_READY, "设备不可用"));
            }
            self.successes.fetch_add(1, Ordering::SeqCst);
            if unmute {
                self.muted.store(false, Ordering::SeqCst);
                self.unmutes.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        })
    }

    fn install(kernel: &Kernel) -> Arc<Self> {
        let requests = Arc::new(Self::default());
        kernel.system("controls", |_| {}, |ctx| {
            ctx.provide::<AudioV1>(requests.clone())
                .state(AudioV1::volume(), |_, (), _| Box::pin(std::future::pending()));
            ctx.provide::<ScreenV1>(requests.clone())
                .state(ScreenV1::brightness(), |_, (), _| Box::pin(std::future::pending()));
            Ok(())
        }).unwrap();
        requests
    }
}

fn with_services(run: impl FnOnce(&Arc<Kernel>, &Requests)) {
    let host = owner::Host::new();
    host.install("@a/one", "levels", fuyu_api::PluginRuntime::Rust);
    run(&host.world.kernel, &host.requests);
}

struct Drag {
    bridge: Rc<Bridge>,
    at: At,
    source: EntityId,
    writer: Arc<str>,
    start: SlideEvent,
}

impl Drag {
    fn send(&self, phase: SlidePhase, value: f64, cx: &mut TestAppContext) {
        let event = Event::Drive {
            channel: self.writer.clone(),
            value: DriveValue::Slide(SlideEvent { phase, value, ..self.start }),
            final_value: phase == SlidePhase::Commit,
        };
        if super::drive::handles(&self.at, &event) {
            if let Some(input) = self.bridge.capture_slider(&self.at, self.source, event) {
                cx.update(|cx| self.bridge.receive_slider(input, cx));
            }
        } else {
            cx.update(|cx| self.bridge.heard(self.at.clone(), self.source, 0, event, cx));
        }
    }
}

impl Rig {
    fn system(name: &'static str, kernel: &Arc<Kernel>) -> Self {
        let rig = Self::empty(name);
        rig.bridge.kernel.replace(Some(kernel.clone()));
        rig
    }

    fn drag(&self, at: &At, sequence: u64, origin: Option<f64>, cx: &mut TestAppContext) -> Drag {
        let page = self.bridge.face(at).unwrap().0;
        let writer = cx.update(|cx| page.read(cx).writers().active().find(|writer| writer.as_ref() == self.name).unwrap().clone());
        let source = page.entity_id();
        let id = SlideId { control: source, sequence };
        let start = SlideEvent { id, origin, start: 0.25, value: 0.25, phase: SlidePhase::Start };
        let drag = Drag { bridge: self.bridge.clone(), at: at.clone(), source, writer, start };
        drag.send(SlidePhase::Start, start.start, cx);
        drag
    }
}

struct LevelPage(Entity<Page>);

impl gpui::Render for LevelPage {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        app_kit::stage(app_kit::Theme::of(cx), self.0.clone())
    }
}

#[gpui::test]
fn rust_and_node_pages_drive_both_services_and_report_each_commit_once(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("levels", || Box::new(|message, out| {
            match message {
                Inbound::Start(start) => out.done(start.id, serde_json::json!({"serves": []})),
                Inbound::Stop { id } => out.done(*id, serde_json::Value::Null),
                Inbound::Render { id, .. } => {
                    let controls = [AUDIO, SCREEN].map(|name| slider(name, 0.0, 1.0, 0.0).step(0.25).bind(name).on(name));
                    out.done(*id, serde_json::json!(Node::from(column(controls))));
                }
                _ => {}
            }
            Ok(())
        }));
        let points = r#"points = [{ kind = "island.page/v2", id = "p", title = { zh = "页", en = "Page" } }]"#;
        world.install("@a/rust", "levels", points).await;
        world.fakes.node.store(true, Ordering::SeqCst);
        let package = world.package("@a/node", "1.0.0", "levels", &format!("runtime = \"node\"\n{points}"));
        std::fs::rename(package.join("plugin.wasm"), package.join("plugin.mjs")).unwrap();
        world.kernel.install(package, false, app_kernel::Patience::User).await.unwrap();
        world.up("@a/rust").await;
        world.up("@a/node").await;
        world
    });
    let requests = Requests::install(&world.kernel);
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    for plugin in ["@a/rust", "@a/node"] {
        let bridge = Bridge::new(false).0;
        bridge.kernel.replace(Some(world.kernel.clone()));
        let at = At::new(plugin, Point::IslandPage, "p");
        let render = || runtime.block_on(world.kernel.render(plugin, at.surface.clone(), fuyu_api::Frame::default())).unwrap();
        let tree = crate::plugins::placed::decode::<Node>(&render()).unwrap();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let inbox = heard.clone();
        let page = cx.new(|_| Page::new(move |event| inbox.borrow_mut().push(event)));
        let (_, view) = cx.add_window_view(|_, _| LevelPage(page.clone()));
        view.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(300.0)));
        bridge.views.borrow_mut().insert(at.clone(), page.clone());
        bridge.shown.borrow_mut().insert(at.clone());
        view.update(|window, cx| {
            page.update(cx, |page, cx| page.set(tree, window, cx));
            bridge.bind(&at, &page, cx);
            for name in [AUDIO, SCREEN] {
                let generation = bridge.bindings.borrow().channels[&key(&at.plugin, name)].generation;
                bridge.level(Level { name, generation, value: Some(0.5), writable: true }, cx);
            }
        });
        view.run_until_parked();
        for name in [AUDIO, SCREEN] {
            view.simulate_keystrokes("tab right");
            view.run_until_parked();
            assert!(matches!(heard.borrow().as_slice(), [
                Event::Drive { channel, value: DriveValue::Slide(SlideEvent { phase: SlidePhase::Start, .. }), .. },
                Event::Drive { value: DriveValue::Slide(SlideEvent { phase: SlidePhase::Move, .. }), .. },
            ] if &**channel == name));
            view.executor().advance_clock(Duration::from_millis(1000));
            view.run_until_parked();
            view.update(|_, cx| {
                for event in heard.take() {
                    bridge.heard(at.clone(), page.entity_id(), 0, event, cx);
                }
            });
            view.run_until_parked();
            view.executor().advance_clock(Duration::from_millis(16));
            view.run_until_parked();
        }
        assert_eq!(std::mem::take(&mut *fake::lock(&requests.volume)), [(false, SetVolume::new(0.75).with_from(Some(0.5)))]);
        assert_eq!(std::mem::take(&mut *fake::lock(&requests.brightness)), [SetBrightness::new(0.75)]);
        render();
        let acts: Vec<_> = fake::lock(&world.fakes.heard).iter().filter(|(id, _)| &**id == plugin)
            .filter_map(|(_, text)| match serde_json::from_str(text).unwrap() {
                Inbound::Act { act, .. } => Some((act.action.read::<String>().unwrap(), act.value)),
                Inbound::Drive { .. } => panic!("系统通道不应再交给插件驱动"),
                _ => None,
            }).collect();
        assert_eq!(acts, [AUDIO, SCREEN].map(|name| (name.to_owned(), Some(serde_json::json!(0.75)))));
    }
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn the_release_after_an_echo_and_external_mute_keeps_the_original_volume(cx: &mut TestAppContext) {
    with_services(|kernel, requests| {
        let rig = Rig::system(AUDIO, kernel);
        let at = rig.open("one", "a", 0.5, cx);
        let drag = rig.drag(&at, 1, Some(0.5), cx);
        later(16, cx);
        assert!(fake::lock(&requests.volume).is_empty());
        drag.send(SlidePhase::Move, 0.6, cx);
        drag.send(SlidePhase::Move, 0.75, cx);
        later(15, cx);
        assert!(fake::lock(&requests.volume).is_empty());
        later(1, cx);
        let raised = SetVolume::new(0.75).with_from(Some(0.5));
        assert_eq!(*fake::lock(&requests.volume), [(false, raised)]);
        cx.update(|cx| rig.bridge.level(Level { name: AUDIO, generation: 0, value: Some(0.75), writable: true }, cx));
        requests.muted.store(true, Ordering::SeqCst);
        drag.send(SlidePhase::Commit, 0.75, cx);
        drag.send(SlidePhase::Commit, 0.75, cx);
        drag.send(SlidePhase::Move, 0.9, cx);
        later(32, cx);
        assert_eq!(*fake::lock(&requests.volume), [(false, raised), (true, raised)]);
    });
}

#[gpui::test]
fn a_bound_return_to_origin_and_an_unknown_origin_both_commit_once_before_hide(cx: &mut TestAppContext) {
    with_services(|kernel, requests| {
        let rig = Rig::system(AUDIO, kernel);
        let at = rig.open("one", "a", 0.8, cx);
        for (sequence, origin) in [(1, Some(0.5)), (2, None), (3, Some(0.75))] {
            let drag = rig.drag(&at, sequence, origin, cx);
            drag.send(SlidePhase::Move, 0.9, cx);
            drag.send(SlidePhase::Move, 0.5, cx);
            drag.send(SlidePhase::Commit, 0.5, cx);
            drag.send(SlidePhase::Cancel, 0.5, cx);
        }
        rig.hide(&at, cx);
        later(16, cx);
        let level = SetVolume::new(0.5);
        assert_eq!(*fake::lock(&requests.volume), [
            (false, level.with_from(Some(0.5))), (false, level), (false, level.with_from(Some(0.75))),
        ]);
    });
}

#[gpui::test]
fn cancelling_one_instance_preserves_the_others_move_and_origin(cx: &mut TestAppContext) {
    with_services(|kernel, requests| {
        let rig = Rig::system(AUDIO, kernel);
        let instance = |id: &str| {
            let mut at = At::new("one", Point::Window, "levels");
            at.surface.instance = Some(id.into());
            at
        };
        let a = rig.open_at(instance("left"), 0.2, cx);
        let b = rig.open_at(instance("right"), 0.7, cx);
        let left = rig.drag(&a, 1, Some(0.2), cx);
        let right = rig.drag(&b, 1, Some(0.7), cx);
        left.send(SlidePhase::Move, 0.4, cx);
        later(5, cx);
        right.send(SlidePhase::Move, 0.9, cx);
        right.send(SlidePhase::Cancel, 0.9, cx);
        later(11, cx);
        left.send(SlidePhase::Move, 0.8, cx);
        left.send(SlidePhase::Unchanged, 0.2, cx);
        later(16, cx);
        assert_eq!(*fake::lock(&requests.volume), [(false, SetVolume::new(0.4).with_from(Some(0.2)))]);
    });
}

#[gpui::test]
fn a_late_cancel_cannot_take_the_next_drags_timer_or_commit(cx: &mut TestAppContext) {
    with_services(|kernel, requests| {
        let rig = Rig::system(SCREEN, kernel);
        let at = rig.open("one", "a", 0.3, cx);
        let first = rig.drag(&at, 1, Some(0.3), cx);
        first.send(SlidePhase::Move, 0.7, cx);
        later(5, cx);
        first.send(SlidePhase::Cancel, 0.7, cx);
        let next = rig.drag(&at, 2, Some(0.4), cx);
        next.send(SlidePhase::Move, 0.6, cx);
        first.send(SlidePhase::Cancel, 0.7, cx);
        first.send(SlidePhase::Commit, 0.7, cx);
        later(11, cx);
        assert!(fake::lock(&requests.brightness).is_empty());
        later(5, cx);
        assert_eq!(*fake::lock(&requests.brightness), [SetBrightness::new(0.6)]);
        next.send(SlidePhase::Commit, 0.6, cx);
        next.send(SlidePhase::Commit, 0.6, cx);
        later(16, cx);
        assert_eq!(*fake::lock(&requests.brightness), [SetBrightness::new(0.6); 2]);
        let old = rig.drag(&at, 3, Some(0.6), cx);
        old.send(SlidePhase::Move, 0.1, cx);
        later(5, cx);
        let newest = rig.drag(&at, 4, Some(0.6), cx);
        old.send(SlidePhase::Cancel, 0.1, cx);
        newest.send(SlidePhase::Move, 0.8, cx);
        later(11, cx);
        assert_eq!(*fake::lock(&requests.brightness), [SetBrightness::new(0.6); 2]);
        later(5, cx);
        newest.send(SlidePhase::Cancel, 0.8, cx);
        later(16, cx);
        assert_eq!(*fake::lock(&requests.brightness), [0.6, 0.6, 0.8].map(SetBrightness::new));
    });
}

#[gpui::test]
fn a_rebuilt_writer_does_not_inherit_the_previous_slide(cx: &mut TestAppContext) {
    with_services(|kernel, requests| {
        let rig = Rig::system(SCREEN, kernel);
        let at = rig.open("one", "a", 0.3, cx);
        let page = rig.bridge.element(&at).unwrap();
        let old = rig.drag(&at, 1, Some(0.3), cx);
        old.send(SlidePhase::Move, 0.7, cx);
        draw(&page, progress("读数", Amount::Live(SCREEN.into())).into(), cx);
        draw(&page, plain(SCREEN), cx);
        old.send(SlidePhase::Commit, 0.7, cx);
        later(16, cx);
        assert!(fake::lock(&requests.brightness).is_empty());
        let new = rig.drag(&at, 2, Some(0.3), cx);
        new.send(SlidePhase::Move, 0.4, cx);
        old.send(SlidePhase::Cancel, 0.7, cx);
        new.send(SlidePhase::Commit, 0.4, cx);
        rig.hide(&at, cx);
        later(16, cx);
        assert_eq!(*fake::lock(&requests.brightness), [SetBrightness::new(0.4)]);
    });
}

#[gpui::test]
fn invalid_origins_and_nonfinite_writes_never_reach_the_service(cx: &mut TestAppContext) {
    with_services(|kernel, requests| {
        let rig = Rig::system(AUDIO, kernel);
        let at = rig.open("one", "a", 0.3, cx);
        let first = rig.drag(&at, 1, Some(f64::NAN), cx);
        first.send(SlidePhase::Move, 0.5, cx);
        first.send(SlidePhase::Commit, 0.5, cx);
        let second = rig.drag(&at, 2, None, cx);
        second.send(SlidePhase::Move, f64::INFINITY, cx);
        later(16, cx);
        second.send(SlidePhase::Move, 0.8, cx);
        second.send(SlidePhase::Commit, f64::NAN, cx);
        later(16, cx);
        assert!(fake::lock(&requests.volume).is_empty());
    });
}

#[gpui::test]
fn removing_the_only_writer_does_not_turn_an_observer_into_a_writer(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.1, cx);
    let b = rig.open("one", "b", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    rig.hide(&a, cx);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    rig.send(&b, 0.3, false, cx);
    later(5, cx);
    rig.hide(&b, cx);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
}

#[gpui::test]
fn closing_one_window_keeps_the_other_windows_level_and_start(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    let b = rig.open("two", "b", 0.7, cx);
    rig.send(&b, 0.4, false, cx);
    rig.send(&b, 0.3, false, cx);
    rig.hide(&a, cx);
    cx.update(|cx| rig.bridge.level(Level { name: AUDIO, generation: 0, value: Some(0.2), writable: true }, cx));
    later(10, cx);
    assert!(rig.sent.borrow().is_empty());
    later(1, cx);
    assert_eq!(*rig.sent.borrow(), [(b, 0.3, Some(0.7), false)]);
}

#[gpui::test]
fn an_old_timer_cannot_take_or_remove_a_reopened_windows_write(cx: &mut TestAppContext) {
    let rig = Rig::new(SCREEN);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    rig.hide(&a, cx);
    let reopened = rig.open("one", "a", 0.6, cx);
    rig.send(&reopened, 0.3, false, cx);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    later(5, cx);
    assert_eq!(*rig.sent.borrow(), [(reopened, 0.3, Some(0.6), false)]);
}

#[gpui::test]
fn only_an_uninterrupted_binding_survives_redraws(cx: &mut TestAppContext) {
    let rig = Rig::new("position");
    let a = rig.open("one", "a", 0.1, cx);
    let page = rig.bridge.element(&a).unwrap();
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    rig.watch(&a, cx.new(|_| Page::new(|_| {})), 0.3);
    rig.watch(&a, page.clone(), 0.4);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    rig.send(&a, 0.7, false, cx);
    later(5, cx);
    rig.bridge.bindings.borrow_mut().retain(&a, &["other".into()]);
    rig.watch(&a, page.clone(), 0.5);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    rig.send(&a, 0.6, false, cx);
    later(5, cx);
    draw(&page, slider("进度", 0.0, 1.0, 0.2).bind("position").on("volume").into(), cx);
    rig.watch(&a, page, 0.2);
    later(11, cx);
    assert_eq!(*rig.sent.borrow(), [(a, 0.6, Some(0.5), false)]);
}

#[gpui::test]
fn a_read_only_or_unknown_interval_drops_unwritten_moves(cx: &mut TestAppContext) {
    let rig = Rig::new(SCREEN);
    let a = rig.open("one", "a", 0.4, cx);
    for (value, writable) in [(Some(0.5), false), (None, true)] {
        let page = rig.bridge.element(&a).unwrap();
        let old = cx.update(|cx| page.read(cx).writers().active().next().unwrap().clone());
        rig.send(&a, 0.8, false, cx);
        later(5, cx);
        cx.update(|cx| {
            rig.bridge.level(Level { name: SCREEN, generation: 0, value, writable }, cx);
            rig.bridge.level(Level { name: SCREEN, generation: 0, value: Some(0.6), writable: true }, cx);
            assert!(rig.bridge.input(&a, &key(&a.plugin, SCREEN), old, DriveValue::Form(0.9), true, cx).is_none());
        });
        later(11, cx);
        assert!(rig.sent.borrow().is_empty());
    }
}

#[gpui::test]
fn losing_the_newest_page_skips_only_its_input(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let b = rig.open("one", "b", 0.7, cx);
    rig.send(&b, 0.3, false, cx);
    later(5, cx);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    let _old = rig.bridge.views.borrow_mut().insert(a, cx.new(|_| Page::new(|_| {})));
    later(11, cx);
    assert_eq!(*rig.sent.borrow(), [(b, 0.3, Some(0.7), false)]);
}

#[gpui::test]
fn finishing_a_drag_keeps_the_last_value_ahead_of_the_next_drag(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.4, false, cx);
    rig.send(&a, 0.5, false, cx);
    later(5, cx);
    rig.send(&a, 0.2, true, cx);
    rig.hide(&a, cx);
    let b = rig.open("two", "b", 0.7, cx);
    rig.send(&b, 0.6, false, cx);
    later(11, cx);
    assert_eq!(rig.sent.take(), [(a, 0.2, Some(0.1), true)]);
    later(16, cx);
    assert_eq!(rig.sent.take(), [(b, 0.6, Some(0.7), false)]);
}

#[gpui::test]
fn a_custom_release_reaches_the_kernel_immediately_without_a_late_move(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("slider", fake::quiet);
        let points = r#"points = [{ kind = "island.page/v2", id = "p", title = { zh = "页", en = "Page" } }]"#;
        world.install("@a/one", "slider", points).await;
        world.up("@a/one").await;
        world
    });
    let rig = Rig::new("position");
    rig.bridge.kernel.replace(Some(world.kernel.clone()));
    let at = At::new("@a/one", Point::IslandPage, "p");
    let page = cx.new(|_| Page::new(|_| {}));
    draw(&page, plain("position"), cx);
    rig.watch(&at, page.clone(), 0.1);
    drive::installed(&rig, &at, &page, cx);
    let channel = cx.update(|cx| page.read(cx).writers().active().next().unwrap().clone());
    let entity = page.entity_id();
    let send = |value, final_value, cx: &mut TestAppContext| {
        let event = app_render::Event::Drive { channel: channel.clone(), value: DriveValue::Form(value), final_value };
        if let Some(input) = rig.bridge.capture_slider(&at, entity, event) {
            cx.update(|cx| rig.bridge.receive_slider(input, cx));
        }
    };
    let heard = || {
        runtime.block_on(world.kernel.render(&at.plugin, at.surface.clone(), fuyu_api::Frame::default())).unwrap();
        fake::lock(&world.fakes.heard).iter().filter_map(|(_, text)| match serde_json::from_str(text).unwrap() {
            fuyu_api::Inbound::Drive { value, final_value, .. } => Some((value, final_value)),
            _ => None,
        }).collect::<Vec<_>>()
    };
    send(0.8, false, cx);
    later(5, cx);
    send(0.3, true, cx);
    assert_eq!(heard(), [(0.3, true)]);
    send(0.6, false, cx);
    later(11, cx);
    assert_eq!(heard(), [(0.3, true)]);
    later(5, cx);
    assert_eq!(heard(), [(0.3, true), (0.6, false)]);
    send(0.7, false, cx);
    draw(&page, progress("读数", Amount::Live("position".into())).into(), cx);
    draw(&page, plain("position"), cx);
    send(0.9, true, cx);
    later(16, cx);
    assert_eq!(heard(), [(0.3, true), (0.6, false)]);
    drive::installed(&rig, &at, &page, cx);
    let drag = rig.drag(&at, 1, Some(0.1), cx);
    drag.send(SlidePhase::Move, 1.5, cx);
    drag.send(SlidePhase::Commit, 2.5, cx);
    assert_eq!(heard(), [(0.3, true), (0.6, false), (2.5, true)]);
    let cancelled = rig.drag(&at, 2, Some(2.5), cx);
    cancelled.send(SlidePhase::Move, 3.5, cx);
    cancelled.send(SlidePhase::Cancel, 3.5, cx);
    later(16, cx);
    assert_eq!(heard(), [(0.3, true), (0.6, false), (2.5, true)]);
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn two_writers_share_a_reading_but_not_a_pending_move(cx: &mut TestAppContext) {
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let rig = Rig::new(AUDIO);
    let at = rig.open("one", "a", 0.1, cx);
    let page = rig.bridge.element(&at).unwrap();
    let tree = |bind: &str, disabled: &str| {
        let control = Control::slider(0.1, 0.0, 1.0, 0.1, bind.into());
        let field = Field::new("level", "音量", control).with_disabled(disabled.into());
        column([plain(AUDIO), form([Section::new(vec![field])]).on("set").into(), progress("读数", Amount::Live(AUDIO.into())).into()]).into()
    };
    let b = cx.update(|cx| page.read(cx).writers().active().next().unwrap().clone());
    draw(&page, tree(AUDIO, ""), cx);
    let a = cx.update(|cx| {
        let a = page.read(cx).writers().active().find(|other| !Arc::ptr_eq(other, &b)).unwrap().clone();
        rig.submit(&at, b.clone(), 0.3, false, cx);
        rig.submit(&at, a.clone(), 0.8, false, cx);
        a
    });
    later(5, cx);
    draw(&page, tree(SCREEN, ""), cx);
    draw(&page, tree(AUDIO, ""), cx);
    cx.update(|cx| {
        assert!(rig.bridge.input(&at, &key(&at.plugin, AUDIO), a, DriveValue::Form(0.9), true, cx).is_none());
    });
    later(11, cx);
    assert_eq!(rig.sent.take(), [(at.clone(), 0.3, Some(0.1), false)]);
    let current = cx.update(|cx| page.read(cx).writers().active().find(|other| !Arc::ptr_eq(other, &b)).unwrap().clone());
    cx.update(|cx| rig.submit(&at, current, 0.6, false, cx));
    draw(&page, tree(AUDIO, "只读"), cx);
    later(16, cx);
    assert!(rig.sent.borrow().is_empty());
    cx.update(|cx| rig.submit(&at, b, 0.7, false, cx));
    let reading = Node::from(progress("读数", Amount::Live(AUDIO.into())));
    draw(&page, column([reading, fuyu_view::preview("缩图", 100, 50, plain(AUDIO)).into()]).into(), cx);
    assert_eq!(cx.update(|cx| page.read(cx).channels()), [AUDIO]);
    assert_eq!(cx.update(|cx| page.read(cx).writers().active().count()), 0);
    later(16, cx);
    assert!(rig.sent.borrow().is_empty());
}

#[gpui::test]
fn stopping_the_first_plugin_cannot_send_the_next_move_early(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.7, cx);
    let b = rig.open("two", "b", 0.7, cx);
    cx.update(|cx| {
        rig.enqueue(&a, 0.1, true, cx);
        rig.enqueue(&b, 0.3, false, cx);
        rig.bridge.stop_live(&a.plugin, cx);
    });
    later(15, cx);
    assert!(rig.sent.borrow().is_empty());
    later(1, cx);
    assert_eq!(rig.sent.take(), [(b, 0.3, Some(0.7), false)]);
}

#[gpui::test]
fn an_in_flight_write_stays_serial_and_the_following_wait_can_be_cancelled(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let (release, waiting) = oneshot::channel();
    rig.hold.replace(Some(waiting));
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(16, cx);
    assert_eq!(rig.sent.take(), [(a.clone(), 0.8, Some(0.1), false)]);
    rig.hide(&a, cx);
    let b = rig.open("two", "b", 0.7, cx);
    rig.send(&b, 0.6, false, cx);
    later(16, cx);
    assert!(rig.sent.borrow().is_empty());
    release.send(()).unwrap();
    later(5, cx);
    let c = rig.open("three", "c", 0.4, cx);
    rig.send(&c, 0.3, false, cx);
    cx.update(|cx| rig.bridge.stop_live(&b.plugin, cx));
    later(11, cx);
    assert_eq!(rig.sent.take(), [(c, 0.3, Some(0.4), false)]);
}

#[test]
fn late_samples_cannot_rewind_or_cross_plugins() {
    let one = key(&Arc::from("one"), "position");
    let two = key(&Arc::from("two"), "position");
    let mut bindings = Bindings::default();
    let channel = bindings.channels.entry(one.clone()).or_default();
    assert!(channel.put(3, LiveValue::Number(7.0)));
    assert!(!channel.put(1, LiveValue::Number(0.0)));
    assert!(!channel.put(4, LiveValue::Samples(vec![0.0; 1025])));
    assert!(bindings.channels.entry(two).or_default().put(1, LiveValue::Number(2.0)));
    assert_eq!(bindings.channels[&one].now, Some(Live::number(7.0)));
}
