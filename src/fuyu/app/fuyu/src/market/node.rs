use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};

use app_market::node::{Failure, Phase, State};
use app_shell_settings::{
    NodeCache, NodeFailure, NodeManager, NodePackage, NodePhase, NodePreparation, NodeSnapshot, NodeTask,
};
use fuyu_api::PluginRuntime;

use super::Stall;

pub(crate) fn failure(why: Failure) -> NodeFailure {
    match why {
        Failure::Unsupported => NodeFailure::Unsupported,
        Failure::InvalidTable | Failure::Unpinned(_) => NodeFailure::Unpinned,
        Failure::Revoked(_) => NodeFailure::Revoked,
        Failure::Busy => NodeFailure::Busy,
        Failure::Cancelled => NodeFailure::Cancelled,
        Failure::Missing | Failure::NoPlugins | Failure::NoPrevious => NodeFailure::Missing,
        Failure::Network(_) | Failure::Status(_) | Failure::Range => NodeFailure::Network,
        Failure::Size | Failure::ArchiveHash | Failure::Archive => NodeFailure::Archive,
        Failure::Program | Failure::Signature | Failure::Handshake => NodeFailure::Program,
        Failure::DiskFull => NodeFailure::DiskFull,
        Failure::BadPath | Failure::Disk(_) => NodeFailure::Disk,
        Failure::Worker(_) => NodeFailure::Worker,
    }
}

fn archive_target(archive: &Path) -> Option<&str> {
    let name = archive.file_name()?.to_str()?.strip_prefix("node-v")?;
    let (version, file) = name.split_once('-')?;
    semver::Version::parse(version).ok()?;
    let (target, extension) = file.split_once('.')?;
    let (os, arch) = target.split_once('-')?;
    if !matches!((os, extension), ("win", "zip") | ("darwin" | "linux", "tar.xz" | "tar.gz")) {
        return None;
    }
    (!arch.is_empty() && arch.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(target)
}

fn import_failure(why: Failure, archive: &Path, expected: Option<&str>) -> NodeFailure {
    if matches!(why, Failure::Size | Failure::ArchiveHash)
        && let (Some(found), Some(expected)) = (archive_target(archive), expected)
        && found != expected
    {
        return NodeFailure::WrongTarget;
    }
    failure(why)
}

fn phase(state: State) -> NodePhase {
    match state {
        State::Missing => NodePhase::Missing,
        State::Ready(_) => NodePhase::Ready,
        State::Broken(why) => NodePhase::Failed(failure(why)),
        State::Downloading(at) => match at.phase {
            Phase::Waiting => NodePhase::Waiting,
            Phase::Download(_) => NodePhase::Downloading { have: at.have, all: at.all },
            Phase::Import => NodePhase::Importing,
            Phase::Verify => NodePhase::Verifying,
            Phase::Extract => NodePhase::Extracting,
        },
    }
}

fn preparation(runtime: PluginRuntime, state: Option<State>, retrying: bool) -> Option<NodePreparation> {
    if runtime != PluginRuntime::Node {
        return None;
    }
    let mut item = NodePreparation { retrying, ..NodePreparation::default() };
    match state {
        Some(State::Missing | State::Downloading(_)) => item.preparing = true,
        Some(State::Broken(why)) => item.failure = Some(failure(why)),
        Some(State::Ready(_)) | None if !retrying => return None,
        _ => {}
    }
    Some(item)
}

impl Stall {
    fn node_task<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T, NodeFailure>> + Send + 'static,
    ) -> NodeTask<T> {
        let task = self.runtime.spawn(work);
        Box::pin(async move {
            task.await.map_err(|error| {
                if error.is_cancelled() { NodeFailure::Cancelled } else { NodeFailure::Worker }
            })?
        })
    }
}

