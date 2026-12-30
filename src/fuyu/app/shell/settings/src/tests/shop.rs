use std::{
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{Status, Why};
use app_shell_core::{
    desktop::settings::Saved,
    settings::{IslandSettings, Language, LookSettings},
    tray::TraySettings,
};
use futures::channel::oneshot;
use fuyu_api::PluginRuntime;
use gpui::{Role, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};
use serde_json::Value;

use super::{
    lock,
    screen::{has, nodes, open_on, press, show, show_with, wait},
    source::{Said, Told, card, command, facts},
    words,
};
use crate::{
    Act, Doing, Facts, Going, Good, Hitch, Moved, NodeCache, NodeFailure, NodeManager,
    NodePackage, NodePhase, NodePreparation, NodeSnapshot, NodeTask, Offer, Proxy, PutError, Reopen,
    Reporting, Searching, Shop, ShopListing, ShopReader, Source, Step, Stock, Target, Tell, Watching,
    good_icon,
    pages::{MARKET, PLUGINS},
    shop::Shifted,
};

pub fn good(id: &str, installed: Option<&str>) -> Good {
    Good {
        runtime: PluginRuntime::Rust,
        id: id.into(),
        title: words(&format!("中{id}"), id),
        summary: words("简介", "About it"),
        notes: words("修了毛病", "Mended"),
        icon: good_icon("puzzle"),
        categories: Vec::new(),
        publisher: "ann".into(),
        official: false,
        version: "2.0.0".into(),
        size: 700_000,
        needs: Vec::new(),
        installed: installed.map(str::to_owned),
        can_update: installed.is_some_and(|version| version != "2.0.0"),
        moved: None,
        beta: false,
        has_beta: true,
        going: None,
        hitch: None,
    }
}

fn stocked(goods: Vec<Good>) -> Facts {
    let shop = Shop { stock: Stock::Ready, goods, by_itself: true, ..Shop::default() };
    Facts { shop: Some(shop), ..facts() }
}

#[gpui::test]
fn a_plugin_is_installed_and_updated_from_the_market(cx: &mut TestAppContext) {
    let fresh = Good { runtime: PluginRuntime::Node, ..good("fresh", None) };
    let goods = vec![good("have", Some("2.0.0")), fresh, good("old", Some("1.0.0"))];
    let (told, _, cx) = show_with(cx, stocked(goods), Target::Page(MARKET), 980.0);
    assert!(!has(cx, "This version cannot run Node plugins yet"));
    assert!(!has(cx, "Download Node to run this plugin"));
    press(cx, Role::Tab, "List");
    assert!(has(cx, "ann · 1.0.0 → 2.0.0"));
    assert!(!has(cx, "have: Update") && !has(cx, "have: Install"));
    press(cx, Role::Button, "fresh: Install");
    press(cx, Role::Button, "old: Update");
    let put = |id: &str| Said::Act(id.into(), Act::Put { also_moved: false });
    assert_eq!(told.take(), [put("fresh"), put("old")]);
}

#[gpui::test]
fn the_switches_and_the_button_reach_the_market(cx: &mut TestAppContext) {
    let (told, _, cx) = show_with(cx, stocked(vec![good("have", Some("2.0.0"))]), Target::Page(MARKET), 980.0);
    press(cx, Role::Button, "Market settings");
    wait(cx);
    press(cx, Role::Switch, "Update plugins automatically");
    press(cx, Role::Button, "Look for new ones");
    press(cx, Role::Button, "Close");
    wait(cx);
    press(cx, Role::Tab, "List");
    press(cx, Role::Button, "have: Details");
    wait(cx);
    assert!(has(cx, "Mended") && has(cx, "Close"));
    press(cx, Role::Switch, "Betas as well");
    assert_eq!(told.take(), [Said::ByItself(false), Said::Check, Said::Betas("have".into(), true)]);
}

#[gpui::test]
fn a_plugin_somebody_else_signs_now_asks_twice(cx: &mut TestAppContext) {
    let moved = Good { moved: Some(Moved::Signer), ..good("first", Some("1.0.0")) };
    let (told, shown, cx) = show_with(cx, stocked(vec![moved]), Target::Page(MARKET), 980.0);
    press(cx, Role::Button, "first: Update");
    assert!(told.take().is_empty());
    wait(cx);
    press(cx, Role::Button, "Press again to update anyway");
    assert_eq!(told.take(), [Said::Act("first".into(), Act::Put { also_moved: true })]);
    shown.update_in(cx, |shown, window, cx| shown.visit(Target::Page(PLUGINS), window, cx));
    cx.run_until_parked();
    assert!(has(cx, "Enabled · first") && !has(cx, "first: Update"));
}

#[gpui::test]
fn it_says_how_far_it_is_and_what_went_wrong(cx: &mut TestAppContext) {
    let going = Good { going: Some(Going::Downloading(0.4)), ..good("one", None) };
    let stuck = Good { hitch: Some(Hitch::NotTrusted), ..good("two", None) };
    let (told, shown, cx) = show_with(cx, stocked(vec![going, stuck]), Target::Page(MARKET), 420.0);
    press(cx, Role::Tab, "List");
    assert!(has(cx, "Downloading"));
    assert!(has(cx, "It does not match its signature and was not used"));
    if let Some(shop) = &mut lock(&told.facts).shop {
        *shop = Shop { stock: Stock::TooOld, hitch: Some(Hitch::Offline), ..Shop::default() };
    }
    press(cx, Role::Button, "Market settings");
    press(cx, Role::Button, "Look for new ones");
    shown.update_in(cx, |shown, _, cx| shown.reload(cx));
    cx.run_until_parked();
    assert!(has(cx, "The market has not been read yet"));
    assert!(has(cx, "The market could not be reached. Fuyu tries again by itself"));
}

#[gpui::test]
fn the_page_of_installed_plugins_says_what_a_node_plugin_is_missing(cx: &mut TestAppContext) {
    let mut second = card("second", Status::Broken { why: Status::NODE_UNAVAILABLE.into() });
    second.runtime = PluginRuntime::Node;
    let facts = Facts { cards: vec![card("first", Status::Running), second], ..facts() };
    let (_, _, cx) = show_with(cx, facts, Target::Page(PLUGINS), 980.0);
    assert!(has(cx, "second · Node plugin · About it · Needs Node"));
}

#[gpui::test]
fn without_a_market_the_page_still_explains_what_is_missing(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, Target::Page(MARKET), 980.0);
    assert!(has(cx, "The market has not been read yet"));
}

