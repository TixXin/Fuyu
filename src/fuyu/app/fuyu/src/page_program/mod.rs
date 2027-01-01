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
}

#[derive(Clone)]
pub struct PageProgram {
    from: Origin,
    in_use: Arc<AtomicUsize>,
}

pub struct InUse(PageProgram);

impl Drop for InUse {
    fn drop(&mut self) {
        if self.0.in_use.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.keeps_up();
        }
    }
}

fn is_trusted(plugin: &Plugin) -> bool {
    plugin.official || matches!(plugin.source, Source::Developer(_))
}

fn uses_page(plugin: &Plugin, paged: &BTreeSet<String>) -> bool {
    is_trusted(plugin)
        && !matches!(plugin.status, Status::Off { .. })
        && plugin.manifest.as_ref().is_some_and(|manifest| {
            manifest.points.iter().any(|point| {
                matches!(point.native_page(), Ok(Some(_))) && (!point.page_by_choice() || paged.contains(plugin.id.as_ref()))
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
        Self { from: Origin::Given(program), in_use: Arc::default() }
    }

    pub fn open(kernel: &Arc<Kernel>, net: Option<Net>, data: &Path, kept: &Preferences, on: &Handle) -> Result<Option<Self>, String> {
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
        let program = Self { from: Origin::Kept { runtime: runtime.clone(), on: on.clone() }, in_use };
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
        matches!(self.from, Origin::Given(_)) || is_trusted(plugin)
    }

    pub fn ready(&self) -> Option<PathBuf> {
        match &self.from {
            Origin::Given(program) => Some(program.clone()),
            Origin::Kept { runtime, .. } => runtime.active().map(|program| program.path),
        }
    }

    pub fn bytes(&self) -> u64 {
        match &self.from {
            Origin::Given(_) => 0,
            Origin::Kept { runtime, .. } => runtime.package().size,
        }
    }

    pub fn take(&self, program: &Path) -> io::Result<InUse> {
        self.in_use.fetch_add(1, Ordering::AcqRel);
        let held = InUse(self.clone());
        if let Origin::Kept { runtime, .. } = &self.from {
            runtime.verify_launch(program).map_err(io::Error::other)?;
        }
        Ok(held)
    }

    pub fn fetch(&self) -> mpsc::Receiver<Fetched> {
        let (tell, told) = mpsc::channel(STEPS_WAITING);
        match &self.from {
            Origin::Given(_) => drop(tell.try_send(Fetched::Done(Ok(())))),
            Origin::Kept { runtime, on } => {
                let runtime = runtime.clone();
                on.spawn(async move {
                    let mut state = runtime.subscribe();
                    let mut work = std::pin::pin!(runtime.prepare());
                    let mut last = None;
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
        on.spawn(async move {
            match runtime.keep_up().await {
                Ok(()) | Err(Failure::Missing | Failure::NoPlugins | Failure::Busy | Failure::Cancelled) => {}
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
            Ok(PageFiles { version: runtime.active().map(|program| program.version), bytes, users: usage.installed, is_running: usage.running })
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
    use fuyu_api::PluginRuntime;

    use super::*;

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
}
