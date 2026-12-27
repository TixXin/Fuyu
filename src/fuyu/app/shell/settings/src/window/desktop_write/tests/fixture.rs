use std::{fs, sync::{Arc, mpsc}};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner};
use app_shell_core::desktop::settings::Saved;
use fuyu_api::PluginRuntime;
use tokio::runtime::{Builder, Runtime};

use crate::Desk;

pub(super) const ID: &str = "@demo/first";

struct Idle;

impl Runner for Idle {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("设置桌面组件不应启动插件")
    }
}

pub(super) struct Fixture {
    pub desk: Arc<Desk>,
    pub kept: Preferences,
    pub kernel: Arc<Kernel>,
    pub runtime: Runtime,
    pub home: tempfile::TempDir,
    heard: mpsc::Receiver<Saved>,
}

impl Fixture {
    pub fn new() -> Self {
        let runtime = Builder::new_current_thread().enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let kernel = runtime.block_on(async {
            Arc::new(Kernel::new(Options {
                home: home.path().join("engine"),
                runner: Arc::new(Idle),
                tells: Arc::new(|_| {}),
                locale: "zh-CN".into(),
                utc_offset_min: Box::new(|| 0),
                fallback: Default::default(),
                limits: Default::default(),
                runtime: tokio::runtime::Handle::current(),
            }))
        });
        let path = home.path().join("settings.json");
        let kept = Preferences::open(path.clone()).0;
        kept.set("desktop", &super::pair()).unwrap();
        let desk = Arc::new(Desk::new(kept.clone()));
        desk.ready(kernel.clone());
        let (send, heard) = mpsc::channel();
        kept.on_change(move |part| {
            if part == "desktop" {
                let raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                send.send(serde_json::from_value(raw[part].clone()).unwrap()).unwrap();
            }
        });
        Self { desk, kept, kernel, runtime, home, heard }
    }

    pub fn install(&self, runtime: &str, version: &str, other: bool) {
        let folder = self.home.path().join(runtime);
        fs::create_dir_all(&folder).unwrap();
        let entry = if runtime == "node" { "plugin.mjs" } else { "plugin.wasm" };
        fs::write(folder.join(entry), "").unwrap();
        let extra = if other {
            r#", { kind = "widget/v2", id = "other", title = { zh = "另一种", en = "Other" } }"#
        } else {
            ""
        };
        let manifest = format!(r#"
id = "{ID}"
version = "{version}"
runtime = "{runtime}"
license = "MIT"
icon = "box"
title = {{ zh = "时钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
start_if = "setting:place"
settings = [{{ key = "place", kind = "folder", title = {{ zh = "位置", en = "Location" }}, default = "" }}]
points = [{{ kind = "widget/v2", id = "clock", title = {{ zh = "时钟", en = "Clock" }} }}{extra}]
"#);
        fs::write(folder.join("plugin.toml"), manifest).unwrap();
        self.runtime.block_on(self.kernel.install(folder, false, Patience::User)).unwrap();
    }

    pub fn replace(&self, saved: &Saved) {
        self.kept.set("desktop", saved).unwrap();
        self.take();
    }

    pub fn take(&self) -> Vec<Saved> {
        self.heard.try_iter().collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.runtime.block_on(self.kernel.close());
    }
}
