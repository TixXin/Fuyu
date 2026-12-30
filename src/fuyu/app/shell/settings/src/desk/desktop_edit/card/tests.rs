mod lifetime;

use std::{fs, sync::{Arc, mpsc}, time::Duration};

use app_kernel::{
    Hears, Kernel, Launch, Launching, News, Options, Patience, Preferences, Runner, Running, SettingsError, Why,
};
use app_shell_core::board::layout::Setting;
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use serde_json::{Value, json};
use tokio::{sync::Notify, time::timeout};

use super::*;
use crate::{Source, tests::{lock, source::{Told, offer}}};
use DesktopSave::Saved as Written;

const ID: &str = "@demo/clock";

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
        let mut replies = Vec::new();
        for message in read_batch(&batch) {
            let (id, body) = match message.unwrap() {
                Inbound::Start(start) => (start.id, raw(&Ready::default())),
                Inbound::Stop { id } => (id, raw(&())),
                _ => continue,
            };
            replies.push(Outbound::Done { id, body: body.unwrap() });
        }
        self.0.answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

struct Fixture {
    home: tempfile::TempDir,
    kernel: Arc<Kernel>,
    running: Arc<Notify>,
    desk: Desk,
    kept: Preferences,
}

impl Fixture {
    fn new() -> Self {
        Self::open(tempfile::tempdir().unwrap())
    }

