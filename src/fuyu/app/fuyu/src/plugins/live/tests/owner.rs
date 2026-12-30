use app_kernel::Patience;
use fuyu_api::PluginRuntime::{self, Node as Js, Rust};
use tokio::runtime::{Builder, Runtime};

use super::*;

mod desktop;

const A: &str = "@a/one";
const B: &str = "@a/two";
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "plugin-window/v1", id = "levels", window = "normal", height = 260, title = { zh = "调节", en = "Levels" } },
    { kind = "widget/v2", id = "card", title = { zh = "卡片", en = "Card" } }
]"#;

pub(super) struct Host {
    runtime: Runtime,
    pub(super) world: fake::World,
    pub(super) requests: Arc<Requests>,
}

impl Host {
    pub(super) fn new() -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, Ordering::SeqCst);
        let requests = Requests::install(&world.kernel);
        Self { runtime, world, requests }
    }

    pub(super) fn install(&self, plugin: &str, script: &'static str, kind: PluginRuntime) {
        self.world.fakes.script(script, || fake::plain(&[], |message, out| {
            if let Inbound::RenderWidget { id, .. } = message {
                out.done(*id, serde_json::json!(plain(AUDIO)));
            }
            Ok(())
        }));
        let spec = format!("runtime = \"{}\"\n{POINTS}", kind.as_str());
        let package = self.world.package(plugin, "1.0.0", script, &spec);
        if kind == Js {
            std::fs::rename(package.join("plugin.wasm"), package.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(async {
            self.world.kernel.install(package, false, Patience::User).await.unwrap();
            self.world.up(plugin).await;
        });
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

impl Host {
    fn hold(&self) -> oneshot::Sender<()> {
        let (release, wait) = oneshot::channel();
        *fake::lock(&self.requests.hold) = Some(wait);
        release
    }

    fn report(&self, drag: &Drag, value: f64, cx: &mut TestAppContext) {
        let act = fuyu_api::UserAct::new(fuyu_view::Action::of(&"volume")).with_value(Some(serde_json::json!(value)));
        cx.update(|cx| drag.bridge.heard(drag.at.clone(), drag.source, 0, Event::Act(act), cx));
        let at = &drag.at;
        self.runtime.block_on(self.world.kernel.render(&at.plugin, at.surface.clone(), fuyu_api::Frame::default())).unwrap();
    }

    fn expect(&self, sent: usize, succeeded: usize, unmutes: usize, actions: usize) {
        assert_eq!(fake::lock(&self.requests.volume).len() + fake::lock(&self.requests.brightness).len(), sent);
        assert_eq!(self.requests.successes.load(Ordering::SeqCst), succeeded);
        assert_eq!(self.requests.unmutes.load(Ordering::SeqCst), unmutes);
        let heard = fake::lock(&self.world.fakes.heard);
        let acts = heard.iter().filter(|(_, text)| match serde_json::from_str(text).unwrap() {
            Inbound::Act { .. } => true,
            Inbound::Drive { .. } => panic!("系统设置不经过插件驱动"),
            _ => false,
        }).count();
        assert_eq!(acts, actions);
    }

    fn remove(&self, plugin: &str) {
        self.runtime.block_on(self.world.kernel.uninstall(plugin, true)).unwrap();
    }
}

impl Rig {
    fn show(&self, at: &At, cx: &mut TestAppContext) {
        let page = self.bridge.element(at).unwrap();
        self.bridge.shown.borrow_mut().insert(at.clone());
        cx.update(|cx| self.bridge.bind(at, &page, cx));
    }

    fn panel(&self, plugin: &str, cx: &mut TestAppContext) -> At {
        let at = At::new(plugin, Point::Window, "levels");
        let page = cx.new(|_| Page::new(|_| {}));
        draw(&page, plain(self.name), cx);
        self.bridge.views.borrow_mut().insert(at.clone(), page);
        self.show(&at, cx);
        self.echo(0.5, cx);
        at
    }

    fn echo(&self, value: f32, cx: &mut TestAppContext) {
        let generation = self.generation();
        cx.update(|cx| self.bridge.level(Level { name: self.name, generation, value: Some(value), writable: true }, cx));
    }

    fn generation(&self) -> u64 {
        let bindings = self.bridge.bindings.borrow();
        let source = &bindings.channels[&key(&Arc::from(A), self.name)];
        assert!(source.listening.is_some());
        source.generation
    }
}

impl Drag {
    fn submit(&self, phase: SlidePhase, value: f64, cx: &mut TestAppContext) -> bool {
        let channel = key(&self.at.plugin, &self.writer);
        let change = DriveValue::Slide(SlideEvent { phase, value, ..self.start });
        cx.update(|cx| {
            let Some(input) = self.bridge.input(&self.at, &channel, self.writer.clone(), change, phase == SlidePhase::Commit, cx)
                else { return false };
            self.bridge.queue(channel, input, cx, write);
            true
        })
    }
}

#[gpui::test]
fn only_the_original_installation_can_finish_after_echo_and_external_mute(cx: &mut TestAppContext) {
    for (kind, replacement) in [(Rust, None), (Js, None), (Rust, Some(Rust)), (Js, Some(Js)), (Rust, Some(Js)), (Js, Some(Rust))] {
        let host = Host::new();
        host.install(A, "first", kind);
        let rig = Rig::system(AUDIO, &host.world.kernel);
        let a = rig.panel(A, cx);
        let release = host.hold();
        let drag = rig.drag(&a, 1, Some(0.5), cx);
        assert!(drag.submit(SlidePhase::Move, 0.75, cx));
        later(16, cx);
        host.expect(1, 0, 0, 0);
        rig.echo(0.75, cx);
        draw(&rig.bridge.element(&a).unwrap(), plain(AUDIO), cx);
        rig.show(&a, cx);
        host.requests.muted.store(true, Ordering::SeqCst);
        assert!(drag.submit(SlidePhase::Commit, 0.75, cx));
        assert!(!drag.submit(SlidePhase::Commit, 0.75, cx));
        host.report(&drag, 0.75, cx);
        if let Some(next) = replacement {
            host.install(A, "next", next);
        }
        host.expect(1, 0, 0, 1);
        release.send(()).unwrap();
        later(32, cx);
        let raised = SetVolume::new(0.75).with_from(Some(0.5));
        if replacement.is_some() {
            host.expect(1, 1, 0, 1);
            assert!(host.requests.muted.load(Ordering::SeqCst));
            assert_eq!(*fake::lock(&host.requests.volume), [(false, raised)]);
        } else {
            host.expect(2, 2, 1, 1);
            assert_eq!(*fake::lock(&host.requests.volume), [(false, raised), (true, raised)]);
        }
    }
}

#[gpui::test]
fn replacing_one_window_skips_only_its_final_and_preserves_hidden_finals_in_order(cx: &mut TestAppContext) {
    for name in [AUDIO, SCREEN] {
        let host = Host::new();
        host.install(A, "first", Js);
        host.install(B, "second", Rust);
        let rig = Rig::system(name, &host.world.kernel);
        let a = rig.panel(A, cx);
        let generation = rig.generation();
        let b = rig.panel(B, cx);
        assert_eq!(rig.generation(), generation);
        let release = host.hold();
        let first = rig.drag(&a, 1, Some(0.5), cx);
        assert!(first.submit(SlidePhase::Move, 0.75, cx));
        later(16, cx);
        host.expect(1, 0, 0, 0);
        assert!(first.submit(SlidePhase::Commit, 0.875, cx));
        let second = rig.drag(&b, 1, Some(0.75), cx);
        assert!(second.submit(SlidePhase::Commit, 0.25, cx));
        host.report(&first, 0.875, cx);
        host.report(&second, 0.25, cx);
        rig.hide(&a, cx);
        rig.hide(&b, cx);
        host.install(A, "next", Rust);
        release.send(()).unwrap();
        later(0, cx);
        host.expect(2, 2, 0, 2);
        if name == AUDIO {
            assert_eq!(*fake::lock(&host.requests.volume), [
                (false, SetVolume::new(0.75).with_from(Some(0.5))),
                (false, SetVolume::new(0.25).with_from(Some(0.75))),
            ]);
        } else {
            assert_eq!(*fake::lock(&host.requests.brightness), [0.75, 0.25].map(SetBrightness::new));
        }
    }
}

#[gpui::test]
fn a_stale_newest_move_or_final_does_not_consume_the_other_windows_timer(cx: &mut TestAppContext) {
    for phase in [SlidePhase::Move, SlidePhase::Commit] {
        let host = Host::new();
        host.install(A, "first", Rust);
        host.install(B, "second", Js);
        let rig = Rig::system(SCREEN, &host.world.kernel);
        let a = rig.panel(A, cx);
        let b = rig.panel(B, cx);
        let left = rig.drag(&a, 1, Some(0.5), cx);
        let right = rig.drag(&b, 1, Some(0.5), cx);
        assert!(right.submit(SlidePhase::Move, 0.25, cx));
        later(5, cx);
        assert!(left.submit(phase, 0.75, cx));
        host.install(A, "replacement", Rust);
        later(10, cx);
        host.expect(0, 0, 0, 0);
        later(1, cx);
        host.expect(1, 1, 0, 0);
        assert_eq!(*fake::lock(&host.requests.brightness), [SetBrightness::new(0.25)]);
        right.send(SlidePhase::Cancel, 0.25, cx);
    }
}

#[gpui::test]
fn a_return_to_the_same_id_runtime_and_version_cannot_revive_old_controls(cx: &mut TestAppContext) {
    let host = Host::new();
    host.install(A, "first", Rust);
    let rig = Rig::system(AUDIO, &host.world.kernel);
    let a = rig.panel(A, cx);
    let old = rig.drag(&a, 1, Some(0.5), cx);
    assert!(old.submit(SlidePhase::Move, 0.75, cx));
    later(5, cx);
    host.remove(A);
    host.install(A, "middle", Js);
    host.remove(A);
    host.install(A, "first", Rust);
    assert!(!old.submit(SlidePhase::Commit, 0.75, cx));
    later(11, cx);
    let page = rig.bridge.element(&a).unwrap();
    draw(&page, plain(AUDIO), cx);
    rig.show(&a, cx);
    let redrawn = rig.drag(&a, 2, Some(0.5), cx);
    assert!(!redrawn.submit(SlidePhase::Move, 0.75, cx));
    assert!(!redrawn.submit(SlidePhase::Commit, 0.75, cx));
    rig.hide(&a, cx);
    rig.show(&a, cx);
    rig.echo(0.5, cx);
    let shown = rig.drag(&a, 3, Some(0.5), cx);
    assert!(!shown.submit(SlidePhase::Commit, 0.75, cx));
    later(16, cx);
    host.expect(0, 0, 0, 0);
    let fresh = rig.panel(A, cx);
    let new = rig.drag(&fresh, 1, Some(0.5), cx);
    assert!(new.submit(SlidePhase::Move, 0.25, cx));
    old.send(SlidePhase::Cancel, 0.75, cx);
    later(16, cx);
    assert!(new.submit(SlidePhase::Commit, 0.375, cx));
    later(16, cx);
    host.expect(2, 2, 0, 0);
    assert_eq!(*fake::lock(&host.requests.volume), [0.25, 0.375].map(|level| (false, SetVolume::new(level).with_from(Some(0.5)))));
}

#[gpui::test]
fn a_failed_write_and_stale_final_leave_the_other_move_on_its_normal_delay(cx: &mut TestAppContext) {
    let host = Host::new();
    host.install(A, "first", Rust);
    host.install(B, "second", Js);
    let rig = Rig::system(AUDIO, &host.world.kernel);
    let a = rig.panel(A, cx);
    let b = rig.panel(B, cx);
    let release = host.hold();
    let left = rig.drag(&a, 1, Some(0.5), cx);
    let right = rig.drag(&b, 1, Some(0.25), cx);
    left.send(SlidePhase::Move, 0.75, cx);
    later(16, cx);
    host.expect(1, 0, 0, 0);
    right.send(SlidePhase::Move, 0.625, cx);
    left.send(SlidePhase::Commit, 0.875, cx);
    host.install(A, "replacement", Js);
    host.requests.fail.store(true, Ordering::SeqCst);
    release.send(()).unwrap();
    later(15, cx);
    host.expect(1, 0, 0, 0);
    later(1, cx);
    host.expect(2, 1, 0, 0);
    assert_eq!(*fake::lock(&host.requests.volume), [
        (false, SetVolume::new(0.75).with_from(Some(0.5))),
        (false, SetVolume::new(0.625).with_from(Some(0.25))),
    ]);
}

#[gpui::test]
fn the_next_install_can_queue_behind_an_old_write_without_reviving_an_old_final(cx: &mut TestAppContext) {
    let host = Host::new();
    host.install(A, "first", Rust);
    let rig = Rig::system(SCREEN, &host.world.kernel);
    let at = rig.panel(A, cx);
    let release = host.hold();
    let old = rig.drag(&at, 1, Some(0.5), cx);
    assert!(old.submit(SlidePhase::Move, 0.75, cx));
    later(16, cx);
    assert!(old.submit(SlidePhase::Commit, 0.875, cx));
    host.remove(A);
    host.install(A, "middle", Js);
    host.remove(A);
    host.install(A, "first", Rust);
    let new = rig.panel(A, cx);
    let drag = rig.drag(&new, 1, Some(0.75), cx);
    assert!(drag.submit(SlidePhase::Commit, 0.25, cx));
    let last = rig.drag(&new, 2, Some(0.25), cx);
    assert!(last.submit(SlidePhase::Commit, 0.375, cx));
    old.send(SlidePhase::Cancel, 0.875, cx);
    later(16, cx);
    host.expect(1, 0, 0, 0);
    release.send(()).unwrap();
    later(0, cx);
    host.expect(3, 3, 0, 0);
    assert_eq!(*fake::lock(&host.requests.brightness), [0.75, 0.25, 0.375].map(SetBrightness::new));
}

#[gpui::test]
fn an_off_installation_is_rejected_before_the_bridge_gets_its_notice(cx: &mut TestAppContext) {
    let host = Host::new();
    host.install(A, "first", Js);
    let rig = Rig::system(AUDIO, &host.world.kernel);
    let a = rig.panel(A, cx);
    let drag = rig.drag(&a, 1, Some(0.5), cx);
    assert!(drag.submit(SlidePhase::Move, 0.75, cx));
    later(5, cx);
    host.runtime.block_on(host.world.kernel.turn_off(A, app_kernel::Why::User)).unwrap();
    later(11, cx);
    assert!(!drag.submit(SlidePhase::Commit, 0.75, cx));
    host.expect(0, 0, 0, 0);
}

#[gpui::test]
fn a_new_kernel_cannot_spend_old_inputs_or_lose_its_own(cx: &mut TestAppContext) {
    let first = Host::new();
    let second = Host::new();
    first.install(A, "same", Rust);
    second.install(A, "same", Rust);
    let rig = Rig::system(SCREEN, &first.world.kernel);
    let a = rig.panel(A, cx);
    let release = first.hold();
    let old = rig.drag(&a, 1, Some(0.5), cx);
    old.send(SlidePhase::Move, 0.75, cx);
    later(16, cx);
    old.send(SlidePhase::Commit, 0.875, cx);
    rig.bridge.kernel.replace(Some(second.world.kernel.clone()));
    rig.show(&a, cx);
    assert!(!rig.drag(&a, 2, Some(0.5), cx).submit(SlidePhase::Commit, 0.75, cx));
    rig.hide(&a, cx);
    let new = rig.panel(A, cx);
    let drag = rig.drag(&new, 1, Some(0.5), cx);
    drag.send(SlidePhase::Commit, 0.25, cx);
    release.send(()).unwrap();
    later(16, cx);
    first.expect(1, 1, 0, 0);
    second.expect(1, 1, 0, 0);
    assert_eq!(*fake::lock(&first.requests.brightness), [SetBrightness::new(0.75)]);
    assert_eq!(*fake::lock(&second.requests.brightness), [SetBrightness::new(0.25)]);
}

#[gpui::test]
fn rebuilding_brightness_cannot_reassign_a_disabled_volume_control(cx: &mut TestAppContext) {
    let host = Host::new();
    host.install(A, "first", Rust);
    let mut rig = Rig::system(AUDIO, &host.world.kernel);
    let at = rig.panel(A, cx);
    let page = rig.bridge.element(&at).unwrap();
    let tree = |action: &str| {
        let screen = slider("亮度", 0.0, 1.0, 0.5).bind(SCREEN).on(action);
        column([plain(AUDIO), screen.into()]).into()
    };
    draw(&page, tree("before"), cx);
    rig.show(&at, cx);
    rig.name = SCREEN;
    rig.echo(0.5, cx);
    rig.name = AUDIO;
    let generation = rig.generation();
    cx.update(|cx| rig.bridge.level(Level { name: AUDIO, generation, value: None, writable: false }, cx));
    host.install(A, "next", Js);
    draw(&page, tree("after"), cx);
    rig.show(&at, cx);
    rig.echo(0.5, cx);
    let volume = rig.drag(&at, 1, Some(0.5), cx);
    assert!(!volume.submit(SlidePhase::Commit, 0.75, cx));
    rig.name = SCREEN;
    let brightness = rig.drag(&at, 2, Some(0.5), cx);
    assert!(brightness.submit(SlidePhase::Commit, 0.25, cx));
    later(16, cx);
    host.expect(1, 1, 0, 0);
    assert_eq!(*fake::lock(&host.requests.brightness), [SetBrightness::new(0.25)]);
}
