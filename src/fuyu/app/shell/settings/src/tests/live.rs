use std::{fs, sync::Arc, time::{Duration, Instant}};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Source};
use app_kit::form::Value;
use fuyu_api::PluginRuntime;
use gpui::{Entity, Role, TestAppContext, VisualTestContext};
use serde_json::{Value as Json, json};
use tokio::runtime::{Builder, Runtime};

use super::screen::{changes, has, nodes, open_on, press, wait};
use crate::{Desk, FreshSettings, Target};

const ID: &str = "@demo/first";
const SOUND: &str = r#"{ key = "sound", kind = "toggle", default = true, title = { zh = "声音", en = "sound" } }"#;
const CITY: &str = r#"{ key = "city", kind = "text", default = "", title = { zh = "城市", en = "city" } }"#;
const FOLDER: &str = r#"{ key = "folder", kind = "folder", default = "", title = { zh = "文件夹", en = "folder" } }"#;
const VOLUME: &str = r#"{ key = "volume", kind = "text", default = "60", title = { zh = "音量", en = "volume" }, show_if = { key = "sound", is = true } }"#;

struct Off;

impl Runner for Off {
    fn available(&self, _: PluginRuntime) -> bool {
        true
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("改设置不应启动停用的插件")
    }
}

struct Live {
    runtime: Runtime,
    kernel: Arc<Kernel>,
    home: tempfile::TempDir,
}

impl Live {
    fn new(kind: PluginRuntime, settings: &[&str]) -> Self {
        let runtime = Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("sample");
        fs::create_dir(&folder).unwrap();
        let code = if kind == PluginRuntime::Rust { "plugin.wasm" } else { "plugin.mjs" };
        fs::write(folder.join(code), "").unwrap();
        fs::write(folder.join("plugin.toml"), format!(r#"
id = "{ID}"
runtime = "{}"
version = "1.0.0"
license = "MIT"
icon = "box"
title = {{ zh = "第一个", en = "First" }}
summary = {{ zh = "", en = "" }}
settings = [{}]
"#, kind.as_str(), settings.join(", "))).unwrap();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Off),
            tells: Arc::new(|_| {}),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: runtime.handle().clone(),
        }));
        runtime.block_on(kernel.install_local(folder, Source::File, Patience::User, true)).unwrap();
        Self { runtime, kernel, home }
    }

    fn open<'a>(
        &self,
        cx: &'a mut TestAppContext,
        target: Target,
    ) -> (Arc<Desk>, Entity<FreshSettings>, &'a mut VisualTestContext) {
        cx.executor().allow_parking();
        let desk = Arc::new(Desk::new(Preferences::open(self.home.path().join("settings.json")).0));
        desk.ready(self.kernel.clone());
        let (shown, cx) = open_on(cx, desk.clone(), target, 980.0);
        let kernel = self.kernel.clone();
        cx.update(|_, cx| shown.update(cx, |shown, cx| {
            shown.on_flush(|task, cx| cx.spawn(async move |_| task.await).detach());
            shown.connect_plugins(kernel, cx);
        }));
        self.until(cx, |cx| shown.read_with(cx, |shown, _| shown.has_read(ID)));
        (desk, shown, cx)
    }

    fn until(&self, cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if ready(cx) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "没有等到预期的结果");
            std::thread::yield_now();
        }
    }

    fn kept(&self, key: &str) -> Option<Json> {
        let snapshot = self.runtime.block_on(self.kernel.settings_snapshot(ID)).unwrap();
        snapshot.is_set(key).then(|| snapshot.values()[key].clone())
    }

    fn becomes(&self, cx: &mut VisualTestContext, key: &str, value: Option<Json>) {
        self.until(cx, |_| self.kept(key) == value);
    }

    fn close(self) {
        self.runtime.block_on(self.kernel.close());
    }
}

