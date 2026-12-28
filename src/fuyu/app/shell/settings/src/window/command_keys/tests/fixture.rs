use std::{fs, sync::Arc, time::Duration};

use app_kernel::{
    Hears, Kernel, Launch, Launching, News, Options, Patience, Preferences, Runner, Running, Status,
};
use app_kit::{Lang, Spec, Theme, install};
use futures::channel::oneshot;
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use gpui::{
    Entity, KeyUpEvent, Keystroke, Modifiers, Role, Task, TestAppContext, VisualTestContext,
    point, px, size,
};
use tokio::{runtime::Runtime, sync::Notify, time::timeout};

use crate::{Desk, SettingsWindow, Target, pages::SHORTCUTS};

pub(super) const RUST: &str = "@one/keys";
pub(super) const NODE: &str = "@two/keys";
pub(super) const OPEN: &str = "open-island";
pub(super) const USUAL: &str = if cfg!(target_os = "macos") { "F6" } else { "F5" };
pub(super) const COMMANDS: &str = r#"
commands = [
    { id = "open-island", title = { zh = "打开", en = "Open" }, key = "F5", mac_key = "F6" },
    { id = "list", title = { zh = "列出", en = "List" } }
]
"#;

struct Host;
struct Instance(Arc<dyn Hears>);

impl Runner for Host {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async move { Ok(Arc::new(Instance(hears)) as Arc<dyn Running>) })
    }
}

impl Running for Instance {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let replies: Vec<_> = read_batch(&batch).into_iter().filter_map(|message| match message.unwrap() {
            Inbound::Start(start) => Some(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
            Inbound::Stop { id } => Some(Outbound::Done { id, body: raw(&()).unwrap() }),
            _ => None,
        }).collect();
        self.0.answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

pub(super) struct Fixture {
    pub kernel: Arc<Kernel>,
    pub desk: Arc<Desk>,
    pub home: tempfile::TempDir,
    ready: Arc<Notify>,
    runtime: Runtime,
}

impl Fixture {
    pub fn new(cx: &mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let ready = Arc::new(Notify::new());
        let started = ready.clone();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Host),
            tells: Arc::new(move |news| {
                if matches!(news, News::Status { status: Status::Running, .. }) {
                    started.notify_one();
                }
            }),
            runtime: runtime.handle().clone(),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
        }));
        let desk = Arc::new(Desk::new(Preferences::open(home.path().join("settings.json")).0));
        desk.ready(kernel.clone());
        Self { kernel, desk, home, ready, runtime }
    }

    pub fn install(&self, id: &str, declarations: &str) {
        let (kind, file) = if id == NODE { ("node", "plugin.mjs") } else { ("rust", "plugin.wasm") };
        let folder = self.home.path().join(kind);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(file), "unused").unwrap();
        let manifest = format!(r#"
id = "{id}"
runtime = "{kind}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{ zh = "同名", en = "Same" }}
summary = {{ zh = "", en = "" }}
{declarations}
"#);
        fs::write(folder.join("plugin.toml"), manifest).unwrap();
        self.runtime.block_on(async {
            self.kernel.install(folder, false, Patience::User).await.unwrap();
            timeout(Duration::from_secs(5), self.ready.notified()).await.unwrap();
        });
    }

    pub fn open<'a>(&self, cx: &'a mut TestAppContext) -> (Entity<SettingsWindow>, &'a mut VisualTestContext) {
        let desk = self.desk.clone();
        let kernel = self.kernel.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut view = SettingsWindow::new(desk, Target::Page(SHORTCUTS), window, cx);
            view.connect_plugin_pages(kernel, |_, _, _, _, _, _| None, window, cx);
            view
        });
        cx.simulate_resize(size(px(1100.0), px(1600.0)));
        cx.simulate_accessibility_activation();
        (view, cx)
    }

    pub fn check(&self, plugin: &str, id: &str, raw: Option<&str>) {
        let key = self.kernel.key_snapshot(plugin, id).unwrap();
        assert_eq!(key.override_key(), raw);
        assert_eq!(key.key(), raw.or(key.default_key()).filter(|value| !value.is_empty()));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.runtime.block_on(self.kernel.close());
    }
}

pub(super) async fn settle(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| view.update(cx, |view, _| std::mem::replace(&mut view.queue, Task::ready(())))).await;
    cx.run_until_parked();
}

pub(super) fn pause(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) -> oneshot::Sender<()> {
    let (release, wait) = oneshot::channel();
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let before = std::mem::replace(&mut view.queue, Task::ready(()));
        view.queue = cx.spawn_in(window, async move |_, _| {
            before.await;
            let _ = wait.await;
        });
    }));
    release
}

pub(super) fn turn(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext, page: &'static str) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.turn(page, None, window, cx)));
    cx.run_until_parked();
}

pub(super) fn button(cx: &mut VisualTestContext, name: &str) -> Option<gpui::Point<gpui::Pixels>> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update()?;
        let bounds = tree.nodes.iter().find(|(_, node)| {
            node.role() == Role::Button && node.label() == Some(name)
        })?.1.bounds()?;
        let scale = f64::from(window.scale_factor());
        Some(point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32)))
    })
}

pub(super) fn press(cx: &mut VisualTestContext, name: &str) {
    let middle = button(cx, name).unwrap_or_else(|| panic!("未找到按钮 {name}"));
    cx.simulate_click(middle, Modifiers::default());
    cx.run_until_parked();
}

pub(super) fn key(cx: &mut VisualTestContext, input: &'static str) {
    cx.simulate_keystrokes(input);
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(input).unwrap() });
    cx.run_until_parked();
}
