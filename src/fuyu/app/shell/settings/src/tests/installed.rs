use std::{
    fs,
    sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}},
    time::{Duration, Instant},
};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Patience, Preferences, Refusal, Runner, Source, Status, Which};
use fuyu_api::PluginRuntime;
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{lock, screen::open_on, source::{Told, card}};
use crate::{Card, Desk, Facts, FreshSettings, Target};

pub const FIRST: &str = "@demo/first";
pub const SECOND: &str = "@demo/second";

struct Held {
    launches: Arc<AtomicUsize>,
    node: Arc<AtomicBool>,
}

impl Runner for Held {
    fn available(&self, runtime: PluginRuntime) -> bool {
        runtime == PluginRuntime::Rust || self.node.load(Ordering::SeqCst)
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(Refusal::Failed("not started".into())) })
    }
}

pub struct Installed {
    runtime: tokio::runtime::Runtime,
    kernel: Arc<Kernel>,
    pub launches: Arc<AtomicUsize>,
    node: Arc<AtomicBool>,
    _home: tempfile::TempDir,
}

impl Installed {
    pub fn new(told: &Told, plugins: &[(&str, bool)]) -> Self {
        Self::of(told, plugins, PluginRuntime::Rust)
    }

    pub fn of(told: &Told, plugins: &[(&str, bool)], kind: PluginRuntime) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let launches = Arc::new(AtomicUsize::new(0));
        let node = Arc::new(AtomicBool::new(false));
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Held { launches: launches.clone(), node: node.clone() }),
            tells: Arc::new(|_| {}),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Limits { faults: 1, ..Default::default() },
            runtime: runtime.handle().clone(),
        }));
        for (at, (id, on)) in plugins.iter().enumerate() {
            let folder = home.path().join(format!("plugin-{at}"));
            fs::create_dir(&folder).unwrap();
            let code = if kind == PluginRuntime::Rust { "plugin.wasm" } else { "plugin.mjs" };
            fs::write(folder.join(code), "").unwrap();
            fs::write(folder.join("plugin.toml"), format!(r#"
id = "{id}"
runtime = "{}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{ zh = "{id}", en = "{id}" }}
summary = {{ zh = "", en = "" }}
"#, kind.as_str())).unwrap();
            runtime.block_on(kernel.install_local(folder, Source::File, Patience::User, !*on)).unwrap();
        }
        let desk = Arc::new(Desk::new(Preferences::open(home.path().join("prefs.json")).0));
        desk.ready(kernel.clone());
        *lock(&told.installed) = Some(desk);
        let installed = Self { runtime, kernel, launches, node, _home: home };
        for (id, on) in plugins {
            assert_eq!(installed.saved_on(id), Some(*on), "{id}");
        }
        installed
    }

    pub fn allow_node(&self) {
        self.node.store(true, Ordering::SeqCst);
    }

    pub fn blocked_without_node(&self) {
        self.runtime.block_on(self.kernel.start(Which::All));
        let start = Instant::now();
        while !self.kernel.plugins_with_switches().iter().all(|(_, switch)| switch.can_retry()) {
            assert!(start.elapsed() < Duration::from_secs(5), "缺少 Node 的插件没有停下");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn saved_on(&self, id: &str) -> Option<bool> {
        let _inside = self.runtime.enter();
        self.kernel.plugins_with_switches().iter()
            .find(|(plugin, _)| &*plugin.id == id)
            .map(|(_, switch)| switch.saved_on())
    }

    pub fn settle(&self, cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if ready(cx) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "没有等到插件状态变化");
            std::thread::yield_now();
        }
    }
}

pub fn local(id: &str, status: Status) -> Card {
    Card { official: false, ..card(id, status) }
}

pub fn show_installed<'a>(
    cx: &'a mut TestAppContext,
    facts: Facts,
    plugins: &[(&str, bool)],
    target: Target,
    width: f32,
) -> (Arc<Told>, Installed, Entity<FreshSettings>, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    let told = Arc::new(Told::default());
    *lock(&told.facts) = facts;
    let installed = Installed::new(&told, plugins);
    let (shown, cx) = open_on(cx, told.clone(), target, width);
    (told, installed, shown, cx)
}
