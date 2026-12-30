use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    time::Duration,
};

use fuyu_api::PluginRuntime::{self, Node, Rust};
use tokio::sync::Notify;

use crate::{
    Hears, Kernel, Launch, Launching, News, Options, Patience, PluginRecord, PluginState,
    PluginStates, Refusal, Runner, Status, Which, Why,
};

const ID: &str = "@one/same";
const OTHER: &str = "@two/same";

#[derive(Default)]
struct Host {
    node: AtomicBool,
    probes: AtomicUsize,
    launches: AtomicUsize,
    idle: Notify,
    trial: Option<(Notify, Notify)>,
}

impl Runner for Host {
    fn available(&self, runtime: PluginRuntime) -> bool {
        self.probes.fetch_add(1, SeqCst);
        runtime == Rust || self.node.load(SeqCst)
    }

    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        self.launches.fetch_add(1, SeqCst);
        Box::pin(async move {
            if let Some((entered, finish)) = &self.trial {
                entered.notify_one();
                finish.notified().await;
            }
            Err(Refusal::Suspended("stopped repeatedly".into()))
        })
    }
}

fn open(home: &Path, host: &Arc<Host>) -> Kernel {
    let hear = Arc::clone(host);
    Kernel::new(Options {
        home: home.to_owned(),
        runner: host.clone(),
        tells: Arc::new(move |news| {
            if matches!(news, News::Status { status: Status::Idle, .. }) {
                hear.idle.notify_one();
            }
        }),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: tokio::runtime::Handle::current(),
    })
}

fn package(home: &Path, id: &str, runtime: PluginRuntime, version: &str, widget: &str) -> PathBuf {
    let folder = home.join("fixtures").join(id).join(runtime.as_str()).join(version);
    fs::create_dir_all(&folder).unwrap();
    let entry = if runtime == Node { "plugin.mjs" } else { "plugin.wasm" };
    fs::write(folder.join(entry), "").unwrap();
    let manifest = format!(r#"
id = "{id}"
runtime = "{}"
version = "{version}"
license = "MIT"
icon = "box"
title = {{ zh = "示例", en = "Example" }}
summary = {{ zh = "", en = "" }}
start_if = "setting:place"
settings = [{{ key = "place", kind = "folder", title = {{ zh = "位置", en = "Location" }}, default = "" }}]
points = [{{ kind = "widget/v2", id = "{widget}", title = {{ zh = "组件", en = "Widget" }} }}]
"#, runtime.as_str());
    fs::write(folder.join("plugin.toml"), manifest).unwrap();
    folder
}

fn installed<'a>(states: &'a PluginStates, id: &str) -> &'a PluginState {
    let Some(PluginRecord::Installed(state)) = states.get(id) else {
        panic!("expected an installation for {id}");
    };
    state
}

#[tokio::test]
async fn unread_roster_entry_missing_manifest_and_absence_are_different() {
    let home = tempfile::tempdir().unwrap();
    let host = Arc::new(Host::default());
    fs::write(home.path().join("roster.json"), r#"{"plugins":{
        "@one/same":{"version":"1.0","folder":"absent","runtime":"node","off":"user","since":42},
        "@two/same":{"version":"1.0","folder":"other","runtime":"unknown"},
        "@one/odd":{"version":"invalid","folder":"odd","off":"user"}
    }}"#).unwrap();
    let kernel = open(home.path(), &host);
    let before = kernel.plugin_states();
    let one = installed(&before, ID);
    assert_eq!(one.status, None);
    assert_eq!(one.off, Some(Why::User));
    assert_eq!(one.since, 42);
    assert_eq!(one.runtime, Node);
    assert_eq!(one.declares_widget("clock"), None);
    assert!(matches!(before.get(OTHER), Some(PluginRecord::Unknown)));
    assert_eq!(kernel.with_desktop_widget(ID, "clock", Some(one), true, || ()).await, None);
    assert_eq!(kernel.with_unreadable_plugin(ID, one, || ()), Some(()));
    assert_eq!(kernel.with_unreadable_plugin(OTHER, one, || ()), None);
    for id in [ID, OTHER] {
        assert_eq!(kernel.with_desktop_widget(id, "clock", None, true, || ()).await, None);
    }
    let odd = installed(&before, "@one/odd");
    assert_eq!(odd.version, None);
    assert_eq!(odd.off, Some(Why::User));
    assert_eq!(odd.runtime, Rust);
    assert!(!before.contains_key("@three/same"));
    assert!(!before.contains_key("same"));

    kernel.start(Which::All).await;
    let after = kernel.plugin_states();
    let broken = installed(&after, ID);
    assert!(!broken.saved_on());
    assert!(!broken.runtime_blocked);
    assert_eq!(broken.status, Some(Status::Broken { why: String::new() }));
    assert_eq!(broken.same_package(one), None);
    assert_eq!(broken.declares_widget("clock"), None);
    assert_eq!(host.probes.load(SeqCst), 0);
    kernel.close().await;
}