impl NodeManager for Stall {
    fn snapshot(&self) -> NodeSnapshot {
        let package = self.market.node_package().ok().map(|pin| NodePackage {
            target: pin.target.to_owned(),
            version: pin.version.clone(),
            file: pin.file.clone(),
            bytes: pin.size,
        });
        let state = self.market.node_status();
        let active_version = match &state {
            State::Ready(program) => Some(program.version.clone()),
            State::Downloading(_) => self.market.node_program().map(|program| program.version),
            _ => None,
        };
        NodeSnapshot { package, phase: phase(state), active_version }
    }

    fn preparations(&self) -> BTreeMap<String, NodePreparation> {
        self.market.shelf().items.into_iter().filter_map(|item| {
            let progress = preparation(item.runtime, item.node, item.retrying)?;
            Some((item.id, progress))
        }).collect()
    }

    fn cache(&self) -> NodeTask<NodeCache> {
        let market = Arc::clone(&self.market);
        self.node_task(async move {
            let cache = market.node_cache().await.map_err(failure)?;
            Ok(NodeCache { bytes: cache.bytes, installed: cache.installed, removable: cache.removable })
        })
    }

    fn prepare(&self) -> NodeTask<String> {
        let market = Arc::clone(&self.market);
        self.node_task(async move {
            market.prepare_node_now().await.map(|active| active.version).map_err(failure)
        })
    }

    fn import(&self, archive: PathBuf) -> NodeTask<String> {
        let market = Arc::clone(&self.market);
        self.node_task(async move {
            market.import_node(&archive).await.map(|active| active.version).map_err(|why| {
                import_failure(why, &archive, market.node_package().ok().map(|pin| pin.target))
            })
        })
    }

    fn remove(&self, cache: &NodeCache) -> NodeTask<()> {
        if !cache.removable {
            return Box::pin(async { Err(NodeFailure::Busy) });
        }
        let market = Arc::clone(&self.market);
        self.node_task(async move { market.remove_node().await.map_err(failure) })
    }
}

#[cfg(test)]
mod tests {
    use app_market::node::Progress;

    use super::*;

    fn during(phase: Phase) -> State {
        State::Downloading(Progress { phase, have: 13, all: 45 })
    }

    #[test]
    fn progress_keeps_each_step_and_hides_the_download_source() {
        assert_eq!(phase(State::Missing), NodePhase::Missing);
        assert_eq!(phase(during(Phase::Waiting)), NodePhase::Waiting);
        assert_eq!(phase(during(Phase::Download("private".into()))), NodePhase::Downloading { have: 13, all: 45 });
        assert_eq!(phase(during(Phase::Import)), NodePhase::Importing);
        assert_eq!(phase(during(Phase::Verify)), NodePhase::Verifying);
        assert_eq!(phase(during(Phase::Extract)), NodePhase::Extracting);
        assert_eq!(phase(State::Broken(Failure::Disk("private".into()))), NodePhase::Failed(NodeFailure::Disk));
    }

    #[test]
    fn only_rejected_archives_use_the_official_name_as_a_target_hint() {
        let win = Path::new("node-v1.2.3-win-arm64.zip");
        let mac = Path::new("node-v1.2.3-darwin-x64.tar.xz");
        let on_win = |why, path| import_failure(why, path, Some("win-arm64"));
        assert_eq!(on_win(Failure::Size, mac), NodeFailure::WrongTarget);
        assert_eq!(import_failure(Failure::ArchiveHash, win, Some("win-x64")), NodeFailure::WrongTarget);
        assert_eq!(on_win(Failure::ArchiveHash, win), NodeFailure::Archive);
        assert_eq!(on_win(Failure::Size, Path::new("离线包.zip")), NodeFailure::Archive);
        assert_eq!(on_win(Failure::Size, Path::new("node-v1.2.3-user-copy.zip")), NodeFailure::Archive);
        assert_eq!(on_win(Failure::DiskFull, mac), NodeFailure::DiskFull);
        assert_eq!(on_win(Failure::Busy, mac), NodeFailure::Busy);
        assert_eq!(on_win(Failure::Worker("private".into()), mac), NodeFailure::Worker);
    }

