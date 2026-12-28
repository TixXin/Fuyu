use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};

use app_kernel::{
    Hears, Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Status,
    SwitchAction::{Disable, Enable, Retry},
    SwitchError::{Busy, Conflict, NotInstalled, ReadFailed, Unavailable, UserDisabled},
    SwitchOutcome::{Disabled, DisabledCleanupFailed, Enabled, Unchanged},
    SwitchReason, SwitchSnapshot,
    SwitchStart::{NotNeeded, RuntimeBlocked},
    Which,
};
use fuyu_api::PluginRuntime::{self, Node, Rust};

use crate::{
    Desk, Doing, FreshFacts, PluginPatchError, Seller, Shop, Source,
    tests::{lock, source::Told},
};

const FORM: &str = "@one/clock";
const BARE: &str = "@two/clock";

struct Host;

impl Runner for Host {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("未满足启动条件时不能运行插件")
    }
}

#[derive(Default)]
struct Market(AtomicUsize);

impl Seller for Market {
    fn shop(&self) -> Shop {
        Shop::default()
    }

    fn put(&self, _: &str, _: bool) -> Doing {
        unreachable!()
    }

    fn check(&self) -> Doing {
        unreachable!()
    }

    fn update_by_itself(&self, _: bool) -> Result<(), String> {
        unreachable!()
    }

    fn take_betas(&self, _: &str, _: bool) -> Result<(), String> {
        unreachable!()
    }

    fn turned_on(&self) {
        self.0.fetch_add(1, SeqCst);
    }
}

fn open(home: &Path) -> Arc<Kernel> {
    Arc::new(Kernel::new(Options {
        home: home.join("engine"),
        runner: Arc::new(Host),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: tokio::runtime::Handle::current(),
    }))
}

struct Setup {
    home: tempfile::TempDir,
    kernel: Arc<Kernel>,
    desk: Desk,
    market: Arc<Market>,
}

