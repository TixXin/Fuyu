use std::{fs, sync::Arc, time::{Duration, Instant}};

use app_kernel::{Hears, Kernel, Launch, Launching, Options, Patience, Runner, Source, Status};
use app_kit::form::Value;
use fuyu_api::PluginRuntime;
use gpui::{Entity, Role, TestAppContext, VisualTestContext};
use serde_json::{Value as Json, json};
use tokio::runtime::{Builder, Runtime};

use super::{
    source::{Said, Told, card, facts},
    window::{has, nodes, press, show_with, wait},
};
use crate::{
    Facts, SettingsWindow, Target,
    pages::{OVERVIEW, PLUGINS, SHORTCUTS},
};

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
    _home: tempfile::TempDir,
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
        Self { runtime, kernel, _home: home }
    }

    fn open<'a>(
        &self,
        cx: &'a mut TestAppContext,
        target: Target,
        settings: usize,
    ) -> (Arc<Told>, Entity<SettingsWindow>, &'a mut VisualTestContext) {
        cx.executor().allow_parking();
        let mut known = card(ID, Status::Running);
        known.runtime = self.kernel.plugins()[0].runtime;
        let given = Facts { entries: Vec::new(), cards: vec![known], ..facts() };
        let (told, shown, cx) = show_with(cx, given, target, 980.0);
        let kernel = self.kernel.clone();
        cx.update(|window, cx| shown.update(cx, |shown, cx| {
            shown.connect_plugin_pages(kernel, |_, _, _, _, _, _| None, window, cx);
        }));
        self.until(cx, |cx| shown.read_with(cx, |shown, _| {
            shown.facts.entries.first().is_some_and(|entry| entry.settings.len() == settings)
        }));
        (told, shown, cx)
    }

    fn until(&self, cx: &mut VisualTestContext, mut ready: impl FnMut(&mut VisualTestContext) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if ready(cx) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "没有等到预期的结果");
            std::thread::sleep(Duration::from_millis(5));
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
    let (told, shown, cx) = live.open(cx, Target::Plugin(ID.into()), 1);
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), PLUGINS);
    press(cx, Role::Switch, "sound");
    live.becomes(cx, "sound", Some(json!(false)));
    wait(cx);
    press(cx, Role::Switch, "sound");
    live.becomes(cx, "sound", Some(json!(true)));
    assert!(told.take().is_empty());
    live.close();
}

#[gpui::test]
fn a_change_right_before_the_window_closes_is_still_saved(cx: &mut TestAppContext) {
    let live = Live::new(PluginRuntime::Rust, &[SOUND]);
    let (told, shown, cx) = live.open(cx, Target::Page("keys"), 1);
    cx.update(move |window, cx| {
        shown.update(cx, |shown, cx| {
            shown.change("@demo/first sound", &Value::Flag(false), window, cx);
            shown.change("island/arrows", &Value::Flag(false), window, cx);
        });
        window.remove_window();
    });
    live.becomes(cx, "sound", Some(json!(false)));
    let mut said = Vec::new();
    live.until(cx, |_| {
        said.extend(told.take());
        !said.is_empty()
    });
    let [Said::Island(island)] = said.as_slice() else { panic!("{said:?}") };
    assert!(!island.arrows);
    live.close();
}

#[gpui::test]
fn words_still_being_typed_are_saved_when_the_window_closes_or_turns(cx: &mut TestAppContext) {
    for closes in [true, false] {
        let live = Live::new(PluginRuntime::Node, &[CITY]);
        let (_, shown, cx) = live.open(cx, Target::Plugin(ID.into()), 1);
        press(cx, Role::TextInput, "city");
        cx.simulate_input("Oslo");
        cx.run_until_parked();
        assert_eq!(live.kept("city"), None);
        cx.update(move |window, cx| {
            if closes {
                window.remove_window();
            } else {
                shown.update(cx, |shown, cx| shown.go(Target::Overview, window, cx));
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
    let (_, shown, cx) = live.open(cx, Target::Plugin(ID.into()), 2);
    assert!(has(cx, "volume"));
    press(cx, Role::Switch, "sound");
    assert!(!has(cx, "volume"));
    live.becomes(cx, "sound", Some(json!(false)));
    press(cx, Role::Tab, "Home");
    press(cx, Role::Tab, "Changed by me");
    assert!(has(cx, "sound") && !has(cx, "volume"));
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("volume");
    wait(cx);
    assert!(shown.read_with(cx, |shown, _| shown.hits.iter().any(|hit|
        hit.title == "volume" && hit.field.as_deref() == Some("@demo/first sound") && hit.toggle.is_none()
    )));
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| shown.update(cx, |shown, cx| shown.go(Target::Plugin(ID.into()), window, cx)));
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
fn direct_search_switches_use_the_original_plugin_and_do_not_index_values(cx: &mut TestAppContext) {
    let live = Live::new(PluginRuntime::Node, &[SOUND, FOLDER]);
    live.kernel.set(ID, "folder", Some(json!("private-folder-value"))).unwrap();
    let (told, shown, cx) = live.open(cx, Target::Overview, 2);
    assert_eq!(shown.read_with(cx, |shown, _| shown.page()), OVERVIEW);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("private-folder-value");
    wait(cx);
    assert!(shown.read_with(cx, |shown, _| shown.hits.is_empty()));
    press(cx, Role::Button, "Clear search");
    cx.simulate_input("node first sound");
    wait(cx);
    press(cx, Role::Switch, "sound");
    live.becomes(cx, "sound", Some(json!(false)));
    assert!(told.take().is_empty());
    assert!(shown.read_with(cx, |shown, _| shown.query == "node first sound"));
    press(cx, Role::Button, "Clear search");
    cx.simulate_input("Ctrl+Shift+W");
    wait(cx);
    assert!(shown.read_with(cx, |shown, _| shown.hits.iter().any(|hit| hit.page == SHORTCUTS)));
    live.close();
}