#[test]
fn a_picture_that_is_not_one_is_left_out() {
    assert!(good_icon("puzzle").is_some() && good_icon("<svg/>").is_some());
    assert!(good_icon("C:\\a.svg").is_none() && good_icon("").is_none());
}

struct FakeNode {
    snapshot: Mutex<NodeSnapshot>,
    cache: Mutex<NodeCache>,
    prepared: AtomicBool,
    removed: AtomicBool,
}

impl FakeNode {
    fn new(phase: NodePhase) -> Self {
        Self {
            snapshot: Mutex::new(NodeSnapshot {
                package: Some(NodePackage {
                    target: "darwin-arm64".into(),
                    version: "22.0.0".into(),
                    file: "node-v22.0.0-darwin-arm64.tar.xz".into(),
                    bytes: 40 * 1_048_576,
                }),
                phase,
                active_version: None,
            }),
            cache: Mutex::new(NodeCache { bytes: 12 * 1_048_576, installed: 0, removable: true }),
            prepared: AtomicBool::new(false),
            removed: AtomicBool::new(false),
        }
    }
}

impl NodeManager for FakeNode {
    fn snapshot(&self) -> NodeSnapshot {
        lock(&self.snapshot).clone()
    }

    fn preparations(&self) -> BTreeMap<String, NodePreparation> {
        BTreeMap::new()
    }

    fn cache(&self) -> NodeTask<NodeCache> {
        let cache = *lock(&self.cache);
        Box::pin(async move { Ok(cache) })
    }

    fn prepare(&self) -> NodeTask<String> {
        self.prepared.store(true, Ordering::SeqCst);
        let mut snapshot = lock(&self.snapshot);
        snapshot.phase = NodePhase::Ready;
        snapshot.active_version = Some("22.0.0".into());
        Box::pin(async { Ok("22.0.0".into()) })
    }

