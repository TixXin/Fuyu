use std::{fs, path::Path, sync::{Arc, mpsc}};

use app_kernel::{Hears, Launch, Launching, Options, Patience, PluginRecord, PluginStates, Preferences, Runner};
use fuyu_api::PluginRuntime::{self, Node, Rust};
use serde_json::json;

use super::*;
use crate::{Source, tests::{lock, source::{Told, offer}}};
use DesktopSave::{Conflict, Saved as Written};

const A: &str = "@north/weather";
const B: &str = "@south/weather";

fn pair() -> Value {
    json!({
        "on":true, "made":410, "future":{"color":3},
        "items":[
            {"id":"41","plugin":A,"widget":"clock","settings":{"city":"Paris"},"revision":4,
             "home":{"id":"main","key":"0,0:1920x1080","future":2},
             "left":16,"top":32,"width":208,"height":144},
            {"id":"410","plugin":B,"widget":"clock","settings":{"city":"Rome"},"revision":1,
             "left":256,"top":32,"width":208,"height":144,"future":"keep"}
        ]
    })
}

fn saved(raw: &Value) -> Saved {
    serde_json::from_value::<Saved>(raw.clone()).unwrap().cleaned()
}

fn proposal(before: &Saved) -> Saved {
    let mut next = before.clone();
    let card = &mut next.cards.items[0];
    card.home.id = "side".into();
    card.home.key = "1920,0:1920x1080".into();
    card.frame = card.frame.at(416.0, 208.0);
    next.cards.items[1].frame.width = 320.0;
    next.cards.items[1].frame.height = 240.0;
    next
}

fn resize(raw: &mut Value) {
    let card = raw["items"].as_array_mut().unwrap().iter_mut().find(|card| card["id"] == "410").unwrap();
    card["width"] = json!(320.0);
    card["height"] = json!(240.0);
}

struct Idle;

impl Runner for Idle {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("保存布局不应启动插件")
    }
}

