use std::io::{Cursor, Write};

use serde_json::{Value, json};

use super::*;
use crate::backup::files::sum_of;

fn archive(version: &str) -> (Value, Vec<u8>) {
    let (target, cpu) = if cfg!(target_arch = "aarch64") {
        ("win-arm64", 0xaa64_u16)
    } else {
        ("win-x64", 0x8664_u16)
    };
    let mut program = vec![0; 128];
    program[..2].copy_from_slice(b"MZ");
    program[60] = 72;
    program[72..76].copy_from_slice(b"PE\0\0");
    program[76..78].copy_from_slice(&cpu.to_le_bytes());
    program.extend_from_slice(version.as_bytes());
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let member = format!("node-v{version}-{target}/node.exe");
    zip.start_file(member, zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(&program).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let pin = json!({
        "version": version, "protocol": 1,
        "packages": [{
            "target": target, "size": bytes.len(), "sha256": sum_of(&bytes), "programSha256": sum_of(&program),
        }],
    });
    (pin, bytes)
}

#[tokio::test]
async fn importing_offline_before_the_first_install_and_rejecting_damage_keeps_the_verified_program() {
    let world = World::new();
    world.fakes.script("quiet", fake::quiet);
    world.fakes.node.store(true, Ordering::SeqCst);
    world.kernel.start(Which::All).await;
    let (pin, bytes) = archive("1.0.0");
    let told = Arc::new(AtomicUsize::new(0));
    let market = Market::for_trying(setup(&world, Arc::clone(&told)), &json!([pin]).to_string()).unwrap();
    market.connect_node(|| false).await.unwrap();
    let file = world.home.path().join("离线归档.zip");
    fs::write(&file, b"short").unwrap();
    assert_eq!(market.import_node(&file).await, Err(Failure::Size));
    assert_eq!(market.node_status(), State::Broken(Failure::Size));
    assert!(told.swap(0, Ordering::SeqCst) > 0);
    fs::write(&file, &bytes).unwrap();
    let active = market.import_node(&file).await.unwrap();
    assert_eq!(active.version, "1.0.0");
    assert_eq!(market.node_status(), State::Ready(active.clone()));
    assert!(told.swap(0, Ordering::SeqCst) > 0);
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), 0);
    assert!(market.node_cache().await.unwrap().removable);
    fs::write(&file, vec![0; bytes.len()]).unwrap();
    assert_eq!(market.import_node(&file).await, Err(Failure::ArchiveHash));
    assert_eq!(market.node_program(), Some(active.clone()));
    let obstacle = world.home.path().join("runtime/.fuyu-node-stage");
    fs::write(&obstacle, b"occupied").unwrap();
    assert_eq!(market.import_node(&file).await, Err(Failure::BadPath));
    assert_eq!(market.node_status(), State::Ready(active.clone()));
    fs::remove_file(obstacle).unwrap();

    let folder = world.package("@a/one", "1.0.0", "quiet", "runtime = \"node\"");
    fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    let (install, another) = tokio::join!(biased;
        market.install_file(folder, false),
        market.import_node(&file),
    );
    assert_eq!(another, Err(Failure::Busy));
    install.unwrap();
    assert_eq!(market.verify_node(&active.path), Ok(active.clone()));
    assert_eq!(market.node_cache().await.unwrap().installed, 1);
    assert_eq!(market.remove_node().await, Err(Failure::Busy));
    assert!(active.path.is_file());
    world.kernel.close().await;
}

#[tokio::test]
async fn importing_a_new_pin_returns_the_selected_version_and_removal_notifies_without_deleting_the_input() {
    let world = World::new();
    let (old, first) = archive("1.0.0");
    let (new, next) = archive("2.0.0");
    let file = world.home.path().join("archive.zip");
    let previous = Market::for_trying(setup(&world, Arc::default()), &json!([old]).to_string()).unwrap();
    previous.connect_node(|| false).await.unwrap();
    fs::write(&file, first).unwrap();
    let selected = previous.import_node(&file).await.unwrap();
    drop(previous);
    let told = Arc::new(AtomicUsize::new(0));
    let table = json!([new, old]).to_string();
    let market = Market::for_trying(setup(&world, Arc::clone(&told)), &table).unwrap();
    market.connect_node(|| false).await.unwrap();
    let before = market.node_cache().await.unwrap();
    assert_eq!(market.node_package().unwrap().version, "2.0.0");
    fs::write(&file, &next).unwrap();
    assert_eq!(market.import_node(&file).await, Ok(selected.clone()));
    assert_eq!(market.node_status(), State::Ready(selected));
    let cache = market.node_cache().await.unwrap();
    assert!(cache.removable && cache.bytes > before.bytes);
    told.store(0, Ordering::SeqCst);
    market.remove_node().await.unwrap();
    assert!(told.load(Ordering::SeqCst) > 0);
    assert_eq!(market.node_status(), State::Missing);
    assert_eq!(market.node_cache().await.unwrap().bytes, 0);
    assert_eq!(fs::read(file).unwrap(), next);
    world.kernel.close().await;
}

#[tokio::test]
async fn missing_node_is_restored_for_an_already_installed_plugin_on_keep_up() {
    let world = World::new();
    world.fakes.script("quiet", fake::quiet);
    let id = "@a/restored";
    let folder = world.package(id, "1.0.0", "quiet", "runtime = \"node\"");
    fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.start(Which::All).await;
    world.kernel.install(folder, false, app_kernel::Patience::User).await.unwrap();
    assert!(matches!(
        world.kernel.status(id),
        Some(app_kernel::Status::Broken { why }) if why == app_kernel::Status::NODE_UNAVAILABLE
    ));
    let (pin, bytes) = archive("1.0.0");
    let sha = pin["packages"][0]["sha256"].as_str().unwrap().to_owned();
    let runtime = world.home.path().join("runtime");
    fs::create_dir_all(&runtime).unwrap();
    fs::write(runtime.join(format!(".fuyu-node-{sha}.part")), &bytes).unwrap();
    let fakes = Arc::clone(&world.fakes);
    let held: Arc<std::sync::OnceLock<std::sync::Weak<Market>>> = Arc::default();
    let check = Arc::clone(&held);
    let mut configured = setup(&world, Arc::default());
    configured.tell = Box::new(move || {
        if let Some(market) = check.get().and_then(std::sync::Weak::upgrade)
            && market.node_program().is_some()
        {
            fakes.node.store(true, Ordering::SeqCst);
        }
    });
    let market = Market::for_trying(configured, &json!([pin]).to_string()).unwrap();
    held.set(Arc::downgrade(&market)).unwrap();
    market.connect_node(|| false).await.unwrap();
    assert!(market.node_program().is_none());
    market.keep_up().await;
    assert_eq!(market.node_program().unwrap().version, "1.0.0");
    world.up(id).await;
    world.kernel.close().await;
}