    fn import(&self, _: PathBuf) -> NodeTask<String> {
        Box::pin(async { Err(NodeFailure::WrongTarget) })
    }

    fn remove(&self, _: &NodeCache) -> NodeTask<()> {
        self.removed.store(true, Ordering::SeqCst);
        *lock(&self.cache) = NodeCache { bytes: 0, installed: 0, removable: false };
        Box::pin(async { Ok(()) })
    }
}

struct MarketSource {
    inner: Told,
    reader: Option<ShopReader>,
    node: Option<Arc<dyn NodeManager>>,
    cancelled: Arc<Mutex<Vec<String>>>,
    checks: Arc<AtomicUsize>,
    check_gate: Mutex<Option<oneshot::Receiver<()>>>,
    reads: AtomicUsize,
    looks: AtomicUsize,
}

impl Source for MarketSource {
    fn island(&self) -> (IslandSettings, Option<String>) { self.inner.island() }
    fn set_island(&self, settings: &IslandSettings) -> Result<Option<PathBuf>, String> { self.inner.set_island(settings) }
    fn look(&self) -> (LookSettings, Option<String>) { self.inner.look() }
    fn set_look(&self, settings: &LookSettings) -> Result<Option<PathBuf>, String> { self.inner.set_look(settings) }
    fn desktop(&self) -> (Saved, Option<String>) { self.inner.desktop() }
    fn set_desktop(&self, settings: &Saved) -> Result<Option<PathBuf>, String> { self.inner.set_desktop(settings) }
    fn tray(&self) -> (TraySettings, Option<String>) { self.inner.tray() }
    fn set_tray(&self, settings: &TraySettings) -> Result<Option<PathBuf>, String> { self.inner.set_tray(settings) }
    fn tray_cards(&self) -> Vec<Offer> { self.inner.tray_cards() }
    fn language(&self) -> (Language, Option<String>) { self.inner.language() }
    fn set_language(&self, language: Language) -> Result<Option<PathBuf>, String> { self.inner.set_language(language) }
    fn proxy(&self) -> (Proxy, Option<String>) { self.inner.proxy() }
    fn set_proxy(&self, settings: &Proxy) -> Result<Option<PathBuf>, String> { self.inner.set_proxy(settings) }
    fn set_proxy_password(&self, password: Option<&str>) -> Result<(), String> { self.inner.set_proxy_password(password) }
    fn set_at_login(&self, on: bool) -> Result<(), String> { self.inner.set_at_login(on) }
    fn open_permission(&self, name: &str) -> Result<(), String> { self.inner.open_permission(name) }
    fn watch_permissions(&self, tell: Tell) -> Option<Watching> { self.inner.watch_permissions(tell) }
    fn facts(&self) -> Facts {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.facts()
    }
    fn set(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> { self.inner.set(plugin, key, value) }
    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> { self.inner.choose_deputy(plugin) }
    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String> { self.inner.choose_hooks(agent, plugin) }
    fn set_key(&self, plugin: &str, command: &str, key: Option<&str>) -> Result<(), String> { self.inner.set_key(plugin, command, key) }
    fn act(&self, plugin: &str, act: Act) -> Doing { self.inner.act(plugin, act) }
    fn cancel_put(&self, plugin: &str) { lock(&self.cancelled).push(plugin.to_owned()); }
    fn shop_with_offers(&self) -> Option<crate::OfferedShop> {
        self.looks.fetch_add(1, Ordering::SeqCst);
        self.reader.as_ref().map(ShopReader::read)
    }
    fn node_manager(&self) -> Option<Arc<dyn NodeManager>> { self.node.clone() }
    fn check_market(&self) -> Doing {
        self.checks.fetch_add(1, Ordering::SeqCst);
        let gate = lock(&self.check_gate).take();
        Box::pin(async move {
            if let Some(gate) = gate {
                let _ = gate.await;
            }
            Ok(())
        })
    }
    fn update_by_itself(&self, on: bool) -> Result<(), String> { self.inner.update_by_itself(on) }
    fn take_betas(&self, plugin: &str, on: bool) -> Result<(), String> { self.inner.take_betas(plugin, on) }
    fn search(&self, step: Step) -> Searching { self.inner.search(step) }
    fn report(&self, touched: bool) -> Reporting { self.inner.report(touched) }
    fn copy_unrecorded(&self, text: &str) -> bool { self.inner.copy_unrecorded(text) }
    fn reopen(&self, how: Reopen) -> Result<(), String> { self.inner.reopen(how) }
}

#[gpui::test]
fn uninstalling_the_last_plugin_leaves_its_settings_page(cx: &mut TestAppContext) {
    let only = Facts { cards: vec![card("first", Status::Running)], ..facts() };
    let (told, shown, cx) = show_with(cx, only, Target::Plugin("first".into()), 980.0);
    assert!(!has(cx, "No plugins installed"));
    {
        let mut facts = lock(&told.facts);
        facts.cards.clear();
        facts.entries.clear();
    }
    shown.update_in(cx, |shown, _, cx| shown.reload(cx));
    cx.run_until_parked();
    wait(cx);
    assert!(has(cx, "No plugins installed"));
}

#[gpui::test]
fn market_install_uses_offers_reports_errors_cancels_and_guards_check_reentry(cx: &mut TestAppContext) {
    let cancelled = Arc::new(Mutex::new(Vec::new()));
    let checks = Arc::new(AtomicUsize::new(0));
    let (release, gate) = oneshot::channel();
    let reader = ShopReader::new(
        || {
            let mut downloading = good("big", None);
            downloading.going = Some(Going::Downloading(0.3));
            ShopListing {
                stock: Stock::Ready,
                rows: vec![(good("fresh", None), Some(1usize)), (downloading, Some(2usize))],
                by_itself: false,
                is_checking: false,
                checked: None,
                hitch: None,
            }
        },
        |a, b| a == b,
        |a| *a,
        |_| Box::pin(async { Err(PutError::Stale) }),
    );
    let source = Arc::new(MarketSource {
        inner: Told::default(),
        reader: Some(reader),
        node: None,
        cancelled: Arc::clone(&cancelled),
        checks: Arc::clone(&checks),
        check_gate: Mutex::new(Some(gate)),
        reads: AtomicUsize::new(0),
        looks: AtomicUsize::new(0),
    });
    *lock(&source.inner.facts) = facts();
    let (_, cx) = open_on(cx, Arc::clone(&source) as Arc<dyn Source>, Target::Page(MARKET), 980.0);
    press(cx, Role::Button, "fresh: Install");
    assert!(has(cx, "This offer is stale or the plugin just changed. Refresh and try again"));
    press(cx, Role::Button, "big: Cancel");
    assert_eq!(*lock(&cancelled), ["big"]);
    press(cx, Role::Button, "Market settings");
    press(cx, Role::Button, "Look for new ones");
    press(cx, Role::Button, "Look for new ones");
    assert_eq!(checks.load(Ordering::SeqCst), 1);
    let _ = release.send(());
    cx.run_until_parked();
}

#[gpui::test]
fn node_drawer_prepares_clears_cache_and_blocks_unsupported_platforms(cx: &mut TestAppContext) {
    let mut missing = card("fresh", Status::Broken { why: Status::NODE_UNAVAILABLE.into() });
    missing.runtime = PluginRuntime::Node;
    let mut installed = good("fresh", Some("2.0.0"));
    installed.runtime = PluginRuntime::Node;
    let mut offered = good("other", None);
    offered.runtime = PluginRuntime::Node;
    let node = Arc::new(FakeNode::new(NodePhase::Missing));
    let source = Arc::new(MarketSource {
        inner: Told::default(),
        reader: None,
        node: Some(Arc::clone(&node) as Arc<dyn NodeManager>),
        cancelled: Arc::default(),
        checks: Arc::default(),
        check_gate: Mutex::new(None),
        reads: AtomicUsize::new(0),
        looks: AtomicUsize::new(0),
    });
    *lock(&source.inner.facts) = Facts { cards: vec![missing], ..stocked(vec![installed, offered]) };
    let (_, cx) = open_on(cx, Arc::clone(&source) as Arc<dyn Source>, Target::Page(MARKET), 980.0);
    if app_kernel::supports_runtime(PluginRuntime::Node) {
        press(cx, Role::Button, "fresh: Prepare Node");
        assert!(node.prepared.load(Ordering::SeqCst));
        press(cx, Role::Button, "Market settings");
        assert!(has(cx, "Node runtime"));
        assert!(has(cx, "Ready · 22.0.0"));
        press(cx, Role::Button, "Clear cache");
        wait(cx);
        press(cx, Role::Button, "Press again to clear cache");
        assert!(node.removed.load(Ordering::SeqCst));
        press(cx, Role::Button, "Close");
    } else {
        let disabled = nodes(cx).into_iter().find(|n| n.label() == Some("other: Install")).unwrap().is_disabled();
        assert!(disabled);
    }
    lock(&node.snapshot).phase = NodePhase::Failed(NodeFailure::Unsupported);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let disabled = nodes(cx).into_iter().find(|n| n.label() == Some("other: Install")).unwrap().is_disabled();
    assert!(disabled);
}

#[gpui::test]
fn broken_and_faulted_plugin_drawers_show_reason_and_retry(cx: &mut TestAppContext) {
    let broken = card("broken", Status::Broken { why: "bad manifest".into() });
    let faulted = card("faulted", Status::Off { why: Some(Why::Faults { detail: "crash loop".into() }) });
    let facts = Facts { cards: vec![broken, faulted], ..facts() };
    let (told, _, cx) = show_with(cx, facts, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Button, "broken · Rust plugin · About it · Failed");
    assert!(has(cx, "Not working · bad manifest"));
    press(cx, Role::Button, "Retry · broken");
    assert_eq!(told.take(), [Said::Act("broken".into(), Act::TurnOn)]);
    press(cx, Role::Button, "Close");
    press(cx, Role::Button, "faulted · Rust plugin · About it · Stopped on error");
    assert!(has(cx, "Stopped after errors · crash loop"));
    press(cx, Role::Button, "Retry · faulted");
    assert_eq!(told.take(), [Said::Act("faulted".into(), Act::TurnOn)]);
}

#[gpui::test]
fn detail_drawer_shows_settings_button_only_with_settings_or_beside(cx: &mut TestAppContext) {
    let mut plain = card("plain", Status::Running);
    plain.settings = false;
    let mut with_cmd = card("with-cmd", Status::Running);
    with_cmd.settings = false;
    let mut cmd = command("open", "Ctrl+Shift+W");
    cmd.plugin = "with-cmd".into();
    let facts = Facts { cards: vec![plain, with_cmd], commands: vec![cmd], ..Facts::default() };
    let (_, _, cx) = show_with(cx, facts, Target::Page(PLUGINS), 980.0);
    let count = |cx: &mut gpui::VisualTestContext| {
        nodes(cx).into_iter().filter(|n| n.role() == Role::Button && n.label() == Some("Plugin settings")).count()
    };
    press(cx, Role::Button, "plain · Rust plugin · About it · Running");
    wait(cx);
    assert_eq!(count(cx), 1);
    press(cx, Role::Button, "Close");
    wait(cx);
    press(cx, Role::Button, "with-cmd · Rust plugin · About it · Running");
    wait(cx);
    assert_eq!(count(cx), 2);
}

#[gpui::test]
fn uninstalling_clears_peeked_drawer_and_plugin_list_shows_undo_bar(cx: &mut TestAppContext) {
    let facts = stocked(vec![good("have", Some("2.0.0"))]);
    let (_, _, cx) = show_with(cx, facts, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Button, "first · Rust plugin · About it · Running");
    assert!(has(cx, "Uninstall, keep its data"));
    press(cx, Role::Button, "Uninstall, keep its data");
    wait(cx);
    press(cx, Role::Button, "Press again to uninstall");
    assert!(!has(cx, "Uninstall, keep its data"));
    press(cx, Role::Button, "Plugin settings");
    press(cx, Role::Switch, "Update plugins automatically");
    press(cx, Role::Button, "Close");
    assert!(has(cx, "Undo"));
}

#[gpui::test]
fn market_split_narrowing_skips_drawer_and_list_uses_drawer_without_leaking(cx: &mut TestAppContext) {
    let (_, _, cx) = show_with(cx, stocked(vec![good("have", Some("2.0.0")), good("fresh", None)]), Target::Page(MARKET), 980.0);
    press(cx, Role::Tab, "Split");
    press(cx, Role::Button, "have");
    press(cx, Role::Switch, "Betas as well");
    assert!(has(cx, "Undo"));
    cx.simulate_resize(size(px(520.0), px(900.0)));
    cx.run_until_parked();
    let _ = nodes(cx);
    assert!(!has(cx, "Close"));
    press(cx, Role::Tab, "List");
    press(cx, Role::Button, "have: Details");
    wait(cx);
    assert!(has(cx, "Mended") && has(cx, "Close"));
    press(cx, Role::Button, "Close");
    wait(cx);
    assert!(!has(cx, "Mended"));
    press(cx, Role::Tab, "Cards");
    press(cx, Role::Tab, "List");
    assert!(!has(cx, "Mended"));
}

#[gpui::test]
fn plugin_settings_split_collapses_sidebar_when_narrowed(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Tab, "Split");
    press(cx, Role::Button, "first · Rust plugin · About it · Running");
    assert!(has(cx, "second · Rust plugin · About it · Off"));
    cx.simulate_resize(size(px(520.0), px(900.0)));
    cx.run_until_parked();
    let _ = nodes(cx);
    assert!(!has(cx, "second · Rust plugin · About it · Off"));
    cx.simulate_resize(size(px(980.0), px(900.0)));
    cx.run_until_parked();
    let _ = nodes(cx);
    assert!(has(cx, "second · Rust plugin · About it · Off"));
}

