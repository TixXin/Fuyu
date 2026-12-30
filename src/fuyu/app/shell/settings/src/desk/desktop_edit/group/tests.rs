use std::{fs, path::Path, sync::{Arc, mpsc}};

use app_kernel::{
    Hears, Kernel, Launch, Launching, Options, Patience, PluginRecord, PluginState, Preferences, Runner,
};
use app_kit::form::Value::Flag;
use app_shell_core::desktop::settings::Saved;
use fuyu_api::PluginRuntime::{self, Node, Rust};
use serde_json::{Value, json};

use super::super::DESKTOP;
use crate::{Desk, DesktopSave, Source, desktop, tests::{lock, source::{Told, offer}}};
use DesktopSave::{Conflict, Unchanged};

const ID: &str = "@demo/clock";

fn pair() -> Value {
    json!({
        "on":true, "made":52, "items":[
            {"id":"17","plugin":ID,"widget":"clock","home":{"id":"main","key":"0,0:1920x1080"},
             "left":16,"top":32,"width":208,"height":144,"settings":{"city":"Paris"},"revision":4},
            {"id":"52","plugin":ID,"widget":"clock","home":{"id":"side","key":"1920,0:1920x1080"},
             "left":48,"top":80,"width":208,"height":144,"settings":{"city":"Rome"},"revision":7,
             "click_through":true},
            {"id":"30","plugin":ID,"widget":"timer"}
        ]
    })
}

struct Idle;

impl Runner for Idle {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("移除组件不应启动插件")
    }
}

async fn install(kernel: &Kernel, home: &Path, runtime: PluginRuntime, version: &str) -> PluginState {
    let folder = home.join(version);
    fs::create_dir(&folder).unwrap();
    let entry = if runtime == Node { "plugin.mjs" } else { "plugin.wasm" };
    fs::write(folder.join(entry), "").unwrap();
    fs::write(folder.join("plugin.toml"), format!(r#"
id = "{ID}"
version = "{version}"
runtime = "{}"
license = "MIT"
icon = "clock"
title = {{ zh = "时钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
start_if = "setting:place"
settings = [{{ key = "place", kind = "folder", title = {{ zh = "位置", en = "Location" }}, default = "" }}]
points = [{{ kind = "widget/v2", id = "clock", title = {{ zh = "时钟", en = "Clock" }} }}]
"#, runtime.as_str())).unwrap();
    kernel.install(folder, false, Patience::User).await.unwrap();
    let Some(PluginRecord::Installed(owner)) = kernel.plugin_states().remove(ID) else { panic!() };
    assert_eq!(owner.runtime, runtime);
    assert_eq!(owner.declares_widget("clock"), Some(true));
    owner
}

struct Removal {
    home: tempfile::TempDir,
    kernel: Arc<Kernel>,
    desk: Desk,
    owner: PluginState,
    original: Saved,
    proposed: Saved,
    heard: mpsc::Receiver<String>,
}

impl Removal {
    async fn new(runtime: PluginRuntime) -> Self {
        let home = tempfile::tempdir().unwrap();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Idle),
            tells: Arc::new(|_| {}),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        }));
        let owner = install(&kernel, home.path(), runtime, "1.0").await;
        let kept = Preferences::open(home.path().join("settings.json")).0;
        kept.set(DESKTOP, &pair()).unwrap();
        let (send, heard) = mpsc::channel();
        kept.on_change(move |part| send.send(part.to_owned()).unwrap());
        let desk = Desk::new(kept);
        desk.ready(kernel.clone());
        let original = desk.desktop().0;
        let mut proposed = original.clone();
        assert!(desktop::store(&mut proposed, &desktop::card_key(&format!("{ID}#clock")), &Flag(false)));
        assert_eq!(proposed.cards.items.len(), 1);
        assert_eq!(proposed.cards.items[0].id, "30");
        Self { home, kernel, desk, owner, original, proposed, heard }
    }

    fn save(&self, source: &dyn Source) -> Result<DesktopSave, String> {
        source.set_desktop_widget_from(&self.original, &self.proposed, Some(&self.owner))
    }

    fn replace(&self, raw: &Value) {
        self.desk.kept.set(DESKTOP, raw).unwrap();
        assert_eq!(self.heard.try_recv(), Ok(DESKTOP.to_owned()));
    }

    fn check(&self, expected: &Value) {
        let bytes = fs::read(self.home.path().join("settings.json")).unwrap();
        let disk: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(&disk[DESKTOP], expected);
        assert_eq!(self.desk.kept.get::<Value>(DESKTOP).unwrap().as_ref(), Some(expected));
        assert!(self.heard.try_recv().is_err());
    }
}

