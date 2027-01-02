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
    installed::{FIRST, Installed, SECOND, local, show_installed},
    screen::{has, has_starting, nodes, open_on, press, press_across_a_menu, press_starting, show, show_with, wait},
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
        part_of: None,
        company: Default::default(),
        bundle: None,
        web_window: None,
        native_page: None,
        installed: installed.map(str::to_owned),
        can_update: installed.is_some_and(|version| version != "2.0.0"),
        moved: None,
        beta: false,
        has_beta: true,
        pictures: Vec::new(),
        going: None,
        hitch: None,
    }
}

fn stocked(goods: Vec<Good>) -> Facts {
    let shop = Shop { stock: Stock::Ready, goods, by_itself: true, ..Shop::default() };
    Facts { shop: Some(shop), ..facts() }
}

type Puts = Arc<Mutex<Vec<(String, bool)>>>;

fn offering(goods: Vec<Good>) -> (Arc<MarketSource>, Puts) {
    let puts = Puts::default();
    let heard = Arc::clone(&puts);
    let listed = goods.clone();
    let reader = ShopReader::new(
        move || ShopListing {
            stock: Stock::Ready,
            rows: listed.iter().map(|good| (good.clone(), Some((good.id.clone(), false)))).collect(),
            by_itself: true,
            is_checking: false,
            checked: None,
            hitch: None,
        },
        |a, b| a == b,
        |(id, _)| (id.clone(), true),
        move |offer| {
            lock(&heard).push((*offer).clone());
            Box::pin(async { Ok("2.0.0".into()) })
        },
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
    *lock(&source.inner.facts) = stocked(goods);
    (Arc::new(source), puts)
}

#[gpui::test]
fn a_plugin_is_installed_and_updated_from_the_market(cx: &mut TestAppContext) {
    let fresh = Good { runtime: PluginRuntime::Node, ..good("fresh", None) };
    let goods = vec![good("have", Some("2.0.0")), fresh, good("old", Some("1.0.0"))];
    let (source, puts) = offering(goods);
    let (_, cx) = open_on(cx, source as Arc<dyn Source>, Target::Page(MARKET), 980.0);
    assert!(!has(cx, "This version cannot run Node plugins yet"));
    assert!(!has(cx, "Download Node to run this plugin"));
    press(cx, Role::Tab, "List");
    assert!(has(cx, "ann · 1.0.0 → 2.0.0"));
    assert!(!has_starting(cx, "Update · have ·") && !has_starting(cx, "Install · have ·"));
    press_starting(cx, Role::Button, "Install · fresh ·");
    press_starting(cx, Role::Button, "Update · old ·");
    assert_eq!(*lock(&puts), [("fresh".to_owned(), false), ("old".to_owned(), false)]);
}

fn with_one_installed(mut goods: Vec<Good>) -> (Arc<MarketSource>, Installed) {
    goods.insert(0, Good { version: "1.0.0".into(), can_update: false, ..good(FIRST, Some("1.0.0")) });
    let (source, _) = offering(goods);
    lock(&source.inner.facts).cards = vec![local(FIRST, Status::Running)];
    let installed = Installed::new(&source.inner, &[(FIRST, true)]);
    (source, installed)
}

#[gpui::test]
fn the_switches_and_the_button_reach_the_market(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (source, _installed) = with_one_installed(Vec::new());
    let (_, cx) = open_on(cx, source.clone() as Arc<dyn Source>, Target::Page(MARKET), 980.0);
    press(cx, Role::Button, "Market settings");
    wait(cx);
    press(cx, Role::Switch, "Update plugins automatically");
    press(cx, Role::Button, "Look for new ones");
    press(cx, Role::Button, "Close");
    wait(cx);
    press(cx, Role::Tab, "List");
    press(cx, Role::Button, "@demo/first: Details");
    wait(cx);
    assert!(has(cx, "Mended") && has(cx, "Close"));
    press(cx, Role::Switch, "Betas as well");
    assert_eq!(source.checks.load(Ordering::SeqCst), 1);
    assert_eq!(source.inner.take(), [Said::ByItself(false), Said::Betas(FIRST.into(), true)]);
}

#[gpui::test]
fn a_plugin_somebody_else_signs_now_asks_twice(cx: &mut TestAppContext) {
    let moved = Good { moved: Some(Moved::Signer), ..good("first", Some("1.0.0")) };
    let (source, puts) = offering(vec![moved]);
    let (shown, cx) = open_on(cx, source as Arc<dyn Source>, Target::Page(MARKET), 980.0);
    press_starting(cx, Role::Button, "Update · first ·");
    assert!(lock(&puts).is_empty());
    wait(cx);
    press_starting(cx, Role::Button, "Confirm new source · Update · first ·");
    assert_eq!(*lock(&puts), [("first".to_owned(), true)]);
    shown.update_in(cx, |shown, window, cx| shown.visit(Target::Page(PLUGINS), window, cx));
    cx.run_until_parked();
    wait(cx);
    assert!(has_starting(cx, "first · Rust plugin · ") && !has_starting(cx, "Update · first ·"));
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
    fn fresh_facts_with_switches(&self) -> (crate::FreshFacts, crate::PluginSwitches) {
        (self.fresh_facts(), self.inner.fresh_facts_with_switches().1)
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
    press_starting(cx, Role::Button, "Install · fresh ·");
    assert!(has(cx, "fresh · fresh · Rust plugin · ann · 2.0.0 · It did not work. The package or its source changed. Review the listing before trying again."));
    press(cx, Role::Button, "big: Cancel");
    assert!(lock(&cancelled).is_empty());
    assert!(nodes(cx).iter().any(|n| n.label().is_some_and(|label| label.contains("This window can’t identify that download"))));
    press(cx, Role::Button, "Market settings");
    wait(cx);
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
    let listed = [installed.clone(), offered.clone()];
    let source = Arc::new(MarketSource {
        inner: Told::default(),
        reader: Some(ShopReader::new(
            move || ShopListing {
                stock: Stock::Ready,
                rows: listed.iter().map(|good| (good.clone(), Some(good.id.clone()))).collect(),
                by_itself: true,
                is_checking: false,
                checked: None,
                hitch: None,
            },
            |a, b| a == b,
            String::clone,
            |_| Box::pin(async { Err(PutError::Stale) }),
        )),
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
        press_across_a_menu(cx, "fresh: Prepare Node");
        assert!(!node.prepared.load(Ordering::SeqCst));
        wait(cx);
        press(cx, Role::Button, "fresh: Prepare Node");
        assert!(node.prepared.load(Ordering::SeqCst));
        press(cx, Role::Button, "Market settings");
        wait(cx);
        assert!(has(cx, "Node runtime"));
        assert!(has(cx, "Ready · 22.0.0"));
        press(cx, Role::Button, "Clear cache");
        wait(cx);
        press(cx, Role::Button, "Press again to clear cache");
        assert!(node.removed.load(Ordering::SeqCst));
        press(cx, Role::Button, "Close");
    } else {
        let disabled = nodes(cx).into_iter().find(|n| n.label().is_some_and(|label| label.starts_with("Install · other ·"))).unwrap().is_disabled();
        assert!(disabled);
    }
    lock(&node.snapshot).phase = NodePhase::Failed(NodeFailure::Unsupported);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let disabled = nodes(cx).into_iter().find(|n| n.label().is_some_and(|label| label.starts_with("Unsupported · other ·"))).unwrap().is_disabled();
    assert!(disabled);
}

#[gpui::test]
fn broken_and_faulted_plugin_drawers_show_reason_and_retry(cx: &mut TestAppContext) {
    let node = |card: crate::Card| crate::Card { runtime: PluginRuntime::Node, ..card };
    let broken = node(local(FIRST, Status::Broken { why: "bad manifest".into() }));
    let faulted = node(local(SECOND, Status::Off { why: Some(Why::Faults { detail: "crash loop".into() }) }));
    cx.executor().allow_parking();
    let told = Arc::new(Told::default());
    *lock(&told.facts) = Facts { cards: vec![broken, faulted], ..facts() };
    let installed = Installed::of(&told, &[(FIRST, true), (SECOND, true)], PluginRuntime::Node);
    installed.blocked_without_node();
    let (_, cx) = open_on(cx, told, Target::Page(PLUGINS), 980.0);
    installed.allow_node();
    for (id, reason) in [(FIRST, "Not working · bad manifest"), (SECOND, "Stopped after errors · crash loop")] {
        press_starting(cx, Role::Button, &format!("{id} · Node plugin · Community · About it · "));
        wait(cx);
        assert!(has(cx, reason));
        let before = installed.launches.load(Ordering::SeqCst);
        press_starting(cx, Role::Button, &format!("Retry start · {id} ·"));
        installed.settle(cx, |_| installed.launches.load(Ordering::SeqCst) > before);
        press(cx, Role::Button, "Close");
        wait(cx);
    }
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
        let named = |name: &str| name == "Plugin settings" || name == "Plugin settings · with-cmd · with-cmd";
        nodes(cx).into_iter().filter(|n| n.role() == Role::Button && n.label().is_some_and(named)).count()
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
    let cards = vec![local(FIRST, Status::Running), local(SECOND, Status::Off { why: None })];
    let facts = Facts { cards, ..stocked(vec![good("have", Some("2.0.0"))]) };
    let plugins = [(FIRST, true), (SECOND, false)];
    let (_, installed, _, cx) = show_installed(cx, facts, &plugins, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Button, "@demo/first · Rust plugin · Community · About it · Running");
    wait(cx);
    assert!(has_starting(cx, "Uninstall, keep its data"));
    press_starting(cx, Role::Button, "Uninstall, keep its data");
    wait(cx);
    press_starting(cx, Role::Button, "Confirm uninstall and keep data · @demo/first ·");
    installed.settle(cx, |cx| !has_starting(cx, "Uninstall, keep its data"));
    wait(cx);
    assert_eq!(installed.saved_on(FIRST), None);
    press(cx, Role::Button, "Plugin settings");
    wait(cx);
    press(cx, Role::Switch, "Update plugins automatically");
    press(cx, Role::Button, "Close");
    assert!(has(cx, "Undo"));
}

#[gpui::test]
fn market_split_narrowing_skips_drawer_and_list_uses_drawer_without_leaking(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (source, _installed) = with_one_installed(vec![good("fresh", None)]);
    let (_, cx) = open_on(cx, source as Arc<dyn Source>, Target::Page(MARKET), 980.0);
    press(cx, Role::Tab, "Split");
    press(cx, Role::Button, FIRST);
    press(cx, Role::Switch, "Betas as well");
    assert!(has(cx, "Undo"));
    cx.simulate_resize(size(px(520.0), px(900.0)));
    cx.run_until_parked();
    let _ = nodes(cx);
    assert!(!has(cx, "Close"));
    press(cx, Role::Tab, "List");
    press(cx, Role::Button, "@demo/first: Details");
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
    let facts = Facts {
        cards: vec![local(FIRST, Status::Running), local(SECOND, Status::Off { why: None })],
        ..facts()
    };
    let plugins = [(FIRST, true), (SECOND, false)];
    let (_, _installed, _, cx) = show_installed(cx, facts, &plugins, Target::Page(PLUGINS), 980.0);
    press(cx, Role::Tab, "Split");
    press(cx, Role::Button, "@demo/first · Rust plugin · Community · @demo/first · On · Running");
    wait(cx);
    let second = "@demo/second · Rust plugin · Community · ";
    assert!(has_starting(cx, second));
    cx.simulate_resize(size(px(520.0), px(900.0)));
    cx.run_until_parked();
    wait(cx);
    assert!(!has_starting(cx, second));
    cx.simulate_resize(size(px(980.0), px(900.0)));
    cx.run_until_parked();
    wait(cx);
    assert!(has_starting(cx, second));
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

#[gpui::test]
fn empty_english_notes_fall_back_to_chinese_and_fault_drawer_labels_or_hides_mismatched_version(cx: &mut TestAppContext) {
    use app_kit::Lang;

    assert_eq!(crate::spec::said_or_fallback(&words("中文说明", ""), Lang::En), "中文说明");
    assert_eq!(crate::spec::said_or_fallback(&words("中文说明", "   "), Lang::En), "中文说明");
    assert_eq!(crate::spec::said_or_fallback(&words("", "English"), Lang::Zh), "English");

    let mut broken = card("p/broken", Status::Broken { why: "err".into() });
    broken.version = "1.0.0".into();
    let mut update = good("p/broken", Some("1.0.0"));
    update.notes = words("新版说明", "");
    let (_, _, cx) = show_with(cx, Facts { cards: vec![broken.clone()], ..stocked(vec![update]) }, Target::Page(PLUGINS), 900.0);
    press_starting(cx, Role::Button, "p/broken");
    wait(cx);
    assert!(nodes(cx).iter().any(|node| node.label() == Some("What is new · 2.0.0")));
    assert!(nodes(cx).iter().any(|node| node.label() == Some("新版说明")));

    let mut beta_only = good("p/broken", Some("1.0.0"));
    beta_only.version = "2.0.0-beta.1".into();
    beta_only.can_update = false;
    beta_only.notes = words("测试版说明", "Beta notes");
    let (_, _, cx) = show_with(cx, Facts { cards: vec![broken.clone()], ..stocked(vec![beta_only.clone()]) }, Target::Page(PLUGINS), 900.0);
    press_starting(cx, Role::Button, "p/broken");
    wait(cx);
    assert!(!nodes(cx).iter().any(|node| node.label() == Some("Beta notes")));

    let (_, _, cx) = show_with(cx, Facts { cards: vec![broken], ..stocked(vec![beta_only]) }, Target::Page(PLUGINS), 1280.0);
    press_starting(cx, Role::Button, "p/broken");
    wait(cx);
    assert!(!nodes(cx).iter().any(|node| node.label() == Some("Beta notes")));
}

#[test]
fn shop_reader_assigns_monotonic_sequence_numbers() {
    let version = Arc::new(Mutex::new("1.0.0".to_owned()));
    let v = version.clone();
    let reader = ShopReader::new(
        move || {
            let mut item = good("p/one", None);
            item.version = v.lock().unwrap().clone();
            ShopListing {
                stock: Stock::Ready,
                rows: vec![(item, Some(1_u8))],
                by_itself: true,
                is_checking: false,
                checked: None,
                hitch: None,
            }
        },
        |a, b| a == b,
        |a| *a,
        |_| Box::pin(async { Ok("1.0.0".into()) }),
    );
    let first = reader.read();
    *version.lock().unwrap() = "2.0.0".into();
    let second = reader.read();
    assert!(first.sequence() > 0);
    assert!(second.sequence() > first.sequence());
    assert_eq!(second.shop().goods[0].version, "2.0.0");
}