#[test]
fn only_an_installed_version_that_changed_asks_for_a_full_read() {
    let before = Shop { goods: vec![good("one", None), good("two", Some("1.0.0"))], ..Shop::default() };
    let mut now = before.clone();
    now.goods[0].going = Some(Going::Downloading(0.5));
    now.goods[1].hitch = Some(Hitch::Offline);
    now.is_checking = true;
    assert_eq!(before.shifted(&now), Shifted::Nothing);
    now.goods[0].version = "3.0.0".into();
    assert_eq!(before.shifted(&now), Shifted::Listing);
    now.goods[0].installed = Some("3.0.0".into());
    now.goods[1].installed = None;
    assert_eq!(before.shifted(&now), Shifted::Installed(vec!["one".into(), "two".into()]));
}

fn changing(goods: Vec<Good>) -> (Arc<MarketSource>, Arc<Mutex<Vec<Good>>>) {
    let goods = Arc::new(Mutex::new(goods));
    let listed = Arc::clone(&goods);
    let reader = ShopReader::new(
        move || ShopListing {
            stock: Stock::Ready,
            rows: lock(&listed).iter().map(|good| (good.clone(), Some(good.id.clone()))).collect(),
            by_itself: true,
            is_checking: false,
            checked: None,
            hitch: None,
        },
        |a, b| a == b,
        String::clone,
        |_| Box::pin(async { Err(PutError::Stale) }),
    );
    let source = MarketSource {
        inner: Told::default(),
        reader: Some(reader),
        node: None,
        cancelled: Arc::default(),
        checks: Arc::default(),
        check_gate: Mutex::new(None),
        reads: AtomicUsize::new(0),
        looks: AtomicUsize::new(0),
    };
    *lock(&source.inner.facts) = facts();
    (Arc::new(source), goods)
}

