use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Mutex, Weak, atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}, mpsc},
    time::Duration,
};

use app_kernel::{News, Patience, PluginRecord, PluginState, PluginStates, Preferences};
use app_shell_core::{settings::{IslandSettings, Language, LookSettings}, tray::TraySettings};
use app_shell_settings::{
    Act, Desk, Doing, Facts, Offer, Proxy, Reopen, Reporting, Searching, Step, Tell, Watching,
};
use app_shell_ui::desktop::{DesktopDeed, Eyes};
use fuyu_api::{Inbound, Outbound, PluginRuntime};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::{App, Arc, Bridge, DesktopSave, Job, Kernel, Node, PLUGIN, Rc, Saved, Source, TestAppContext, pair, snapshot};
use crate::offer::fake;

#[derive(Debug, PartialEq)]
pub(super) enum Call {
    Layout,
    Card(u64, u64),
    Through(u64, bool),
    Remove(u64),
}

type Receipt = (Call, Result<DesktopSave, String>);

struct Store {
    desk: Desk,
    kept: Preferences,
    entered: Mutex<Option<mpsc::Sender<(Saved, Saved)>>>,
    calls: Mutex<Vec<Receipt>>,
    selections: Mutex<Vec<PluginStates>>,
    writes: Arc<AtomicUsize>,
    fail: AtomicBool,
    fail_raw: AtomicBool,
    reads: AtomicUsize,
    unreadable: Mutex<std::ops::Range<usize>>,
    fail_layout: AtomicBool,
}

impl Store {
    fn layout<T>(
        &self,
        original: &Saved,
        proposed: &Saved,
        write: impl FnOnce() -> Result<(DesktopSave, T), String>,
    ) -> Result<(DesktopSave, T), String> {
        for card in &proposed.cards.items {
            if let Some(old) = original.cards.get(&card.id) {
                assert_eq!((&card.settings, card.revision), (&old.settings, old.revision));
            } else {
                assert!(card.settings.is_empty() && card.revision == 0);
            }
        }
        if let Some(entered) = fake::lock(&self.entered).take() {
            entered.send((original.clone(), proposed.clone())).unwrap();
        }
        let result = if self.fail_layout.swap(false, SeqCst) {
            Err("disk full".into())
        } else {
            write()
        };
        let receipt = result.as_ref().map(|(saved, _)| *saved).map_err(Clone::clone);
        fake::lock(&self.calls).push((Call::Layout, receipt));
        result
    }
}

impl Source for Store {
    fn desktop(&self) -> (Saved, Option<String>) {
        let read = self.reads.fetch_add(1, SeqCst);
        if fake::lock(&self.unreadable).contains(&read) {
            return (Saved::default(), Some("unreadable".into()));
        }
        self.desk.desktop()
    }

    fn desktop_before_cleanup(&self) -> (Saved, Option<String>) {
        if self.fail_raw.swap(false, SeqCst) {
            return (Saved::default(), Some("unreadable".into()));
        }
        self.desk.desktop_before_cleanup()
    }

    fn set_desktop_from(&self, original: &Saved, proposed: &Saved) -> Result<DesktopSave, String> {
        self.layout(original, proposed, || self.desk.set_desktop_from(original, proposed).map(|saved| (saved, ())))
            .map(|(saved, ())| saved)
    }

    fn set_desktop_moves_checked(
        &self,
        original: &Saved,
        proposed: &Saved,
        guard: &dyn Fn(&Kernel, &str, &mut dyn FnMut() -> bool) -> bool,
    ) -> Result<(DesktopSave, BTreeSet<String>), String> {
        self.layout(original, proposed, || self.desk.set_desktop_moves_checked(original, proposed, guard))
    }

    fn set_desktop_card_checked(
        &self,
        original: &Saved,
        proposed: &Saved,
        id: &str,
        expected: &PluginStates,
        kernel: &Weak<Kernel>,
        instance: &Weak<()>,
    ) -> Result<DesktopSave, String> {
        let mut only = original.clone();
        let number = id.parse().unwrap();
        let call = match proposed.cards.get(id) {
            None => {
                only.cards.remove(id).unwrap();
                Call::Remove(number)
            }
            Some(next) if next.click_through != original.cards.get(id).unwrap().click_through => {
                assert!(only.cards.set_click_through(id, next.click_through));
                Call::Through(number, next.click_through)
            }
            Some(next) => {
                let target = only.cards.items.iter_mut().find(|card| card.id == id).unwrap();
                target.settings.clone_from(&next.settings);
                target.revision += 1;
                assert!(matches!(expected.get(&target.plugin), Some(PluginRecord::Installed(_))));
                Call::Card(number, target.revision)
            }
        };
        if matches!(call, Call::Through(..) | Call::Remove(_)) {
            fake::lock(&self.selections).push(expected.clone());
        }
        assert_eq!(&only, proposed);
        if let Some(entered) = fake::lock(&self.entered).take() {
            entered.send((original.clone(), proposed.clone())).unwrap();
        }
        let result = if self.fail.swap(false, SeqCst) {
            Err("disk full".into())
        } else {
            self.desk.set_desktop_card_checked(original, proposed, id, expected, kernel, instance)
        };
        fake::lock(&self.calls).push((call, result.clone()));
        result
    }