#[gpui::test]
fn a_plugin_setting_is_stored_with_its_plugin(cx: &mut TestAppContext) {
    let live = Live::new(PluginRuntime::Rust, &[SOUND]);
    let (_, shown, cx) = live.open(cx, Target::Plugin(ID.into()));
    assert_eq!(shown.read_with(cx, |shown, _| shown.shown_page()), format!("plugin:{ID}"));
    press(cx, Role::Switch, "sound");
    live.becomes(cx, "sound", Some(json!(false)));
    wait(cx);
    press(cx, Role::Switch, "sound");
    live.becomes(cx, "sound", Some(json!(true)));
    live.close();
}

#[gpui::test]
fn a_change_right_before_the_window_closes_is_still_saved(cx: &mut TestAppContext) {
    let live = Live::new(PluginRuntime::Rust, &[SOUND]);
    let (_, shown, cx) = live.open(cx, Target::Plugin(ID.into()));
    cx.update(|_, cx| shown.update(cx, |shown, cx| shown.change("@demo/first sound", Value::Flag(false), cx)));
    cx.update(|window, _| window.remove_window());
    live.becomes(cx, "sound", Some(json!(false)));
    live.close();
}

#[gpui::test]
fn words_still_being_typed_are_saved_when_the_window_closes_or_turns(cx: &mut TestAppContext) {
    for closes in [true, false] {
        let live = Live::new(PluginRuntime::Node, &[CITY]);
        let (_, shown, cx) = live.open(cx, Target::Plugin(ID.into()));
        press(cx, Role::TextInput, "city");
        cx.simulate_input("Oslo");
        cx.run_until_parked();
        assert_eq!(live.kept("city"), None);
        cx.update(move |window, cx| {
            if closes {
                window.remove_window();
            } else {
                shown.update(cx, |shown, cx| shown.visit(Target::Overview, window, cx));
            }
        });
        live.becomes(cx, "city", Some(json!("Oslo")));
        live.close();
    }
}

#[gpui::test]
fn a_switch_shows_and_hides_what_hangs_on_it_and_leaves_its_value_alone(cx: &mut TestAppContext) {
    let live = Live::new(PluginRuntime::Rust, &[SOUND, VOLUME]);
    live.kernel.set(ID, "volume", Some(json!("35"))).unwrap();
    let (_, shown, cx) = live.open(cx, Target::Plugin(ID.into()));
    assert!(has(cx, "volume"));
    press(cx, Role::Switch, "sound");
    assert!(!has(cx, "volume"));
    live.becomes(cx, "sound", Some(json!(false)));
    changes(cx);
    assert!(has(cx, "sound") && !has(cx, "volume"));
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("volume");
    wait(cx);
    let found = cx.update(|_, cx| shown.update(cx, |shown, _| shown.finds("volume")));
    assert!(found.iter().any(|(_, field, label)| label.starts_with("volume") && field == "@demo/first volume"), "{found:?}");
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| shown.update(cx, |shown, cx| shown.visit(Target::Plugin(ID.into()), window, cx)));
    cx.run_until_parked();
    press(cx, Role::Switch, "sound");
    let all = nodes(cx);
    let volume = all.iter().find(|node| node.role() == Role::TextInput && node.label() == Some("volume"));
    assert_eq!(volume.and_then(|node| node.value()), Some("35"));
    live.becomes(cx, "sound", Some(json!(true)));
    assert_eq!(live.kept("volume"), Some(json!("35")));
    live.close();
}

#[gpui::test]
fn a_search_does_not_index_what_a_setting_holds(cx: &mut TestAppContext) {
    let live = Live::new(PluginRuntime::Node, &[SOUND, FOLDER]);
    live.kernel.set(ID, "folder", Some(json!("private-folder-value"))).unwrap();
    let (_, shown, cx) = live.open(cx, Target::Overview);
    let found = cx.update(|_, cx| shown.update(cx, |shown, _| shown.finds("private-folder-value")));
    assert!(found.is_empty(), "{found:?}");
    let found = cx.update(|_, cx| shown.update(cx, |shown, _| shown.finds("folder")));
    assert!(!found.is_empty());
    live.close();
}