#[gpui::test]
fn a_download_shows_its_progress_and_reads_everything_again_only_once_installed(cx: &mut TestAppContext) {
    let (source, goods) = changing(vec![good("big", None), good("other", None)]);
    let (shown, cx) = open_on(cx, Arc::clone(&source) as Arc<dyn Source>, Target::Page(MARKET), 980.0);
    let reads = || source.reads.load(Ordering::SeqCst);
    press(cx, Role::Tab, "List");
    wait(cx);
    let start = reads();
    shown.update_in(cx, |shown, _, cx| shown.reload(cx));
    wait(cx);
    let once = reads() - start;
    assert!(once > 0);
    let (before, looks) = (reads(), source.looks.load(Ordering::SeqCst));
    let rounds = shown.read_with(cx, |shown, _| shown.rounds());
    let progress_interval = Duration::from_secs(1) / 50;
    for part in 1..=20 {
        lock(&goods)[0].going = Some(Going::Downloading(f64::from(part) / 20.0));
        shown.update_in(cx, |shown, _, cx| shown.market_moved(cx));
        cx.executor().advance_clock(progress_interval);
        cx.run_until_parked();
    }
    wait(cx);
    assert!(has(cx, "Downloading 100%"));
    assert_eq!((reads(), shown.read_with(cx, |shown, _| shown.rounds())), (before, rounds));
    let looked = source.looks.load(Ordering::SeqCst) - looks;
    assert!((2..=8).contains(&looked), "{looked}");
    {
        let mut goods = lock(&goods);
        goods[0].going = None;
        goods[0].installed = Some("2.0.0".into());
    }
    shown.update_in(cx, |shown, _, cx| shown.market_moved(cx));
    wait(cx);
    assert_eq!(reads(), before + once);
    assert!(!has(cx, "big: Install"));
}

