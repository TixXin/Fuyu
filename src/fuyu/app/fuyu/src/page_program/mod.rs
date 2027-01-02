#[cfg(windows)]
pub(crate) mod win;

use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{Kernel, Plugin, Preferences, Source, Status};
use app_market::{
    page::{self, Trial},
    program::{Failure, Phase, Runtime, State, Usage},
};
use app_shell_settings::{NodeFailure, NodeTask, PAGE_PLUGINS, PageFiles, PageProgram as Shown};
use app_system_net::Net;
use tokio::{runtime::Handle, sync::mpsc};

use crate::{market::node::failure, places};

const ASKED: &str = "FUYU_NEXT_PAGE";
const SETTLES: Duration = Duration::from_secs(60);
const STEPS_WAITING: usize = 128;
const ENDS_WITHIN: Duration = Duration::from_secs(3);
const LOOK_AGAIN: Duration = Duration::from_millis(50);

pub type Slot = Arc<OnceLock<PageProgram>>;

#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    At { have: u64, all: u64 },
    Done(Result<(), NodeFailure>),
}

#[derive(Clone)]
enum Origin {
    Given(PathBuf),
    Kept { runtime: Runtime, on: Handle },
    #[cfg(test)]
    Controlled(Controlled),
}

#[cfg(test)]
type ControlledDone = tokio::sync::watch::Sender<Option<Result<(), NodeFailure>>>;

#[cfg(test)]
#[derive(Clone)]
pub(crate) struct Controlled {
    program: PathBuf,
    ready: Arc<std::sync::Mutex<Option<PathBuf>>>,
    state: tokio::sync::watch::Sender<Option<(u64, u64)>>,
    done: Arc<std::sync::Mutex<ControlledDone>>,
    on: Handle,
}

#[cfg(test)]
impl Controlled {
    pub(crate) fn new(program: PathBuf, on: &Handle) -> (PageProgram, Self) {
        let ctrl = Self {
            program,
            ready: Arc::default(),
            state: tokio::sync::watch::channel(None).0,
            done: Arc::new(std::sync::Mutex::new(tokio::sync::watch::channel(None).0)),
            on: on.clone(),
        };
        let page_program = PageProgram { from: Origin::Controlled(ctrl.clone()), in_use: Arc::default(), on_change: None };
        (page_program, ctrl)
    }

    pub(crate) fn watchers(&self) -> usize {
        self.done.lock().unwrap().receiver_count()
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.done.lock().unwrap().is_closed()
    }

    pub(crate) fn progress(&self, have: u64, all: u64) {
        self.state.send_replace(Some((have, all)));
    }

    pub(crate) fn finish(&self, result: Result<(), NodeFailure>) {
        if result.is_ok() {
            *self.ready.lock().unwrap() = Some(self.program.clone());
        }
        self.done.lock().unwrap().send_replace(Some(result));
    }

    pub(crate) fn reset(&self) {
        *self.ready.lock().unwrap() = None;
        self.state.send_replace(None);
        *self.done.lock().unwrap() = tokio::sync::watch::channel(None).0;
    }

    fn subscribe(&self) -> tokio::sync::watch::Receiver<Option<Result<(), NodeFailure>>> {
        let mut slot = self.done.lock().unwrap();
        if slot.is_closed() {
            *slot = tokio::sync::watch::channel(None).0;
        }
        slot.subscribe()
    }
}

#[derive(Clone)]
pub struct PageProgram {
    from: Origin,
    in_use: Arc<AtomicUsize>,
    on_change: Option<Arc<dyn Fn() + Send + Sync>>,
}

pub struct InUse {
    program: PageProgram,
    committed: bool,
}

impl Drop for InUse {
    fn drop(&mut self) {
        if self.program.in_use.fetch_sub(1, Ordering::AcqRel) == 1 {
            if self.committed {
                self.program.keeps_up();
            }
            self.program.notify_change();
        }
    }
}

fn state_mark(state: &State) -> (bool, bool, Option<String>) {
    match state {
        State::Downloading(at) => (true, at.have > 0, None),
        State::Ready(program) => (false, false, Some(program.version.clone())),
        State::Missing | State::Broken(_) => (false, false, None),
    }
}