async fn install(kernel: &Kernel, home: &Path, id: &str, runtime: PluginRuntime) {
    let folder = home.join("fixtures").join(id);
    fs::create_dir_all(&folder).unwrap();
    let entry = if runtime == Node { "plugin.mjs" } else { "plugin.wasm" };
    fs::write(folder.join(entry), "").unwrap();
    fs::write(folder.join("plugin.toml"), format!(r#"
id = "{id}"
runtime = "{}"
version = "1.0"
license = "MIT"
icon = "clock"
title = {{ zh = "时钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
points = [{{ kind = "widget/v2", id = "clock", title = {{ zh = "时钟", en = "Clock" }} }}]
"#, runtime.as_str())).unwrap();
    kernel.install_off(folder, false, Patience::User).await.unwrap();
}

struct Fixture {
    home: tempfile::TempDir,
    desk: Desk,
    kernel: Arc<Kernel>,
    owners: PluginStates,
}

impl Fixture {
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
        for id in [A, B] {
            install(&kernel, home.path(), id, runtime).await;
        }
        let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
        desk.kept.set(DESKTOP, &pair()).unwrap();
        desk.ready(kernel.clone());
        let owners = kernel.plugin_states();
        Self { home, desk, kernel, owners }
    }

    fn save(&self, before: &Saved, proposed: &Saved) -> (DesktopSave, BTreeSet<String>) {
        let source: &dyn Source = &self.desk;
        source.set_desktop_moves_checked(before, proposed, &|active, id, put| {
            assert!(std::ptr::eq(active, self.kernel.as_ref()));
            let plugin = before.cards.get(id).unwrap().plugin.as_str();
            let PluginRecord::Installed(first) = &self.owners[plugin] else { panic!() };
            active.try_with_installed_providers([plugin].into(), || {
                let PluginRecord::Installed(last) = &active.plugin_states()[plugin] else { panic!() };
                first.same_package(last) == Some(true) && first.runtime == last.runtime
                    && first.since == last.since && put()
            }).unwrap_or(false)
        }).unwrap()
    }

    fn reopen(&self) -> Preferences {
        Preferences::open(self.home.path().join("settings.json")).0
    }

    fn writes(&self) -> mpsc::Receiver<()> {
        let (send, heard) = mpsc::channel();
        let kernel = self.kernel.clone();
        self.desk.kept.on_change(move |part| {
            assert_eq!(part, DESKTOP);
            assert_eq!(kernel.try_with_installed_providers([B].into(), || ()), Ok(()));
            send.send(()).unwrap();
        });
        heard
    }

    fn check(&self, expected: &Value, heard: &mpsc::Receiver<()>, count: usize) {
        assert_eq!(heard.try_iter().count(), count);
        assert_eq!(self.desk.desktop(), (saved(expected), None));
        assert_eq!(self.desk.kept.get::<Value>(DESKTOP).unwrap().as_ref(), Some(expected));
        let again = self.reopen();
        assert_eq!(again.get::<Value>(DESKTOP).unwrap().as_ref(), Some(expected));
        assert_eq!(Desk::new(again).desktop(), (saved(expected), None));
    }
}

#[tokio::test]
async fn a_replaced_or_busy_first_package_preserves_the_second_move_and_other_edits_in_one_write() {
    for runtime in [Rust, Node] {
        for busy in [false, true] {
            let f = Fixture::new(runtime).await;
            let before = f.desk.desktop().0;
            assert_eq!(before, saved(&pair()));
            let mut proposed = proposal(&before);
            proposed.cards.items[0].click_through = true;
            let mut disk = pair();
            disk["items"][0]["settings"]["city"] = json!("Oslo");
            disk["items"][0]["revision"] = json!(5);
            disk["items"][1]["settings"]["city"] = json!("Tokyo");
            disk["items"][1]["revision"] = json!(2);
            disk["items"].as_array_mut().unwrap().reverse();
            f.reopen().set(DESKTOP, &disk).unwrap();
            assert_eq!(f.desk.desktop(), (before.clone(), None));
            let heard = f.writes();
            let result = if busy {
                f.kernel.try_with_installed_providers([A].into(), || f.save(&before, &proposed)).unwrap()
            } else {
                install(&f.kernel, f.home.path(), A, runtime).await;
                let PluginRecord::Installed(first) = &f.owners[A] else { panic!() };
                let PluginRecord::Installed(last) = &f.kernel.plugin_states()[A] else { panic!() };
                assert_eq!(first.version, last.version);
                assert_eq!(first.same_package(last), Some(false));
                f.save(&before, &proposed)
            };
            assert_eq!(result, (Written, ["410".into()].into()));
            disk["items"][1]["click_through"] = json!(true);
            resize(&mut disk);
            f.check(&disk, &heard, 1);
            f.kernel.close().await;
        }
    }
}

#[tokio::test]
async fn checking_the_latest_raw_numbers_and_frames_keeps_the_unambiguous_sibling() {
    for runtime in [Rust, Node] {
        let f = Fixture::new(runtime).await;
        let before = saved(&pair());
        let proposed = proposal(&before);
        let heard = f.writes();
        let edits: [fn(&mut Value); 9] = [
            |raw| {
                let duplicate = raw["items"][0].clone();
                raw["items"].as_array_mut().unwrap().push(duplicate);
            },
            |raw| { raw["items"].as_array_mut().unwrap().remove(0); },
            |raw| { raw["items"][0].as_object_mut().unwrap().remove("id"); },
            |raw| raw["items"][0]["id"] = json!(""),
            |raw| raw["items"][0]["widget"] = json!("calendar"),
            |raw| raw["items"][0]["settings"]["city"] = json!("Tokyo"),
            |raw| raw["items"][0]["home"]["key"] = json!("changed"),
            |raw| raw["items"][0]["left"] = json!(448),
            |raw| raw["items"][0]["width"] = json!(209),
        ];
        for change in edits {
            let mut disk = pair();
            change(&mut disk);
            f.desk.kept.set(DESKTOP, &disk).unwrap();
            assert_eq!(heard.try_iter().count(), 1);
            assert_eq!(f.save(&before, &proposed), (Written, ["410".into()].into()));
            resize(&mut disk);
            f.check(&disk, &heard, 1);
        }
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn a_new_lock_rejects_geometry_only_and_a_new_configuration_can_still_move() {
    for runtime in [Rust, Node] {
        let f = Fixture::new(runtime).await;
        let before = f.desk.desktop().0;
        let mut proposed = proposal(&before);
        let mut disk = pair();
        disk["locked"] = json!(true);
        f.desk.kept.set(DESKTOP, &disk).unwrap();
        let heard = f.writes();
        assert_eq!(f.save(&before, &proposed), (Conflict, BTreeSet::new()));
        f.check(&disk, &heard, 0);
        proposed.settings.on = false;
        assert_eq!(f.save(&before, &proposed), (Written, BTreeSet::new()));
        disk["on"] = json!(false);
        f.check(&disk, &heard, 1);
        disk["locked"] = json!(false);
        disk["items"][0]["settings"]["city"] = json!("Lima");
        disk["items"][0]["revision"] = json!(5);
        f.desk.kept.set(DESKTOP, &disk).unwrap();
        assert_eq!(heard.try_iter().count(), 1);
        assert_eq!(f.save(&before, &proposed), (Written, ["41".into(), "410".into()].into()));
        disk["items"][0]["home"]["id"] = json!("side");
        disk["items"][0]["home"]["key"] = json!("1920,0:1920x1080");
        disk["items"][0]["left"] = json!(416.0);
        disk["items"][0]["top"] = json!(208.0);
        resize(&mut disk);
        f.check(&disk, &heard, 1);
        f.kernel.close().await;
    }
}

#[test]
fn a_source_with_only_unchecked_layout_support_cannot_save_a_guarded_move() {
    let source = Told::default();
    lock(&source.facts).widgets.push(offer("@north/weather#clock"));
    let before = saved(&pair());
    *lock(&source.desktop) = before.clone();
    let proposed = proposal(&before);
    assert!(source.set_desktop_moves_checked(&before, &proposed, &|_, _, _| panic!()).is_err());
    assert!(source.take().is_empty());
    assert_eq!(source.desktop(), (before.clone(), None));
    assert_eq!(source.set_desktop_from(&before, &proposed), Ok(Written));
}