#[gpui::test]
fn reads_asked_for_in_a_row_become_one_and_turning_the_sidebar_reads_nothing(cx: &mut TestAppContext) {
    let (source, _) = changing(vec![good("one", None)]);
    let (shown, cx) = open_on(cx, Arc::clone(&source) as Arc<dyn Source>, Target::Page(PLUGINS), 980.0);
    let reads = || source.reads.load(Ordering::SeqCst);
    let start = reads();
    shown.update_in(cx, |shown, _, cx| shown.reload(cx));
    wait(cx);
    let once = reads() - start;
    let start = reads();
    for _ in 0..5 {
        shown.update_in(cx, |shown, window, cx| shown.visit(Target::Page(MARKET), window, cx));
        shown.update_in(cx, |shown, window, cx| shown.visit(Target::Page(PLUGINS), window, cx));
    }
    wait(cx);
    assert!((once..=2 * once).contains(&(reads() - start)), "{} against {once}", reads() - start);
    let start = reads();
    for _ in 0..3 {
        for panel in ["Changed settings", "Search", "Menu"] {
            press(cx, Role::Tab, panel);
        }
    }
    wait(cx);
    assert_eq!(reads(), start);
}

fn count(cx: &mut gpui::VisualTestContext, end: &str) -> usize {
    nodes(cx).iter().filter(|node| node.role() == Role::Button && node.label().is_some_and(|label| label.ends_with(end))).count()
}