impl Setup {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let kernel = open(home.path());
        let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
        desk.ready(kernel.clone());
        let market = Arc::new(Market::default());
        desk.market_ready(market.clone());
        Self { home, kernel, desk, market }
    }

    async fn install(&self, runtime: PluginRuntime) {
        let (id, code, fields) = match runtime {
            Rust => (FORM, "plugin.wasm", r#"
start_if = "setting:place"
settings = [{ key = "place", kind = "folder", title = { zh = "目录", en = "Folder" }, default = "" }]
"#),
            Node => (BARE, "plugin.mjs", ""),
        };
        let folder = self.home.path().join(runtime.as_str());
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(code), b"unused").unwrap();
        let manifest = format!(r#"
id = "{id}"
runtime = "{}"
version = "1.0.0"
license = "MIT"
icon = "clock"
title = {{ zh = "钟", en = "Clock" }}
summary = {{ zh = "", en = "" }}
{fields}
"#, runtime.as_str());
        fs::write(folder.join("plugin.toml"), manifest).unwrap();
        self.kernel.install_local(folder, app_kernel::Source::File, Patience::User, true).await.unwrap();
    }

    fn snapshot(&self, id: &str) -> SwitchSnapshot {
        let (fresh, switches) = self.desk.fresh_facts_with_switches();
        switches.for_card(fresh.facts.card(id).unwrap()).unwrap().clone()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn identical_titles_and_missing_fields_do_not_confuse_switches_or_grant_legacy_control() {
    let setup = Setup::new();
    setup.install(Rust).await;
    setup.install(Node).await;
    let source: &dyn Source = &setup.desk;
    let (FreshFacts { facts, snapshots }, switches) = source.fresh_facts_with_switches();
    assert_eq!(facts.cards.len(), 2);
    assert!(snapshots[FORM].as_ref().unwrap().values().contains_key("place"));
    assert!(!snapshots.contains_key(BARE));
    let rust = switches.for_card(facts.card(FORM).unwrap()).unwrap();
    let node = switches.for_card(facts.card(BARE).unwrap()).unwrap();
    assert_eq!((rust.id(), node.id()), (FORM, BARE));
    assert_eq!(switches.saved_on(facts.card(BARE).unwrap()), Some(false));
    let mut wrong = facts.card(FORM).unwrap().clone();
    wrong.runtime = Node;
    assert_eq!(switches.for_card(&wrong), Err(Conflict));
    let told = Told::default();
    *lock(&told.facts) = facts;
    *lock(&told.plugins) = Some(Default::default());
    let (sample, missing) = told.fresh_facts_with_switches();
    assert!(sample.snapshots[FORM].as_ref().unwrap().is_demo());
    assert_eq!(missing.for_card(sample.facts.card(FORM).unwrap()), Err(Unavailable));
    assert_eq!(missing.saved_on(sample.facts.card(FORM).unwrap()), None);
    assert_eq!(told.apply_plugin_switch(rust, Enable).await, Err(Unavailable));
    assert!(told.take().is_empty());
    assert_eq!(source.apply_plugin_switch(rust, Enable).await, Ok(Enabled { written: true, start: NotNeeded }));
    let (_, next) = source.fresh_facts_with_switches();
    assert!(next.current_for(rust).unwrap().saved_on());
    assert_eq!(next.current_for(node).unwrap().off(), Some(SwitchReason::User));
    assert_eq!(setup.market.0.load(SeqCst), 1);
    setup.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn only_accepted_starts_notify_the_market_even_when_node_is_missing() {
    let setup = Setup::new();
    setup.install(Node).await;
    let desk = &setup.desk;
    let off = setup.snapshot(BARE);
    let other = setup.snapshot(BARE);
    assert!(!off.saved_on() && !off.can_retry());
    assert_eq!(desk.apply_plugin_switch(&off, Retry).await, Err(UserDisabled));
    assert_eq!(desk.apply_plugin_switch(&off, Disable).await, Ok(Unchanged));
    let held = setup.kernel.prepare_backup().await.unwrap().unwrap();
    assert_eq!(desk.apply_plugin_switch(&off, Enable).await, Err(Busy));
    drop(held);
    assert_eq!(setup.market.0.load(SeqCst), 0);
    assert_eq!(desk.apply_plugin_switch(&off, Enable).await, Ok(Enabled { written: true, start: RuntimeBlocked }));
    assert_eq!(desk.apply_plugin_switch(&other, Enable).await, Err(Conflict));
    assert_eq!(desk.apply_plugin_switch(&other, Disable).await, Err(Conflict));
    let broken = setup.snapshot(BARE);
    assert!(broken.saved_on() && broken.runtime_blocked() && broken.can_retry());
    assert_eq!(desk.apply_plugin_switch(&broken, Enable).await, Ok(Unchanged));
    assert_eq!(setup.market.0.load(SeqCst), 1);
    assert_eq!(desk.apply_plugin_switch(&broken, Retry).await, Ok(Enabled { written: false, start: RuntimeBlocked }));
    assert_eq!(desk.apply_plugin_switch(&broken, Disable).await, Ok(Disabled));
    assert_eq!(desk.apply_plugin_switch(&broken, Retry).await, Err(Conflict));
    assert_eq!(desk.apply_plugin_switch(&setup.snapshot(BARE), Retry).await, Err(UserDisabled));
    assert_eq!(setup.market.0.load(SeqCst), 2);
    setup.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn replacing_the_same_version_invalidates_queued_actions_and_late_receipts() {
    let setup = Setup::new();
    for (runtime, id, start) in [(Rust, FORM, NotNeeded), (Node, BARE, RuntimeBlocked)] {
        setup.install(runtime).await;
        let before = setup.market.0.load(SeqCst);
        let original = setup.snapshot(id);
        let queued = setup.desk.apply_plugin_switch(&original, Enable);
        setup.install(runtime).await;
        assert_eq!(queued.await, Err(Conflict));
        assert_eq!(setup.market.0.load(SeqCst), before);
        let fresh = setup.snapshot(id);
        assert!(!fresh.saved_on());
        assert!(!fresh.same_installation(&original));
        let enabled = setup.desk.apply_plugin_switch(&fresh, Enable).await;
        assert_eq!(enabled, Ok(Enabled { written: true, start }));
        let on = setup.snapshot(id);
        let receipt = setup.desk.apply_plugin_switch(&on, Disable).await;
        setup.install(runtime).await;
        let (batch, replaced) = setup.desk.fresh_facts_with_switches();
        assert_eq!(receipt, Ok(Disabled));
        assert_eq!(replaced.saved_on(batch.facts.card(id).unwrap()), Some(false));
        assert_eq!(replaced.current_for(&on), Err(Conflict));
        assert_eq!(setup.market.0.load(SeqCst), before + 1);
        setup.kernel.uninstall(id, true).await.unwrap();
        let (_, gone) = setup.desk.fresh_facts_with_switches();
        assert_eq!(gone.current_for(&on), Err(NotInstalled));
    }
    setup.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn an_update_keeps_the_saved_position_without_exposing_a_control() {
    let mut setup = Setup::new();
    setup.install(Node).await;
    let enabled = setup.desk.apply_plugin_switch(&setup.snapshot(BARE), Enable).await;
    assert_eq!(enabled, Ok(Enabled { written: true, start: RuntimeBlocked }));
    setup.kernel.close().await;
    let path = setup.home.path().join("engine/roster.json");
    let mut roster: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    roster["plugins"][BARE]["updating"] = "copy".into();
    fs::write(path, serde_json::to_vec(&roster).unwrap()).unwrap();
    setup.kernel = open(setup.home.path());
    setup.desk.ready(setup.kernel.clone());
    let (fresh, switches) = setup.desk.fresh_facts_with_switches();
    let card = fresh.facts.card(BARE).unwrap();
    assert_eq!(switches.for_card(card), Err(Busy));
    assert_eq!(switches.saved_on(card), Some(true));
    setup.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn unknown_control_and_an_unreadable_manifest_are_different() {
    let mut setup = Setup::new();
    setup.install(Node).await;
    let initial = setup.snapshot(BARE);
    assert_eq!(setup.desk.apply_plugin_switch(&initial, Enable).await, Ok(Enabled { written: true, start: RuntimeBlocked }));
    let path = setup.kernel.plugins()[0].folder.join("plugin.toml");
    setup.kernel.close().await;
    fs::remove_file(path).unwrap();
    setup.kernel = open(setup.home.path());
    setup.desk.ready(setup.kernel.clone());
    let (early, switches) = setup.desk.fresh_facts_with_switches();
    assert_eq!(switches.for_card(early.facts.card(BARE).unwrap()), Err(Unavailable));
    assert_eq!(switches.saved_on(early.facts.card(BARE).unwrap()), None);
    setup.kernel.start(Which::All).await;
    let (fresh, switches) = setup.desk.fresh_facts_with_switches();
    assert_eq!(fresh.snapshots[BARE].as_ref().unwrap_err(), &PluginPatchError::ReadFailed);
    let card = fresh.facts.card(BARE).unwrap();
    assert!(matches!(card.status, Status::Broken { .. }));
    let broken = switches.for_card(card).unwrap();
    assert!(broken.saved_on() && broken.can_retry());
    assert_eq!(setup.desk.apply_plugin_switch(broken, Retry).await, Err(ReadFailed));
    assert_eq!(setup.desk.apply_plugin_switch(broken, Disable).await, Ok(Disabled));
    assert!(!setup.snapshot(BARE).can_retry());
    assert_eq!(setup.market.0.load(SeqCst), 1);
    setup.kernel.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn failed_cleanup_is_a_saved_disable_and_never_allows_retry() {
    let setup = Setup::new();
    setup.install(Rust).await;
    setup.kernel.system_with_result("timer", |_| Err("private failure".into()), |_| Ok(())).unwrap();
    let desk = &setup.desk;
    let off = setup.snapshot(FORM);
    assert_eq!(desk.apply_plugin_switch(&off, Enable).await, Ok(Enabled { written: true, start: NotNeeded }));
    let on = setup.snapshot(FORM);
    assert_eq!(desk.apply_plugin_switch(&on, Disable).await, Ok(DisabledCleanupFailed));
    let (_, latest) = desk.fresh_facts_with_switches();
    let failed = latest.current_for(&on).unwrap();
    assert_eq!(failed.off(), Some(SwitchReason::User));
    assert!(!failed.saved_on() && !failed.can_retry());
    assert!(!format!("{failed:?}").contains("private failure"));
    assert_eq!(desk.apply_plugin_switch(failed, Retry).await, Err(UserDisabled));
    assert_eq!(setup.market.0.load(SeqCst), 1);
    setup.kernel.close().await;
}