#[tokio::test]
async fn a_changed_or_replaced_copy_keeps_every_current_copy() {
    for runtime in [Rust, Node] {
        let f = Removal::new(runtime).await;
        let reject = |raw: Value| {
            f.replace(&raw);
            assert_eq!(f.save(&f.desk), Ok(Conflict));
            f.check(&raw);
        };
        for (field, value) in [
            ("settings", json!({"city":"Tokyo"})), ("revision", json!(8)),
            ("home", json!({"id":"main","key":"0,0:1920x1080"})),
            ("left", json!(96)), ("width", json!(209)), ("click_through", json!(false)),
            ("plugin", json!("@other/clock")), ("widget", json!("timer")),
        ] {
            let mut raw = pair();
            raw["items"][1][field] = value;
            reject(raw);
        }
        let mut missing = pair();
        missing["items"].as_array_mut().unwrap().remove(1);
        reject(missing);
        let mut reassigned = pair();
        reassigned["items"][0]["widget"] = json!("timer");
        reassigned["items"][1]["widget"] = json!("timer");
        reject(reassigned);
        let mut extra = pair();
        extra["made"] = json!(61);
        extra["items"].as_array_mut().unwrap().push(json!({"id":"61","plugin":ID,"widget":"clock"}));
        reject(extra);
        let mut replaced = pair();
        replaced["made"] = json!(61);
        replaced["items"][1]["id"] = json!("61");
        reject(replaced);
        let mut sibling = pair();
        sibling["items"][2].as_object_mut().unwrap().remove("id");
        reject(sibling);
        let mut unnumbered = pair();
        unnumbered["made"] = json!(51);
        unnumbered["items"][1].as_object_mut().unwrap().remove("id");
        reject(unnumbered);
        assert_eq!(f.desk.desktop().0, f.original);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn order_and_other_groups_do_not_obstruct_or_get_reverted_by_removal() {
    for runtime in [Rust, Node] {
        let f = Removal::new(runtime).await;
        let mut raw = pair();
        raw["items"].as_array_mut().unwrap().reverse();
        raw["on"] = json!(false);
        raw["locked"] = json!(true);
        raw["made"] = json!(91);
        raw["future"] = json!({"keep":true});
        raw["items"][0]["home"] = json!({"id":"side","extra":1});
        raw["items"][0]["extra"] = json!(2);
        let copy = json!({"id":"61","plugin":ID,"widget":"timer","extra":3});
        let other = json!({"id":"62","plugin":"@other/clock","widget":"clock"});
        let cards = raw["items"].as_array_mut().unwrap();
        cards.insert(2, copy.clone());
        cards.push(other.clone());
        f.replace(&raw);
        assert_eq!(f.save(&f.desk), Ok(DesktopSave::Saved));
        assert_eq!(f.heard.try_recv(), Ok(DESKTOP.to_owned()));
        raw["items"] = json!([raw["items"][0], copy, other]);
        f.check(&raw);
        assert_eq!(f.save(&f.desk), Ok(Unchanged));
        f.check(&raw);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn a_disk_refresh_is_reported_once_without_writing_a_partial_removal() {
    let f = Removal::new(Node).await;
    let other = Preferences::open(f.home.path().join("settings.json")).0;
    let mut raw = pair();
    raw["items"][1]["settings"]["city"] = json!("Tokyo");
    raw["items"][1]["revision"] = json!(8);
    other.set(DESKTOP, &raw).unwrap();
    assert_eq!(f.desk.desktop().0, f.original);
    assert_eq!(f.save(&f.desk), Ok(Conflict));
    assert_eq!(f.heard.try_recv(), Ok(DESKTOP.to_owned()));
    f.check(&raw);
    assert_eq!(f.save(&f.desk), Ok(Conflict));
    f.check(&raw);
    raw["items"].as_array_mut().unwrap().drain(..2);
    other.set(DESKTOP, &raw).unwrap();
    assert_eq!(f.save(&f.desk), Ok(Unchanged));
    assert_eq!(f.heard.try_recv(), Ok(DESKTOP.to_owned()));
    f.check(&raw);
    f.kernel.close().await;
}

#[tokio::test]
async fn an_unsupported_source_or_replaced_provider_cannot_remove_the_group() {
    for runtime in [Rust, Node] {
        let f = Removal::new(runtime).await;
        let told = Told::default();
        *lock(&told.desktop) = f.original.clone();
        lock(&told.facts).widgets.push(offer(&format!("{ID}#clock")));
        assert_eq!(f.save(&told), Ok(Conflict));
        assert_eq!(told.desktop().0, f.original);
        assert!(told.take().is_empty());
        f.kernel.try_with_installed_providers([ID].into(), || {
            assert_eq!(f.save(&f.desk), Ok(Conflict));
        }).unwrap();
        f.check(&pair());
        let new = install(&f.kernel, f.home.path(), runtime, "2.0").await;
        assert_eq!(new.same_package(&f.owner), Some(false));
        assert_eq!(f.save(&f.desk), Ok(Conflict));
        f.check(&pair());
        assert_eq!(f.desk.set_desktop_widget_from(&f.original, &f.proposed, Some(&new)), Ok(DesktopSave::Saved));
        assert_eq!(f.heard.try_recv(), Ok(DESKTOP.to_owned()));
        f.check(&json!({"on":true,"made":52,"items":[{"id":"30","plugin":ID,"widget":"timer"}]}));
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn invalid_cards_and_a_refused_write_leave_both_copies_intact() {
    let f = Removal::new(Rust).await;
    for (field, value) in [("id", json!("17")), ("revision", json!("bad")), ("click_through", json!(1))] {
        let mut broken = pair();
        broken["items"][1][field] = value;
        f.replace(&broken);
        assert!(f.save(&f.desk).is_err());
        f.check(&broken);
    }
    f.replace(&pair());
    let path = f.home.path().join("settings.json");
    let held = f.home.path().join("held.json");
    fs::rename(&path, &held).unwrap();
    fs::create_dir(&path).unwrap();
    let (kept, trouble) = Preferences::open(path.clone());
    assert!(trouble.is_some());
    fs::remove_dir(&path).unwrap();
    fs::rename(held, &path).unwrap();
    let blocked = Desk::new(kept);
    blocked.ready(f.kernel.clone());
    assert_eq!(blocked.desktop().0, f.original);
    blocked.kept.on_change(|_| panic!("拒写不应发出变更通知"));
    assert!(f.save(&blocked).is_err());
    assert_eq!(blocked.desktop().0, f.original);
    f.check(&pair());
    let damaged = br#"{"desktop":"#;
    fs::write(&path, damaged).unwrap();
    assert!(f.save(&f.desk).is_err());
    assert_eq!(fs::read(path).unwrap(), damaged);
    assert_eq!(f.desk.desktop().0, f.original);
    assert!(f.heard.try_recv().is_err());
    f.kernel.close().await;
}