fn watch_state(
    mut state: tokio::sync::watch::Receiver<State>,
    on_change: Arc<dyn Fn() + Send + Sync>,
    on: &Handle,
) {
    let mut last = state_mark(&state.borrow_and_update());
    on.spawn(async move {
        while state.changed().await.is_ok() {
            let next = state_mark(&state.borrow_and_update());
            if next != last {
                last = next;
                on_change();
            }
        }
    });
}

fn is_trusted(plugin: &Plugin) -> bool {
    plugin.official || matches!(plugin.source, Source::Developer(_))
}

fn uses_page(plugin: &Plugin, paged: &BTreeSet<String>) -> bool {
    is_trusted(plugin)
        && app_kernel::supports_runtime(plugin.runtime)
        && !matches!(plugin.status, Status::Off { .. } | Status::NotNeeded)
        && plugin.manifest.as_ref().is_some_and(|manifest| {
            manifest.points.iter().any(|point| {
                matches!(point.native_page(), Ok(Some(_)))
                    && point.native_page_fits().is_ok()
                    && (!point.page_by_choice() || paged.contains(plugin.id.as_ref()))
            })
        })
}

fn asked() -> Result<Option<Result<PathBuf, Trial>>, String> {
    let path = std::env::var_os(ASKED).map(PathBuf::from).filter(|path| places::BESIDE_THE_INSTALLED && path.is_absolute());
    let Some(path) = path else { return Ok(None) };
    if path.extension().is_none_or(|kind| kind != "json") {
        return Ok(Some(Ok(path)));
    }
    let file = std::fs::read(&path).map_err(|error| error.to_string())?;
    Trial::read(&file).map(|trial| Some(Err(trial)))
}

impl PageProgram {
    pub fn given(program: PathBuf) -> Self {
        Self { from: Origin::Given(program), in_use: Arc::default(), on_change: None }
    }

    fn notify_change(&self) {
        if let Some(tell) = &self.on_change {
            tell();
        }
    }