    fn set_desktop(&self, _: &Saved) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn island(&self) -> (IslandSettings, Option<String>) { unreachable!() }
    fn set_island(&self, _: &IslandSettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn look(&self) -> (LookSettings, Option<String>) { unreachable!() }
    fn set_look(&self, _: &LookSettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn tray(&self) -> (TraySettings, Option<String>) { unreachable!() }
    fn set_tray(&self, _: &TraySettings) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn tray_cards(&self) -> Vec<Offer> { unreachable!() }
    fn language(&self) -> (Language, Option<String>) { unreachable!() }
    fn set_language(&self, _: Language) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn proxy(&self) -> (Proxy, Option<String>) { unreachable!() }
    fn set_proxy(&self, _: &Proxy) -> Result<Option<PathBuf>, String> { unreachable!() }
    fn set_proxy_password(&self, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn set_at_login(&self, _: bool) -> Result<(), String> { unreachable!() }
    fn open_permission(&self, _: &str) -> Result<(), String> { unreachable!() }
    fn watch_permissions(&self, _: Tell) -> Option<Watching> { unreachable!() }
    fn facts(&self) -> Facts { unreachable!() }
    fn set(&self, _: &str, _: &str, _: Option<Value>) -> Result<(), String> { unreachable!() }
    fn choose_deputy(&self, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn choose_hooks(&self, _: &str, _: &str) -> Result<(), String> { unreachable!() }
    fn set_key(&self, _: &str, _: &str, _: Option<&str>) -> Result<(), String> { unreachable!() }
    fn act(&self, _: &str, _: Act) -> Doing { unreachable!() }
    fn search(&self, _: Step) -> Searching { unreachable!() }
    fn report(&self, _: bool) -> Reporting { unreachable!() }
    fn copy_unrecorded(&self, _: &str) -> bool { unreachable!() }
    fn reopen(&self, _: Reopen) -> Result<(), String> { unreachable!() }
}

pub(super) struct Host {
    world: fake::World,
    runtime: Runtime,
    kind: PluginRuntime,
    store: Arc<Store>,
    pub(super) bridge: Rc<Bridge>,
}

impl Host {
    pub(super) fn new(kind: PluginRuntime, cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, SeqCst);
        let (bridge, _) = Bridge::new(false);
        *bridge.kernel.borrow_mut() = Some(world.kernel.clone());
        let kept = Preferences::open(world.home.path().join("settings.json")).0;
        let desk = Desk::new(kept.clone());
        desk.ready(world.kernel.clone());
        desk.set_desktop(&pair()).unwrap();
        let writes = Arc::new(AtomicUsize::new(0));
        let count = writes.clone();
        kept.on_change(move |part| {
            assert_eq!(part, "desktop");
            count.fetch_add(1, SeqCst);
        });
        let store = Arc::new(Store {
            kept, entered: Mutex::default(),
            desk, writes, calls: Mutex::default(), fail: AtomicBool::new(false),
            selections: Mutex::default(), fail_raw: AtomicBool::new(false),
            reads: AtomicUsize::new(0), unreadable: Mutex::new(0..0), fail_layout: AtomicBool::new(false),
        });
        let host = Self { world, runtime, kind, store, bridge };
        host.install("first");
        cx.update(|cx| host.attach(pair(), cx));
        host
    }

    pub(super) fn attach(&self, saved: Saved, cx: &mut App) {
        let eyes = Eyes { desks: Arc::new(Vec::new), points: false, ..Eyes::default() };
        self.attach_with(eyes, saved, cx);
    }

    pub(super) fn attach_with(&self, eyes: Eyes, saved: Saved, cx: &mut App) {
        self.bridge.keeps_desktop_from(eyes, self.store.clone(), cx);
        self.bridge.set_desktop(saved, cx);
    }

    pub(super) fn install(&self, script: &str) {
        self.install_widget(script, "clock");
    }

    pub(super) fn install_widget(&self, script: &str, widget: &str) {
        self.install_as(PLUGIN, script, widget);
    }

    fn package(&self, id: &str, script: &str, widget: &str) -> PathBuf {
        self.world.fakes.script(script, || fake::plain(&[], |message, out| {
            if let Inbound::Command { id, input: Some(input), .. } = message {
                let (instance, expected_revision, name): (String, u64, String) = serde_json::from_value(input.clone()).unwrap();
                out.said.push(Outbound::WidgetUpdate {
                    instance,
                    expected_revision,
                    patch: [("city".to_owned(), json!(name))].into(),
                });
                out.done(*id, Value::Null);
            }
            Ok(())
        }));
        let manifest = format!(r#"runtime = "{}"
points = [{{ kind = "widget/v2", id = "{widget}", title = {{ zh = "城市", en = "City" }} }}]"#, self.kind.as_str());
        let folder = self.world.package(id, "1.0.0", script, &manifest);
        if self.kind == Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        folder
    }

    pub(super) fn install_as(&self, id: &str, script: &str, widget: &str) {
        let folder = self.package(id, script, widget);
        self.runtime.block_on(self.world.kernel.install(folder, false, Patience::User)).unwrap();
        self.runtime.block_on(self.world.up(id));
    }

    pub(super) fn failed_trial(&self) {
        let folder = self.package(PLUGIN, "trial", "clock");
        fake::lock(&self.world.fakes.refuse).push(app_kernel::Refusal::Failed("trial".into()));
        assert!(self.runtime.block_on(self.world.kernel.install(folder, false, Patience::User)).is_err());
        self.runtime.block_on(self.world.up(PLUGIN));
    }

    pub(super) fn owner(&self) -> PluginState {
        self.owner_of(PLUGIN)
    }

    pub(super) fn owner_of(&self, id: &str) -> PluginState {
        let PluginRecord::Installed(owner) = self.world.kernel.plugin_states().remove(id).unwrap() else {
            panic!("missing test package")
        };
        assert_eq!(owner.runtime, self.kind);
        owner
    }

    pub(super) fn pause(&self) {
        self.runtime.block_on(self.world.kernel.begin_hunt()).unwrap();
    }

    pub(super) fn uninstall(&self) {
        self.runtime.block_on(self.world.kernel.uninstall(PLUGIN, false)).unwrap();
    }

    pub(super) fn disable(&self) {
        self.runtime.block_on(self.world.kernel.turn_off(PLUGIN, app_kernel::Why::User)).unwrap();
    }

    pub(super) fn selections(&self) -> Vec<PluginStates> {
        std::mem::take(&mut *fake::lock(&self.store.selections))
    }

    pub(super) fn busy(&self, run: impl FnOnce()) {
        self.world.kernel.try_with_installed_providers([PLUGIN].into(), run).unwrap();
    }

    pub(super) fn rebind_kernel(&self) {
        self.store.desk.ready(Arc::new(self.world.kernel.downgrade().upgrade().unwrap()));
    }

    pub(super) fn patch(&self, id: u64, revision: u64, name: &str, cx: &mut App) {
        let input = json!([format!("desktop/{id}"), revision, name]);
        self.runtime.block_on(self.world.kernel.command(PLUGIN, "change", Some(input))).unwrap();
        let message = {
            let mut news = fake::lock(&self.world.news);
            let index = news.iter().position(|item| matches!(item, News::WidgetUpdate { .. })).unwrap();
            news.remove(index)
        };
        let News::WidgetUpdate { plugin, instance, expected_revision, patch } = message else { unreachable!() };
        self.bridge.receive_widget_update(&plugin, &instance, expected_revision, patch, cx);
    }

    pub(super) fn layout(&self, cx: &mut App, edit: impl FnOnce(&mut Saved)) {
        let desktop = self.bridge.desktop().unwrap();
        let mut visible = snapshot(&desktop, cx);
        edit(&mut visible);
        let deed = if desktop.read(cx).cards() == &visible.cards {
            DesktopDeed::Set(visible.settings)
        } else {
            DesktopDeed::Changed(visible.cards.clone())
        };
        desktop.update(cx, |desk, cx| desk.set(visible.settings, visible.cards, cx));
        self.bridge.desktop_told(deed, cx);
    }

    pub(super) fn hold(&self, cx: &mut App, edit: fn(&mut Saved)) -> impl FnOnce(&mut App) + use<> {
        let desktop = self.bridge.desktop().unwrap();
        let mut visible = snapshot(&desktop, cx);
        edit(&mut visible);
        desktop.update(cx, |desk, cx| desk.set(visible.settings, visible.cards.clone(), cx));
        let job = self.bridge.desktop.borrow_mut().as_mut().unwrap().state
            .observe(visible, self.store.as_ref(), Some(&self.world.kernel)).unwrap();
        let (bridge, store) = (self.bridge.clone(), self.store.clone());
        move |cx| bridge.dispatch_desktop(&desktop, job, store, cx)
    }

    pub(super) fn hold_layout(&self, cx: &App) -> Job {
        let visible = self.visible(cx);
        let job = self.bridge.desktop.borrow_mut().as_mut().unwrap().state
            .observe(visible, self.store.as_ref(), Some(&self.world.kernel)).unwrap();
        assert!(matches!(job.edit, super::Edit::Layout(..)));
        job
    }

    pub(super) fn hold_card(&self, cx: &mut App, submit: impl FnOnce(&mut App)) -> Job {
        {
            let mut desks = self.bridge.desktop.borrow_mut();
            let state = &mut desks.as_mut().unwrap().state;
            assert!(!state.writing);
            state.writing = true;
        }
        submit(cx);
        let visible = self.visible(cx);
        let mut desks = self.bridge.desktop.borrow_mut();
        let state = &mut desks.as_mut().unwrap().state;
        state.writing = false;
        let job = state.next(&visible, None).unwrap();
        assert!(matches!(job.edit, super::Edit::Card(_)));
        job
    }

    pub(super) fn write_waiting(
        &self,
        job: &mut Job,
        current: &Saved,
        proposed: &Saved,
        waiting: impl FnOnce(),
    ) -> Result<DesktopSave, String> {
        let store = self.store.as_ref();
        let kernel = self.bridge.kernel().unwrap();
        let original = job.original.clone();
        let (send, entered) = mpsc::channel();
        *fake::lock(&store.entered) = Some(send);
        std::thread::scope(|scope| {
            let (acquired, ready) = mpsc::channel();
            let (release, wait) = mpsc::channel();
            let holding = scope.spawn(move || store.kept.edit(|parts| {
                let locked: Saved = serde_json::from_value(parts["desktop"].clone()).unwrap();
                acquired.send(locked).unwrap();
                wait.recv_timeout(Duration::from_secs(5)).unwrap();
                Ok(())
            }));
            assert_eq!(&ready.recv_timeout(Duration::from_secs(5)).unwrap(), current);
            let writer = scope.spawn(|| job.commit(store, Some(&kernel)));
            let sent = entered.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(sent, (original, proposed.clone()));
            waiting();
            assert!(!writer.is_finished());
            release.send(()).unwrap();
            holding.join().unwrap().unwrap();
            writer.join().unwrap()
        })
    }

    pub(super) fn visible(&self, cx: &App) -> Saved {
        snapshot(&self.bridge.desktop().unwrap(), cx)
    }

    pub(super) fn confirmed(&self) -> Saved {
        self.bridge.desktop.borrow().as_ref().unwrap().state.confirmed.clone().unwrap()
    }

    pub(super) fn external_edit(&self, before: &Saved, saved: &Saved) {
        assert_eq!(self.store.desk.set_desktop_from(before, saved), Ok(DesktopSave::Saved));
        assert_eq!(self.store.writes.swap(0, SeqCst), 1);
    }

    pub(super) fn external(&self, saved: &Saved) {
        self.store.desk.set_desktop(saved).unwrap();
        assert_eq!(self.store.writes.swap(0, SeqCst), 1);
    }

    pub(super) fn fail_next(&self) {
        self.store.fail.store(true, SeqCst);
    }

    pub(super) fn fail_raw(&self) {
        self.store.fail_raw.store(true, SeqCst);
    }

    pub(super) fn fail_read(&self) {
        self.fail_reads(0, 1);
    }

    pub(super) fn fail_layout(&self) {
        self.store.fail_layout.store(true, SeqCst);
    }

    pub(super) fn fail_reads(&self, after: usize, count: usize) {
        let start = self.reads() + after;
        *fake::lock(&self.store.unreadable) = start..start + count;
    }

    pub(super) fn reads(&self) -> usize {
        self.store.reads.load(SeqCst)
    }

    pub(super) fn stored(&self, calls: &[Receipt], writes: usize, expected: &Saved) {
        assert_eq!(std::mem::take(&mut *fake::lock(&self.store.calls)), calls);
        assert_eq!(self.store.writes.swap(0, SeqCst), writes);
        assert_eq!(self.store.desk.desktop(), (expected.clone(), None));
        let again = Preferences::open(self.world.home.path().join("settings.json")).0;
        assert_eq!(Desk::new(again).desktop(), (expected.clone(), None));
    }

    pub(super) fn check(&self, cx: &mut TestAppContext, calls: &[Receipt], writes: usize, expected: &Saved) {
        cx.run_until_parked();
        self.stored(calls, writes, expected);
        assert_eq!(&cx.read(|cx| self.visible(cx)), expected);
    }

    pub(super) fn close(self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}