#[tokio::test]
async fn runtime_recovery_is_not_a_retry_and_snapshots_never_probe_the_host() {
    let home = tempfile::tempdir().unwrap();
    let host = Arc::new(Host::default());
    let kernel = open(home.path(), &host);
    assert!(kernel.plugin_states().is_empty());
    for (id, runtime) in [(ID, Node), (OTHER, Rust)] {
        let folder = package(home.path(), id, runtime, "1.0", "clock");
        kernel.install(folder, false, Patience::User).await.unwrap();
    }
    let probes = host.probes.load(SeqCst);
    let before = kernel.plugin_states();
    let rust = installed(&before, OTHER);
    assert_eq!(rust.runtime, Rust);
    assert_eq!(rust.status, Some(Status::NotNeeded));
    assert!(rust.saved_on() && !rust.paused && !rust.runtime_blocked);
    host.node.store(true, SeqCst);
    let recovered = kernel.plugin_states();
    for states in [&before, &recovered] {
        let node = installed(states, ID);
        assert_eq!(node.runtime, Node);
        assert!(node.saved_on() && !node.paused && node.runtime_blocked);
        assert_eq!(node.status, Some(Status::Broken { why: Status::NODE_UNAVAILABLE.into() }));
        assert_eq!(node.declares_widget("clock"), Some(true));
        assert_eq!(node.same_package(rust), Some(false));
    }
    assert_eq!(host.probes.load(SeqCst), probes);
    assert_eq!(host.launches.load(SeqCst), 0);

    kernel.turn_off(ID, Why::User).await.unwrap();
    let disabled = kernel.plugin_states();
    let off = installed(&disabled, ID);
    assert!(!off.saved_on() && off.runtime_blocked);
    assert_eq!(off.status, Some(Status::Off { why: Some(Why::User) }));

    kernel.turn_on(ID).await.unwrap();
    let retried = kernel.plugin_states();
    let node = installed(&retried, ID);
    assert_eq!(node.same_package(installed(&before, ID)), Some(true));
    assert!(node.saved_on() && !node.runtime_blocked);
    assert_eq!(node.status, Some(Status::NotNeeded));
    assert!(installed(&before, ID).runtime_blocked);
    kernel.close().await;
}

#[tokio::test]
async fn a_pause_does_not_change_the_saved_switch_and_off_keeps_its_cause() {
    let home = tempfile::tempdir().unwrap();
    let kernel = open(home.path(), &Arc::default());
    let folder = package(home.path(), ID, Rust, "1.0", "clock");
    kernel.install(folder, false, Patience::User).await.unwrap();
    kernel.begin_hunt().await.unwrap();
    let paused = kernel.plugin_states();
    let state = installed(&paused, ID);
    assert!(state.paused && state.saved_on());
    assert_eq!(state.status, Some(Status::Off { why: Some(Why::Paused) }));
    assert_eq!(state.declares_widget("clock"), Some(true));
    kernel.end_hunt().await.unwrap();

    for (why, cause) in [
        (Why::User, Why::User),
        (Why::Faults { detail: "failed".into() }, Why::Faults { detail: String::new() }),
        (Why::Revoked { detail: "withdrawn".into() }, Why::Revoked { detail: String::new() }),
    ] {
        kernel.turn_off(ID, why).await.unwrap();
        let states = kernel.plugin_states();
        let off = installed(&states, ID);
        assert!(!off.saved_on() && !off.paused);
        assert_eq!(off.off.as_ref(), Some(&cause));
        assert_eq!(off.status, Some(Status::Off { why: Some(cause) }));
        assert_eq!(off.declares_widget("clock"), Some(true));
        if !matches!(off.off, Some(Why::Revoked { .. })) {
            kernel.turn_on(ID).await.unwrap();
        }
    }
    kernel.close().await;
}

#[tokio::test]
async fn replacing_and_reinstalling_the_same_id_never_reuses_the_old_declarations() {
    let home = tempfile::tempdir().unwrap();
    let kernel = open(home.path(), &Arc::default());
    let folder = package(home.path(), ID, Rust, "1.0", "old");
    kernel.install_off(folder.clone(), false, Patience::User).await.unwrap();
    let original = kernel.plugin_states();
    let old = installed(&original, ID);
    let owner = kernel.plugins().remove(0).manifest.unwrap();
    assert_eq!(old.matches_manifest(&owner), Some(true));

    kernel.install(folder, false, Patience::User).await.unwrap();
    let replacement = kernel.plugin_states();
    let same_version = installed(&replacement, ID);
    assert_eq!(same_version.version, old.version);
    assert_eq!(same_version.since, old.since);
    assert_eq!(same_version.same_package(old), Some(false));
    assert_eq!(same_version.matches_manifest(&owner), Some(false));
    assert_eq!(kernel.with_desktop_widget(ID, "old", Some(old), true, || ()).await, None);
    assert_eq!(kernel.with_desktop_widget(ID, "new", Some(same_version), true, || ()).await, None);
    assert_eq!(kernel.with_desktop_widget(ID, "old", Some(same_version), true, || ()).await, Some(()));

    let next = package(home.path(), ID, Node, "2.0", "new");
    kernel.install(next.clone(), false, Patience::User).await.unwrap();
    let updated = kernel.plugin_states();
    let new = installed(&updated, ID);
    assert_eq!(new.runtime, Node);
    assert_eq!(new.version.as_deref(), Some("2.0"));
    assert_eq!(new.since, old.since);
    assert!(!new.update_pending && !new.saved_on());
    assert_eq!(new.declares_widget("old"), Some(false));
    assert_eq!(new.declares_widget("new"), Some(true));
    assert_eq!(old.declares_widget("old"), Some(true));

    kernel.turn_on(ID).await.unwrap();
    assert!(installed(&kernel.plugin_states(), ID).runtime_blocked);
    kernel.uninstall(ID, true).await.unwrap();
    assert!(!kernel.snapshots(ID).is_empty());
    assert!(kernel.plugin_states().is_empty());
    kernel.install_off(next, false, Patience::User).await.unwrap();
    let again = kernel.plugin_states();
    let reinstalled = installed(&again, ID);
    assert_eq!(reinstalled.same_package(new), Some(false));
    assert_eq!(kernel.with_desktop_widget(ID, "new", Some(new), true, || ()).await, None);
    assert_eq!(reinstalled.off, Some(Why::User));
    assert!(!reinstalled.paused && !reinstalled.runtime_blocked);
    kernel.close().await;
}