    pub fn open(
        kernel: &Arc<Kernel>,
        net: Option<Net>,
        data: &Path,
        kept: &Preferences,
        on: &Handle,
        on_change: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Option<Self>, String> {
        let trial = match asked()? {
            Some(Ok(program)) => return Ok(Some(Self::given(program))),
            Some(Err(trial)) => Some(trial),
            None => None,
        };
        let Some(net) = net else { return Ok(None) };
        let in_use = Arc::<AtomicUsize>::default();
        let usage = {
            let (kernel, kept, in_use) = (Arc::downgrade(kernel), kept.clone(), Arc::clone(&in_use));
            move || {
                let paged = kept.read(PAGE_PLUGINS).0;
                let plugins = kernel.upgrade().map(|kernel| kernel.plugins()).unwrap_or_default();
                Usage {
                    installed: plugins.iter().filter(|plugin| uses_page(plugin, &paged)).count(),
                    running: in_use.load(Ordering::Acquire) > 0,
                    ..Usage::default()
                }
            }
        };
        let Some(runtime) = page::open(data, net, usage, trial).map_err(|why| why.to_string())? else { return Ok(None) };
        watch_state(runtime.subscribe(), Arc::clone(&on_change), on);
        let program = Self { from: Origin::Kept { runtime: runtime.clone(), on: on.clone() }, in_use, on_change: Some(on_change) };
        let later = program.clone();
        on.spawn(async move {
            if let Err(why) = runtime.refresh().await {
                log::warn!("the page program: {why}");
            }
            tokio::time::sleep(SETTLES).await;
            later.keeps_up();
        });
        Ok(Some(program))
    }

    pub fn lets(&self, plugin: &Plugin) -> bool {
        #[cfg(test)]
        if matches!(self.from, Origin::Controlled(_)) {
            return true;
        }
        matches!(self.from, Origin::Given(_)) || is_trusted(plugin)
    }

    pub fn ready(&self) -> Option<PathBuf> {
        match &self.from {
            Origin::Given(program) => Some(program.clone()),
            Origin::Kept { runtime, .. } => runtime.active().map(|program| program.path),
            #[cfg(test)]
            Origin::Controlled(ctrl) => ctrl.ready.lock().unwrap().clone(),
        }
    }

    pub fn bytes(&self) -> u64 {
        match &self.from {
            Origin::Given(_) => 0,
            Origin::Kept { runtime, .. } => runtime.package().size,
            #[cfg(test)]
            Origin::Controlled(_) => 10 << 20,
        }
    }

    pub fn take(&self, program: &Path) -> io::Result<InUse> {
        if self.in_use.fetch_add(1, Ordering::AcqRel) == 0 {
            self.notify_change();
        }
        let mut held = InUse { program: self.clone(), committed: false };
        if let Origin::Kept { runtime, .. } = &self.from {
            runtime.verify_launch(program).map_err(io::Error::other)?;
        }
        held.committed = true;
        Ok(held)
    }

    pub fn fetch(&self) -> mpsc::Receiver<Fetched> {
        let (tell, told) = mpsc::channel(STEPS_WAITING);
        match &self.from {
            Origin::Given(_) => drop(tell.try_send(Fetched::Done(Ok(())))),
            #[cfg(test)]
            Origin::Controlled(ctrl) => {
                let ctrl = ctrl.clone();
                let mut done = ctrl.subscribe();
                let mut state = ctrl.state.subscribe();
                ctrl.on.spawn(async move {
                    if let Some((have, all)) = *state.borrow_and_update() {
                        _ = tell.try_send(Fetched::At { have, all });
                    }
                    loop {
                        let result = *done.borrow_and_update();
                        if let Some(result) = result {
                            _ = tell.send(Fetched::Done(result)).await;
                            return;
                        }
                        tokio::select! {
                            biased;
                            _ = tell.closed() => return,
                            changed = done.changed() => if changed.is_err() { return; },
                            Ok(()) = state.changed() => {
                                if let Some((have, all)) = *state.borrow_and_update() {
                                    _ = tell.try_send(Fetched::At { have, all });
                                }
                            }
                        }
                    }
                });
            }
            Origin::Kept { runtime, on } => {
                let runtime = runtime.clone();
                on.spawn(async move {
                    let mut state = runtime.subscribe();
                    let mut work = std::pin::pin!(runtime.prepare());
                    let mut last = None;
                    if let State::Downloading(at) = state.borrow_and_update().clone()
                        && matches!(at.phase, Phase::Download(_))
                    {
                        last = Some(at.have * 100 / at.all.max(1));
                        _ = tell.try_send(Fetched::At { have: at.have, all: at.all });
                    }
                    let result = loop {
                        tokio::select! {
                            biased;
                            _ = tell.closed() => return,
                            result = &mut work => break result,
                            changed = state.changed() => {
                                if changed.is_err() {
                                    break Err(Failure::Cancelled);
                                }
                                let State::Downloading(at) = state.borrow_and_update().clone() else { continue };
                                let step = at.have * 100 / at.all.max(1);
                                if matches!(at.phase, Phase::Download(_)) && last.replace(step) != Some(step) {
                                    _ = tell.try_send(Fetched::At { have: at.have, all: at.all });
                                }
                            }
                        }
                    };
                    if let Err(why) = &result {
                        log::warn!("the page program did not come: {why}");
                    }
                    _ = tell.send(Fetched::Done(result.map(drop).map_err(failure))).await;
                });
            }
        }
        told
    }

    pub fn goes_back(&self) -> NodeTask<()> {
        let Origin::Kept { runtime, on } = &self.from else { return Box::pin(async { Err(NodeFailure::Missing) }) };
        let runtime = runtime.clone();
        let work = on.spawn(async move {
            let since = tokio::time::Instant::now();
            loop {
                match runtime.rollback().await {
                    Err(Failure::Busy) if since.elapsed() < ENDS_WITHIN => tokio::time::sleep(LOOK_AGAIN).await,
                    Ok(program) => {
                        log::warn!("the page program did not start, so {} is used again", program.version);
                        return Ok(());
                    }
                    Err(why) => return Err(failure(why)),
                }
            }
        });
        Box::pin(async move { work.await.unwrap_or(Err(NodeFailure::Worker)) })
    }

    fn keeps_up(&self) {
        let Origin::Kept { runtime, on } = &self.from else { return };
        let runtime = runtime.clone();
        let on_change = self.on_change.clone();
        on.spawn(async move {
            match runtime.keep_up().await {
                Ok(()) => {
                    if let Some(tell) = &on_change {
                        tell();
                    }
                }
                Err(Failure::Missing | Failure::NoPlugins | Failure::Busy | Failure::Cancelled) => {}
                Err(why) => log::warn!("the page program was not brought up to date: {why}"),
            }
        });
    }
}

pub struct ForSettings(pub Slot);

impl Shown for ForSettings {
    fn lets(&self, plugin: &Plugin) -> bool {
        self.0.get().is_some_and(|program| program.lets(plugin))
    }