    #[test]
    fn a_rust_retry_never_inherits_a_node_failure_or_shared_progress() {
        let failed = Some(State::Broken(Failure::Network("private".into())));
        assert_eq!(preparation(PluginRuntime::Rust, failed.clone(), true), None);
        assert_eq!(preparation(PluginRuntime::Rust, Some(during(Phase::Extract)), false), None);
        assert_eq!(preparation(PluginRuntime::Node, None, false), None);
        assert_eq!(preparation(PluginRuntime::Node, failed, false), Some(NodePreparation {
            preparing: false, retrying: false, failure: Some(NodeFailure::Network),
        }));
        assert_eq!(preparation(PluginRuntime::Node, Some(during(Phase::Verify)), true), Some(NodePreparation {
            preparing: true, retrying: true, failure: None,
        }));
    }

    #[tokio::test]
    async fn settings_work_without_listings_and_both_cache_checks_must_allow_removal() {
        use std::{fs, sync::atomic::{AtomicBool, Ordering}};

        use app_kernel::Preferences;
        use app_market::market::{Market, Place, Setup};
        use app_shell_settings::{Desk, Source};
        use app_system_net::{DataFolder, Net};
        use tokio::runtime::Handle;

        let world = crate::offer::fake::World::new();
        let home = world.home.path();
        let desk = Desk::new(Preferences::open(home.join("settings.json")).0);
        let sources = Arc::new(DataFolder(Arc::new(|_| PathBuf::new())));
        let market = Market::open(Setup {
            kernel: Arc::clone(&world.kernel),
            net: Net::new("offline-test", sources, Arc::new(|_| {})),
            data: home,
            place: Place::default(),
            version: "1.0.0",
            now: || 0,
            locale: Box::new(|| "zh".into()),
            tell: Box::new(|| {}),
        }).unwrap();
        desk.market_ready(Arc::new(Stall { market: Arc::clone(&market), runtime: Handle::current() }));
        let manager = desk.node_manager().unwrap();
        assert!(manager.preparations().is_empty());
        if market.node_package() == Err(Failure::Unsupported) {
            assert_eq!(manager.snapshot().phase, NodePhase::Failed(NodeFailure::Unsupported));
            assert_eq!(manager.cache().await, Err(NodeFailure::Unsupported));
            return;
        }
        let running = Arc::new(AtomicBool::new(false));
        let used = Arc::clone(&running);
        market.connect_node(move || used.load(Ordering::SeqCst)).await.unwrap();
        let snapshot = manager.snapshot();
        let pin = market.node_package().unwrap();
        assert_eq!(snapshot.phase, NodePhase::Missing);
        assert_eq!(snapshot.package.unwrap().file, pin.file);
        let wrong = home.join("node-v1.2.3-linux-x64.tar.xz");
        fs::write(&wrong, b"wrong target").unwrap();
        assert_eq!(manager.import(wrong).await, Err(NodeFailure::WrongTarget));
        let damaged = home.join(&pin.file);
        fs::write(&damaged, b"cut off").unwrap();
        assert_eq!(manager.import(damaged).await, Err(NodeFailure::Archive));
        assert_eq!(manager.snapshot().phase, NodePhase::Failed(NodeFailure::Archive));
        let part = home.join("runtime").join(format!(".fuyu-node-{}.part", "a".repeat(64)));
        fs::write(&part, b"partial").unwrap();
        let clear = manager.cache().await.unwrap();
        assert!(clear.removable);
        running.store(true, Ordering::SeqCst);
        assert_eq!(manager.remove(&clear).await, Err(NodeFailure::Busy));
        let held = manager.cache().await.unwrap();
        running.store(false, Ordering::SeqCst);
        assert_eq!(manager.remove(&held).await, Err(NodeFailure::Busy));
        assert_eq!(fs::read(&part).unwrap(), b"partial");
        manager.remove(&manager.cache().await.unwrap()).await.unwrap();
        assert_eq!(manager.snapshot().phase, NodePhase::Missing);
        assert_eq!(manager.cache().await.unwrap().bytes, 0);
        world.kernel.close().await;
    }
}
