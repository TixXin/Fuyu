use std::{fs, sync::{Arc, mpsc}};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner};
use app_shell_core::desktop::settings::Saved;
use fuyu_api::PluginRuntime;
use tokio::runtime::Builder;

use crate::Desk;

pub(super) const ID: &str = "@demo/tea";

struct Idle;

impl Runner for Idle {
    fn available(&self, _: PluginRuntime) -> bool {
        true
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("切换桌面组件不应启动插件")
    }
}

pub(super) fn with_tea(
    kind: PluginRuntime,
    check: impl FnOnce(Arc<Desk>, &Preferences, mpsc::Receiver<Saved>),
) {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("tea");
    fs::create_dir(&folder).unwrap();
    let entry = match kind {
        PluginRuntime::Rust => "plugin.wasm",
        PluginRuntime::Node => "plugin.mjs",
    };
    fs::write(folder.join(entry), "").unwrap();
    let manifest = format!(r#"
id = "{ID}"
runtime = "{}"
version = "1.0"
license = "MIT"
icon = "box"
title = {{ zh = "茶", en = "Tea" }}
summary = {{ zh = "", en = "" }}
start_if = "setting:place"
settings = [{{ key = "place", kind = "folder", title = {{ zh = "位置", en = "Location" }}, default = "" }}]
points = [
    {{ kind = "widget/v2", id = "card", title = {{ zh = "卡片", en = "Card" }} }},
    {{ kind = "widget/v2", id = "pot", title = {{ zh = "茶壶", en = "Pot" }} }}
]
"#, kind.as_str());
    fs::write(folder.join("plugin.toml"), manifest).unwrap();

    let runtime = Builder::new_current_thread().enable_time().build().unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"),
        runner: Arc::new(Idle),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: runtime.handle().clone(),
    }));
    let installed = runtime.block_on(kernel.install(folder, false, Patience::User)).unwrap();
    assert_eq!(installed.as_ref(), ID);

    let path = home.path().join("settings.json");
    let preferences = Preferences::open(path.clone()).0;
    let desk = Arc::new(Desk::new(preferences.clone()));
    desk.ready(kernel.clone());
    let (send, writes) = mpsc::channel();
    preferences.on_change(move |part| {
        if part == "desktop" {
            let raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            send.send(serde_json::from_value(raw[part].clone()).unwrap()).unwrap();
        }
    });
    check(desk, &preferences, writes);
    runtime.block_on(kernel.close());
}