    fn files(&self) -> NodeTask<PageFiles> {
        let Some(PageProgram { from: Origin::Kept { runtime, on }, .. }) = self.0.get() else { return Box::pin(async { Err(NodeFailure::Missing) }) };
        let runtime = runtime.clone();
        let work = on.spawn(async move {
            let bytes = runtime.cached_bytes().await.map_err(failure)?;
            let usage = runtime.usage().await.map_err(failure)?;
            Ok(PageFiles {
                version: runtime.active().map(|program| program.version),
                bytes,
                users: usage.installed,
                is_running: usage.running,
                is_downloading: matches!(runtime.status(), State::Downloading(_)),
            })
        });
        Box::pin(async move { work.await.unwrap_or(Err(NodeFailure::Worker)) })
    }

    fn remove(&self) -> NodeTask<()> {
        let Some(PageProgram { from: Origin::Kept { runtime, on }, .. }) = self.0.get() else { return Box::pin(async { Err(NodeFailure::Missing) }) };
        let runtime = runtime.clone();
        let work = on.spawn(async move {
            runtime.remove().await.map_err(failure)?;
            #[cfg(windows)]
            drop(tokio::task::spawn_blocking(win::take_down_all).await);
            Ok(())
        });
        Box::pin(async move { work.await.unwrap_or(Err(NodeFailure::Worker)) })
    }
}

#[cfg(test)]
mod tests {
    use fuyu_api::{Manifest, PAGE_NSH, PluginRuntime};
    use serde_json::json;

    use super::*;

    fn native_plugin(id: &str, official: bool, source: Source, status: Status, nsh: Option<&str>, choice: bool) -> Plugin {
        let mut point = json!({
            "kind": "plugin-window/v1",
            "id": "board",
            "title": { "zh": "板", "en": "Board" },
            "native_page": "assets/board/main.js",
        });
        if let Some(nsh) = nsh {
            point["nsh"] = json!(nsh);
        }
        if choice {
            point["page_by_choice"] = json!(true);
        }
        let manifest: Manifest = serde_json::from_value(json!({
            "id": id,
            "version": "1.0.0",
            "license": "MIT",
            "title": { "zh": "甲", "en": "A" },
            "summary": { "zh": "甲", "en": "A" },
            "icon": "assets/icon.svg",
            "categories": ["tools"],
            "points": [point],
        })).unwrap();
        Plugin {
            runtime: PluginRuntime::Rust, id: id.into(), version: "1.0.0".into(), official, source, since: 1,
            manifest: Some(Arc::new(manifest)), folder: PathBuf::new(), status, slowed: false,
        }
    }

    #[test]
    fn only_official_plugins_and_ones_being_developed_get_a_native_page() {
        let plugin = |official, source| Plugin {
            runtime: PluginRuntime::Rust, id: "@a/one".into(), version: "1.0.0".into(), official, source, since: 1,
            manifest: None, folder: PathBuf::new(), status: Status::Running, slowed: false,
        };
        assert!(is_trusted(&plugin(true, Source::Official)) && is_trusted(&plugin(false, Source::Developer("/p".into()))));
        assert!(!is_trusted(&plugin(false, Source::Market)) && !is_trusted(&plugin(false, Source::File)));
        assert!(!uses_page(&plugin(true, Source::Official), &BTreeSet::new()));
    }