    fn open(home: tempfile::TempDir) -> Self {
        let running = Arc::new(Notify::new());
        let started = running.clone();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(Host),
            tells: Arc::new(move |news| {
                if matches!(news, News::Status { status: Status::Running, .. }) {
                    started.notify_one();
                }
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        }));
        let kept = Preferences::open(home.path().join("settings.json")).0;
        kept.set(DESKTOP, &json!({
            "on":true, "made":2, "future":7,
            "items":[
                {"id":"1","plugin":ID,"widget":"clock","settings":{"city":"Paris"},"revision":4,
                 "left":16,"top":32,"width":208,"height":144,"home":{"extra":1}},
                {"id":"2","plugin":ID,"widget":"clock","settings":{"city":"Rome"},"revision":1,
                 "left":256,"top":32,"width":208,"height":144,"click_through":true,"extra":2}
            ]
        })).unwrap();
        let desk = Desk::new(kept.clone());
        desk.ready(kernel.clone());
        Self { home, kernel, running, desk, kept }
    }

    async fn install(&self, runtime: &str) -> PluginStates {
        self.install_widget(runtime, "1.0", "clock").await
    }

    async fn install_widget(&self, runtime: &str, version: &str, widget: &str) -> PluginStates {
        let folder = self.home.path().join(runtime);
        fs::create_dir_all(&folder).unwrap();
        let entry = if runtime == "node" { "plugin.mjs" } else { "plugin.wasm" };
        fs::write(folder.join(entry), "").unwrap();
        fs::write(folder.join("plugin.toml"), format!(r#"
id = "{ID}"
version = "{version}"
runtime = "{runtime}"
license = "MIT"
icon = "clock"
title = {{ zh = "时钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
points = [{{ kind = "widget/v2", id = "{widget}", title = {{ zh = "时钟", en = "Clock" }} }}]
"#)).unwrap();
        self.kernel.install(folder, false, Patience::User).await.unwrap();
        timeout(Duration::from_secs(5), self.running.notified()).await.unwrap();
        let states = self.desk.plugin_states().unwrap();
        let owner = installed(&states);
        assert_eq!(owner.runtime.as_str(), runtime);
        assert_eq!(owner.version.as_deref(), Some(version));
        assert_eq!(owner.declares_widget(widget), Some(true));
        states
    }

    async fn without_clock(&self, runtime: &str) -> PluginStates {
        let states = self.install_widget(runtime, "2.0", "timer").await;
        assert_eq!(installed(&states).declares_widget("clock"), Some(false));
        states
    }

    fn reject_recovery(&self, before: &Saved, owners: &PluginStates) {
        for draft in [switch(before, "2"), remove(before, "2")] {
            assert_eq!(self.desk.set_desktop_card_from(before, &draft, "2", owners), Ok(Conflict));
        }
    }

    fn watch_writes(&self) -> mpsc::Receiver<Result<(), SettingsError>> {
        let kernel = self.kernel.clone();
        let (send, heard) = mpsc::channel();
        self.kept.on_change(move |part| {
            assert_eq!(part, DESKTOP);
            send.send(kernel.try_with_installed_providers([ID].into(), || ())).unwrap();
        });
        heard
    }

    fn stored(&self) -> Value {
        let kept = Preferences::open(self.home.path().join("settings.json")).0;
        kept.get(DESKTOP).unwrap().unwrap()
    }
}

fn installed(states: &PluginStates) -> &PluginState {
    let PluginRecord::Installed(owner) = &states[ID] else { panic!() };
    owner
}

fn configure(before: &Saved) -> Saved {
    let mut next = before.clone();
    let card = &mut next.cards.items[0];
    card.settings.insert("city".into(), Setting::Text("Oslo".into()));
    card.revision += 1;
    next
}

fn switch(before: &Saved, id: &str) -> Saved {
    let mut next = before.clone();
    assert!(next.cards.set_click_through(id, !before.cards.get(id).unwrap().click_through));
    next
}

fn remove(before: &Saved, id: &str) -> Saved {
    let mut next = before.clone();
    next.cards.remove(id).unwrap();
    next
}

#[tokio::test]
async fn independent_changes_keep_both_drags_order_and_unknown_fields_under_the_install_lock() {
    for runtime in ["rust", "node"] {
        let f = Fixture::new();
        let owners = f.install(runtime).await;
        let before = f.desk.desktop().0;
        let mut disk = f.stored();
        disk["locked"] = json!(true);
        disk["items"][0]["left"] = json!(48);
        disk["items"][1]["top"] = json!(96);
        disk["items"].as_array_mut().unwrap().reverse();
        f.kept.set(DESKTOP, &disk).unwrap();
        let heard = f.watch_writes();
        for draft in [configure(&before), switch(&before, "1")] {
            let save = || f.desk.set_desktop_card_from(&before, &draft, "1", &owners);
            assert_eq!(save(), Ok(Written));
            assert_eq!(save(), Ok(Unchanged));
            assert_eq!(heard.try_recv(), Ok(Err(SettingsError::Busy)));
            assert!(heard.try_recv().is_err());
        }
        disk["items"][1]["settings"]["city"] = json!("Oslo");
        disk["items"][1]["revision"] = json!(5);
        disk["items"][1]["click_through"] = json!(true);
        assert_eq!(f.stored(), disk);
        assert_eq!(f.kernel.try_with_installed_providers([ID].into(), || ()), Ok(()));
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn a_busy_gate_or_same_version_reinstall_rejects_every_old_intent() {
    for runtime in ["rust", "node"] {
        let f = Fixture::new();
        let owners = f.install(runtime).await;
        let before = f.desk.desktop().0;
        let disk = f.stored();
        let reject = || {
            for draft in [configure(&before), switch(&before, "1"), remove(&before, "1")] {
                assert_eq!(f.desk.set_desktop_card_from(&before, &draft, "1", &owners), Ok(Conflict));
            }
            assert_eq!(f.desk.set_desktop_card_from(&before, &switch(&before, "2"), "2", &owners), Ok(Conflict));
            assert_eq!(f.stored(), disk);
        };
        f.kernel.try_with_installed_providers([ID].into(), reject).unwrap();
        let again = f.install(runtime).await;
        reject();
        assert_eq!(f.desk.set_desktop_card_from(&before, &configure(&before), "1", &again), Ok(Written));
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn removing_one_copy_checks_the_whole_card_but_keeps_a_moved_sibling() {
    let f = Fixture::new();
    let owners = f.install("node").await;
    let before = f.desk.desktop().0;
    let proposed = remove(&before, "1");
    let save = || f.desk.set_desktop_card_from(&before, &proposed, "1", &owners);
    let mut disk = f.stored();
    disk["items"][0]["left"] = json!(64);
    f.kept.set(DESKTOP, &disk).unwrap();
    assert_eq!(save(), Ok(Conflict));
    assert_eq!(f.stored(), disk);
    disk["items"][0]["left"] = json!(16);
    disk["items"][1]["top"] = json!(128);
    f.kept.set(DESKTOP, &disk).unwrap();
    let PluginRecord::Installed(owner) = &owners[ID] else { panic!() };
    for draft in [&proposed, &configure(&before)] {
        assert_eq!(f.desk.set_desktop_widget_from(&before, draft, Some(owner)), Ok(Conflict));
    }
    assert_eq!(save(), Ok(Written));
    assert_eq!(save(), Ok(Unchanged));
    disk["items"].as_array_mut().unwrap().remove(0);
    assert_eq!(f.stored(), disk);
    f.kernel.close().await;
}

#[tokio::test]
async fn a_changed_city_or_revision_and_an_unstored_number_are_not_the_original() {
    let f = Fixture::new();
    let owners = f.install("rust").await;
    let before = f.desk.desktop().0;
    let disk = f.stored();
    for (field, value) in [
        ("settings", json!({"city":"Tokyo"})), ("revision", json!(5)), ("widget", json!("other")),
    ] {
        let mut changed = disk.clone();
        changed["items"][0][field] = value;
        f.kept.set(DESKTOP, &changed).unwrap();
        for draft in [configure(&before), remove(&before, "1")] {
            assert_eq!(f.desk.set_desktop_card_from(&before, &draft, "1", &owners), Ok(Conflict));
        }
        assert_eq!(f.stored(), changed);
    }
    let mut raw = disk;
    raw["made"] = json!(1);
    raw["items"][1].as_object_mut().unwrap().remove("id");
    f.kept.set(DESKTOP, &raw).unwrap();
    assert_eq!(f.desk.desktop().0, before);
    let restore = switch(&before, "2");
    assert_eq!(f.desk.set_desktop_card_from(&before, &restore, "2", &owners), Ok(Conflict));
    assert_eq!(f.stored(), raw);
    raw["items"][1]["click_through"] = json!("bad");
    f.kept.set(DESKTOP, &raw).unwrap();
    assert!(f.desk.set_desktop_card_from(&before, &restore, "2", &owners).is_err());
    assert_eq!(f.stored(), raw);
    f.kernel.close().await;
}

#[tokio::test]
async fn no_fallback_and_no_extra_changes_in_a_single_card_save() {
    let f = Fixture::new();
    let owners = f.install("rust").await;
    let before = f.desk.desktop().0;
    let disk = f.stored();
    let next = configure(&before);
    let told = Told::default();
    lock(&told.facts).widgets.push(offer("@demo/clock#clock"));
    *lock(&told.desktop) = before.clone();
    assert!(told.set_desktop_card_from(&before, &next, "1", &owners).is_err());
    assert!(told.take().is_empty());
    assert_eq!(told.desktop().0, before);
    let reject = |draft: &Saved| {
        assert_eq!(f.desk.set_desktop_card_from(&before, draft, "1", &owners), Ok(Conflict));
    };
    reject(&switch(&next, "1"));
    reject(&switch(&next, "2"));
    reject(&switch(&before, "2"));
    reject(&remove(&remove(&before, "1"), "2"));
    for change in [
        (|s: &mut Saved| s.cards.items.reverse()) as fn(&mut Saved),
        |s| s.settings.on = false,
        |s| s.settings.locked = true,
        |s| s.cards.made += 1,
        |s| s.cards.items[1].frame.left += 16.0,
        |s| s.cards.items[0].home.id = "other".into(),
        |s| s.cards.items[0].plugin = "@another/clock".into(),
        |s| s.cards.items[0].id = "3".into(),
        |s| s.cards.items[0].revision = 4,
        |s| s.cards.items[0].revision = 6,
    ] {
        let mut mixed = next.clone();
        change(&mut mixed);
        reject(&mixed);
    }
    assert_eq!(f.stored(), disk);
    f.kernel.close().await;
}

#[tokio::test]
async fn only_recovery_survives_disable_or_confirmed_absence_and_neither_can_cross_a_reinstall() {
    let f = Fixture::new();
    let before = f.desk.desktop().0;
    let absent = f.kernel.plugin_states();
    let restore = switch(&before, "2");
    let remove_one = remove(&before, "1");
    let recover = |owners| f.desk.set_desktop_card_from(&before, &restore, "2", owners);
    let clear = |owners| f.desk.set_desktop_card_from(&before, &remove_one, "1", owners);
    let unknown = [(ID.to_owned(), PluginRecord::Unknown)].into();
    assert_eq!(recover(&unknown), Ok(Conflict));
    assert_eq!(clear(&unknown), Ok(Conflict));
    let live = f.install("node").await;
    assert_eq!(recover(&absent), Ok(Conflict));
    assert_eq!(clear(&absent), Ok(Conflict));
    f.kernel.turn_off(ID, Why::User).await.unwrap();
    let off = f.kernel.plugin_states();
    assert_eq!(clear(&live), Ok(Conflict));
    assert_eq!(recover(&live), Ok(Written));
    assert_eq!(clear(&off), Ok(Written));
    f.kept.set(DESKTOP, &before).unwrap();
    for draft in [configure(&before), switch(&before, "1")] {
        for owners in [&live, &off] {
            assert_eq!(f.desk.set_desktop_card_from(&before, &draft, "1", owners), Ok(Conflict));
        }
    }
    f.kernel.uninstall(ID, true).await.unwrap();
    assert_eq!(recover(&off), Ok(Conflict));
    let missing = f.kernel.plugin_states();
    for draft in [configure(&before), switch(&before, "1")] {
        assert_eq!(f.desk.set_desktop_card_from(&before, &draft, "1", &missing), Ok(Conflict));
    }
    assert_eq!(recover(&missing), Ok(Written));
    assert_eq!(clear(&missing), Ok(Written));
    assert_eq!(f.desk.desktop().0, remove(&restore, "1"));
    f.kernel.close().await;
}

#[tokio::test]
async fn a_withdrawn_widget_can_restore_clicks_then_remove_just_that_copy_once() {
    for runtime in ["rust", "node"] {
        let f = Fixture::new();
        let old = f.install(runtime).await;
        let original = f.desk.desktop().0;
        let owners = f.without_clock(runtime).await;
        assert_eq!(installed(&old).declares_widget("clock"), Some(true));
        assert_eq!(installed(&old).same_package(installed(&owners)), Some(false));
        let (before, trouble) = f.desk.desktop();
        assert_eq!(trouble, None);
        assert_eq!(before, original);

        let mut disk = f.stored();
        disk["items"][0]["left"] = json!(80);
        disk["items"][0]["home"]["extra"] = json!({"screen": 3});
        disk["items"].as_array_mut().unwrap().reverse();
        f.kept.set(DESKTOP, &disk).unwrap();
        let heard = f.watch_writes();
        let restored = switch(&before, "2");
        let restore = || f.desk.set_desktop_card_from(&before, &restored, "2", &owners);
        assert_eq!(restore(), Ok(Written));
        assert_eq!(restore(), Ok(Unchanged));
        assert_eq!(heard.try_recv(), Ok(Err(SettingsError::Busy)));
        assert!(heard.try_recv().is_err());
        disk["items"][0].as_object_mut().unwrap().remove("click_through");
        assert_eq!(f.stored(), disk);

        let removed = remove(&restored, "2");
        let clear = || f.desk.set_desktop_card_from(&restored, &removed, "2", &owners);
        assert_eq!(clear(), Ok(Written));
        assert_eq!(clear(), Ok(Unchanged));
        assert_eq!(heard.try_recv(), Ok(Err(SettingsError::Busy)));
        assert!(heard.try_recv().is_err());
        disk["items"].as_array_mut().unwrap().remove(0);
        assert_eq!(f.stored(), disk);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn recovery_cannot_follow_a_change_of_declaration_package_or_runtime() {
    for (runtime, other) in [("rust", "node"), ("node", "rust")] {
        let f = Fixture::new();
        let absent = f.kernel.plugin_states();
        let old = f.install(runtime).await;
        let owners = f.without_clock(runtime).await;
        let before = f.desk.desktop().0;
        let disk = f.stored();
        let heard = f.watch_writes();
        f.reject_recovery(&before, &old);
        f.reject_recovery(&before, &absent);
        f.kernel.try_with_installed_providers([ID].into(), || {
            f.reject_recovery(&before, &owners);
        }).unwrap();

        let again = f.without_clock(runtime).await;
        assert_eq!(installed(&again).since, installed(&owners).since);
        assert_eq!(installed(&again).same_package(installed(&owners)), Some(false));
        f.reject_recovery(&before, &owners);
        let swapped = f.without_clock(other).await;
        f.reject_recovery(&before, &again);
        f.install_widget(other, "2.0", "clock").await;
        f.reject_recovery(&before, &swapped);
        let withdrawn = f.without_clock(other).await;
        f.kernel.uninstall(ID, true).await.unwrap();
        f.reject_recovery(&before, &withdrawn);
        f.without_clock(other).await;
        f.reject_recovery(&before, &withdrawn);
        assert!(heard.try_recv().is_err());
        assert_eq!(f.stored(), disk);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn withdrawn_cards_reject_updates_and_incomplete_or_changed_installation_details() {
    let f = Fixture::new();
    let owners = f.without_clock("rust").await;
    let before = f.desk.desktop().0;
    let disk = f.stored();
    let heard = f.watch_writes();
    for change in [
        (|owner: &mut PluginState| owner.update_pending = true) as fn(&mut PluginState),
        |owner| owner.status = Some(Status::Updating),
        |owner| owner.status = None,
        |owner| owner.version = None,
        |owner| owner.version = Some("1.0".into()),
        |owner| owner.since += 1,
        |owner| owner.runtime = PluginRuntime::Node,
    ] {
        let mut stale = owners.clone();
        let Some(PluginRecord::Installed(owner)) = stale.get_mut(ID) else { panic!() };
        change(owner);
        f.reject_recovery(&before, &stale);
    }
    assert!(heard.try_recv().is_err());
    assert_eq!(f.stored(), disk);
    f.kernel.close().await;
}

#[tokio::test]
async fn a_missing_install_time_or_mismatched_manifest_cannot_prove_withdrawal() {
    for missing_time in [true, false] {
        let original = Fixture::new();
        original.without_clock("node").await;
        original.kernel.close().await;
        let path = original.home.path().join("engine/roster.json");
        let mut roster: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let entry = &mut roster["plugins"][ID];
        if missing_time {
            entry.as_object_mut().unwrap().remove("since");
        } else {
            entry["version"] = json!("3.0");
        }
        fs::write(path, serde_json::to_vec(&roster).unwrap()).unwrap();
        let f = Fixture::open(original.home);
        let before = f.desk.desktop().0;
        let disk = f.stored();
        let heard = f.watch_writes();
        let cold = f.desk.plugin_states().unwrap();
        assert_eq!(installed(&cold).declares_widget("clock"), None);
        assert_eq!(f.kernel.try_with_installed_providers([ID].into(), || ()), Err(SettingsError::Unavailable));
        f.reject_recovery(&before, &cold);
        f.kernel.start(app_kernel::Which::Nothing).await;
        assert_eq!(f.kernel.try_with_installed_providers([ID].into(), || ()), Ok(()));
        let owners = f.desk.plugin_states().unwrap();
        let owner = installed(&owners);
        if missing_time {
            assert_eq!(owner.since, 0);
            assert_eq!(owner.declares_widget("clock"), Some(false));
        } else {
            assert_eq!(owner.declares_widget("clock"), None);
        }
        f.reject_recovery(&before, &owners);
        assert!(heard.try_recv().is_err());
        assert_eq!(f.stored(), disk);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn withdrawal_does_not_authorize_configuration_enabling_click_through_or_extra_edits() {
    for runtime in ["rust", "node"] {
        let f = Fixture::new();
        let owners = f.without_clock(runtime).await;
        let before = f.desk.desktop().0;
        let disk = f.stored();
        let heard = f.watch_writes();
        let restored = switch(&before, "2");
        let mut reordered = restored.clone();
        reordered.cards.items.reverse();
        let removed = remove(&before, "2");
        for (id, draft) in [
            ("1", configure(&before)),
            ("1", switch(&before, "1")),
            ("2", switch(&restored, "1")),
            ("2", configure(&restored)),
            ("2", reordered),
            ("2", switch(&removed, "1")),
            ("2", remove(&removed, "1")),
        ] {
            assert_eq!(f.desk.set_desktop_card_from(&before, &draft, id, &owners), Ok(Conflict));
        }
        assert!(heard.try_recv().is_err());
        assert_eq!(f.stored(), disk);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn recovery_rechecks_the_stored_copy_and_never_numbers_a_sibling_on_removal() {
    for runtime in ["rust", "node"] {
        let f = Fixture::new();
        let owners = f.without_clock(runtime).await;
        let before = f.desk.desktop().0;
        let disk = f.stored();
        let heard = f.watch_writes();
        let replace = |raw: &Value| {
            f.kept.set(DESKTOP, raw).unwrap();
            assert_eq!(heard.try_recv(), Ok(Ok(())));
        };
        let remove_one = remove(&before, "2");
        let clear = || f.desk.set_desktop_card_from(&before, &remove_one, "2", &owners);
        let reject_removal = |raw: &Value| {
            replace(raw);
            assert_eq!(clear(), Ok(Conflict));
            assert!(heard.try_recv().is_err());
            assert_eq!(&f.stored(), raw);
        };

        let mut changed = disk.clone();
        changed["items"][1]["settings"]["city"] = json!("Tokyo");
        replace(&changed);
        f.reject_recovery(&before, &owners);
        assert!(heard.try_recv().is_err());
        assert_eq!(f.stored(), changed);
        changed["items"][1]["revision"] = json!(2);
        reject_removal(&changed);

        let mut moved = disk.clone();
        moved["items"][1]["top"] = json!(80);
        reject_removal(&moved);

        let mut sibling = disk.clone();
        sibling["items"][0].as_object_mut().unwrap().remove("id");
        reject_removal(&sibling);

        let mut unnumbered = disk.clone();
        unnumbered["made"] = json!(1);
        unnumbered["items"][1].as_object_mut().unwrap().remove("id");
        replace(&unnumbered);
        assert_eq!(f.desk.desktop().0, before);
        f.reject_recovery(&before, &owners);
        assert!(heard.try_recv().is_err());
        assert_eq!(f.stored(), unnumbered);

        let mut broken = disk;
        broken["items"][1]["click_through"] = json!("bad");
        replace(&broken);
        assert!(clear().is_err());
        assert!(heard.try_recv().is_err());
        assert_eq!(f.stored(), broken);
        f.kernel.close().await;
    }
}
