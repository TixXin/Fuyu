mod wake;
#[cfg(windows)]
mod win;

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}},
};

use app_kernel::Which;
use app_system_net::DataFolder;

use super::*;
use crate::fake::{self, World};
use crate::market::{Hosts, Place, Setup};

fn setup(world: &World, told: Arc<AtomicUsize>) -> Setup<'_> {
    let sources = Arc::new(DataFolder(Arc::new(|_| PathBuf::new())));
    Setup {
        kernel: Arc::clone(&world.kernel),
        net: Net::new("offline-test", sources, Arc::new(|_| {})),
        data: world.home.path(),
        place: Place {
            folder: "http://127.0.0.1:1".into(),
            mirrors: Vec::new(),
            hosts: Hosts::AlsoThisMachine,
            ..Place::default()
        },
        version: "1.0.0",
        now: || 0,
        locale: Box::new(|| "zh".into()),
        tell: Box::new(move || {
            told.fetch_add(1, Ordering::SeqCst);
        }),
    }
}

#[tokio::test]
async fn reading_the_package_and_installing_rust_do_not_prepare_node() {
    let world = World::new();
    world.fakes.script("quiet", fake::quiet);
    world.kernel.start(Which::All).await;
    let market = Market::open(setup(&world, Arc::default())).unwrap();
    assert!(market.shelf().items.is_empty());
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows" | "macos", "x86_64" | "aarch64") => {
            market.connect_node(|| false).await.unwrap();
            let pin = market.node_package().unwrap();
            let os = if cfg!(windows) { "win" } else { "darwin" };
            let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
            let suffix = if cfg!(windows) { "zip" } else { "tar.xz" };
            assert_eq!(pin.target, format!("{os}-{arch}"));
            assert_eq!(pin.file, format!("node-v{}-{}.{suffix}", pin.version, pin.target));
            assert!(pin.size > 0);
            assert_eq!(market.node_status(), State::Missing);
            assert_eq!(market.node_cache().await.unwrap(), NodeCache { bytes: 0, installed: 0, removable: false });
        }
        _ => assert_eq!(market.node_package(), Err(Failure::Unsupported)),
    }
    let rust = world.package("@a/quiet", "1.0.0", "quiet", "");
    market.install_file(rust, false).await.unwrap();
    assert_eq!(world.kernel.plugins()[0].runtime, PluginRuntime::Rust);
    assert!(market.node_program().is_none());
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn cleanup_rechecks_users_and_preserves_node_snapshots_after_switching_to_rust() {
    let world = World::new();
    world.fakes.script("quiet", fake::quiet);
    world.fakes.node.store(true, Ordering::SeqCst);
    world.kernel.start(Which::All).await;
    let market = Market::open(setup(&world, Arc::default())).unwrap();
    if market.node_package() == Err(Failure::Unsupported) {
        world.kernel.close().await;
        return;
    }
    let running = Arc::new(AtomicBool::new(false));
    let in_use = Arc::clone(&running);
    market.connect_node(move || in_use.load(Ordering::SeqCst)).await.unwrap();
    let home = world.home.path().join("runtime");
    fs::create_dir_all(&home).unwrap();
    let part = home.join(format!(".fuyu-node-{}.part", "a".repeat(64)));
    fs::write(&part, b"partial").unwrap();
    assert_eq!(market.node_cache().await.unwrap(), NodeCache { bytes: 7, installed: 0, removable: true });
    running.store(true, Ordering::SeqCst);
    assert_eq!(market.remove_node().await, Err(Failure::Busy));
    assert!(!market.node_cache().await.unwrap().removable);
    running.store(false, Ordering::SeqCst);

    let id = "@a/switch";
    let node = world.package(id, "1.0.0", "quiet", "runtime = \"node\"");
    fs::rename(node.join("plugin.wasm"), node.join("plugin.mjs")).unwrap();
    world.kernel.install(node, false, app_kernel::Patience::User).await.unwrap();
    world.up(id).await;
    assert_eq!(market.node_cache().await.unwrap(), NodeCache { bytes: 7, installed: 1, removable: false });
    let rust = world.package(id, "2.0.0", "quiet", "");
    market.install_file(rust, false).await.unwrap();
    assert_eq!(world.kernel.snapshots(id)[0].runtime, PluginRuntime::Node);
    assert_eq!(market.node_cache().await.unwrap(), NodeCache { bytes: 7, installed: 0, removable: false });
    assert_eq!(market.remove_node().await, Err(Failure::Busy));
    assert_eq!(fs::read(part).unwrap(), b"partial");
    world.kernel.close().await;
}

#[tokio::test]
async fn temporary_http_status_failures_are_treated_as_offline_for_retry() {
    let world = World::new();
    let market = Market::open(setup(&world, Arc::default())).unwrap();
    for code in [408, 429, 500, 502, 503, 504] {
        assert!(
            matches!(market.node_message(&Failure::Status(code)), Stuck::Offline(_)),
            "HTTP {code} should be retryable as Offline"
        );
    }
    for code in [302, 403, 404, 410] {
        assert!(
            matches!(market.node_message(&Failure::Status(code)), Stuck::Refused(_)),
            "HTTP {code} should remain Refused"
        );
    }
    assert!(matches!(market.node_message(&Failure::ArchiveHash), Stuck::Refused(_)));
    world.kernel.close().await;
}