    #[test]
    fn uses_page_excludes_mismatched_nsh_and_inactive_plugins() {
        let paged = BTreeSet::from(["@fuyu/opt".to_owned()]);
        assert!(uses_page(&native_plugin("@fuyu/ok", true, Source::Official, Status::Running, Some(PAGE_NSH), false), &paged));
        assert!(uses_page(&native_plugin("@fuyu/opt", true, Source::Official, Status::Running, Some(PAGE_NSH), true), &paged));
        assert!(!uses_page(&native_plugin("@fuyu/opt", true, Source::Official, Status::Running, Some(PAGE_NSH), true), &BTreeSet::new()));
        assert!(!uses_page(&native_plugin("@fuyu/old", true, Source::Official, Status::Running, Some("0.1.0"), false), &paged));
        assert!(!uses_page(&native_plugin("@fuyu/new", true, Source::Official, Status::Running, Some("99.0.0"), false), &paged));
        assert!(!uses_page(&native_plugin("@fuyu/opt", true, Source::Official, Status::Running, Some("0.1.0"), true), &paged));
        assert!(!uses_page(&native_plugin("@fuyu/idle", true, Source::Official, Status::NotNeeded, Some(PAGE_NSH), false), &paged));
        assert!(!uses_page(&native_plugin("@fuyu/off", true, Source::Official, Status::Off { why: None }, Some(PAGE_NSH), false), &paged));
    }

    #[test]
    fn take_and_drop_notify_on_zero_to_one_and_one_to_zero_transitions() {
        let notices = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&notices);
        let program = PageProgram {
            from: Origin::Given(PathBuf::from("page")),
            in_use: Arc::default(),
            on_change: Some(Arc::new(move || { count.fetch_add(1, Ordering::SeqCst); })),
        };
        let first = program.take(Path::new("page")).unwrap();
        assert_eq!(notices.load(Ordering::SeqCst), 1);
        let second = program.take(Path::new("page")).unwrap();
        assert_eq!(notices.load(Ordering::SeqCst), 1);
        drop(first);
        assert_eq!(notices.load(Ordering::SeqCst), 1);
        drop(second);
        assert_eq!(notices.load(Ordering::SeqCst), 2);

        let committed = program.take(Path::new("page")).unwrap();
        assert_eq!(notices.load(Ordering::SeqCst), 3);
        program.in_use.fetch_add(1, Ordering::AcqRel);
        let uncommitted = InUse { program: program.clone(), committed: false };
        drop(committed);
        assert_eq!(notices.load(Ordering::SeqCst), 3);
        drop(uncommitted);
        assert_eq!(notices.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn watch_state_notifies_on_download_first_bytes_cancel_and_ready_without_chunk_spam() {
        use app_market::program::{Program, Progress};

        let notices = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&notices);
        let (tx, rx) = tokio::sync::watch::channel(State::Missing);
        watch_state(rx, Arc::new(move || { count.fetch_add(1, Ordering::SeqCst); }), &Handle::current());

        tx.send_replace(State::Downloading(Progress { phase: Phase::Waiting, have: 0, all: 100 }));
        tokio::task::yield_now().await;
        assert_eq!(notices.load(Ordering::SeqCst), 1);

        tx.send_replace(State::Downloading(Progress { phase: Phase::Download("s".into()), have: 20, all: 100 }));
        tokio::task::yield_now().await;
        assert_eq!(notices.load(Ordering::SeqCst), 2);

        tx.send_replace(State::Downloading(Progress { phase: Phase::Download("s".into()), have: 80, all: 100 }));
        tokio::task::yield_now().await;
        assert_eq!(notices.load(Ordering::SeqCst), 2);

        tx.send_replace(State::Missing);
        tokio::task::yield_now().await;
        assert_eq!(notices.load(Ordering::SeqCst), 3);

        tx.send_replace(State::Ready(Program { path: PathBuf::from("p"), version: "0.1.0".into(), protocol: 1 }));
        tokio::task::yield_now().await;
        assert_eq!(notices.load(Ordering::SeqCst), 4);
    }
}