fn roll(cx: &mut gpui::VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position: point(px(600.0), px(600.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-3000.0))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn five_hundred_plugins_draw_what_is_in_sight_and_are_arranged_once(cx: &mut TestAppContext) {
    let names: Vec<_> = (0..500).map(|at| format!("p{at:03}")).collect();
    let cards = names.iter().map(|name| card(name, Status::Running)).collect();
    let goods = names.iter().map(|name| good(&format!("m{name}"), None)).collect();
    let (_, shown, cx) = show_with(cx, Facts { cards, ..stocked(goods) }, Target::Page(PLUGINS), 980.0);
    for (page, at, first, end) in [
        (PLUGINS, 0, "p000 · Rust plugin · About it · Running", " · About it · Running"),
        (MARKET, 1, "mp000: Details", ": Details"),
    ] {
        shown.update_in(cx, |shown, window, cx| shown.visit(Target::Page(page), window, cx));
        wait(cx);
        press(cx, Role::Tab, "List");
        let drawn = count(cx, end);
        assert!((1..60).contains(&drawn), "{drawn} on {page}");
        assert!(has(cx, first));
        let arranged = shown.read_with(cx, |shown, _| shown.arranged());
        for _ in 0..3 {
            roll(cx);
        }
        let drawn = count(cx, end);
        assert!((1..60).contains(&drawn), "{drawn} on {page}");
        assert!(!has(cx, first));
        assert!(Rc::ptr_eq(&arranged[at], &shown.read_with(cx, |shown, _| shown.arranged())[at]));
    }
}