#[tokio::test]
async fn desktop_saves_exclude_replacement_even_for_an_unclaimed_widget() {
    let home = tempfile::tempdir().unwrap();
    let kernel = open(home.path(), &Arc::default());
    assert_eq!(kernel.with_desktop_widget(ID, "clock", None, false, || ()).await, None);
    let absent = kernel.with_desktop_widget(ID, "clock", None, true, || {
        assert!(kernel.0.changes.try_read().is_err());
        assert!(kernel.0.book.try_lock().is_ok());
    }).await;
    assert_eq!(absent, Some(()));
    let folder = package(home.path(), ID, Node, "1.0", "clock");
    kernel.install(folder, false, Patience::User).await.unwrap();
    let states = kernel.plugin_states();
    let owner = installed(&states, ID);
    assert!(owner.saved_on() && owner.runtime_blocked);
    let unit = crate::lock(&kernel.0.book).units[ID].clone();
    let saved = kernel.with_desktop_widget(ID, "clock", Some(owner), false, || {
        assert!(kernel.0.changes.try_write().is_err());
        assert!(kernel.0.book.try_lock().is_ok());
        assert!(unit.status.try_lock().is_ok());
        let mut next = std::pin::pin!(unit.gate.lock_owned());
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(next.as_mut().poll(&mut cx).is_pending());
    }).await;
    assert_eq!(saved, Some(()));
    let held = kernel.0.changes.try_write().unwrap();
    assert_eq!(kernel.with_desktop_widget(ID, "clock", Some(owner), true, || ()).await, None);
    drop(held);
    kernel.close().await;
}

#[tokio::test]
async fn an_idle_package_keeps_its_identity_and_widgets_during_a_failed_live_update() {
    let home = tempfile::tempdir().unwrap();
    let host = Arc::new(Host {
        trial: Some((Notify::new(), Notify::new())),
        node: AtomicBool::new(true),
        ..Host::default()
    });
    let kernel = open(home.path(), &host);
    let folder = home.path().join("resources");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("plugin.toml"), r#"
id = "@one/same"
version = "1.0"
license = "MIT"
icon = "box"
title = { zh = "示例", en = "Example" }
summary = { zh = "", en = "" }
themes = ["day"]
"#).unwrap();
    kernel.install(folder, false, Patience::User).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), host.idle.notified()).await.unwrap();
    let snapshot = kernel.plugin_states();
    let state = installed(&snapshot, ID);
    assert_eq!(state.runtime, Rust);
    assert_eq!(state.status, Some(Status::Idle));
    assert_eq!(state.declares_widget("clock"), Some(false));
    assert!(state.saved_on() && !state.runtime_blocked);
    assert_eq!(host.launches.load(SeqCst), 0);

    let next = package(home.path(), ID, Node, "2.0", "clock");
    let (entered, finish) = host.trial.as_ref().unwrap();
    let inspect = async {
        entered.notified().await;
        let trial = kernel.plugin_states();
        finish.notify_one();
        trial
    };
    let update = kernel.install(next, false, Patience::User);
    let (result, trial) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(update, inspect)
    }).await.unwrap();
    assert!(result.is_err());
    let during = installed(&trial, ID);
    assert_eq!(during.status, Some(Status::Updating));
    assert!(during.update_pending);
    let after = kernel.plugin_states();
    let restored = installed(&after, ID);
    assert_eq!(restored.status, Some(Status::Idle));
    assert!(!restored.update_pending);
    for current in [during, restored] {
        assert_eq!(current.same_package(state), Some(true));
        assert_eq!(current.version.as_deref(), Some("1.0"));
        assert_eq!(current.runtime, Rust);
        assert_eq!(current.declares_widget("clock"), Some(false));
        assert!(current.saved_on() && !current.runtime_blocked);
    }
    kernel.close().await;
}
