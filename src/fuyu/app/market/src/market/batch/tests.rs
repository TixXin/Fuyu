use std::{
    fs,
    io::{Cursor, Write},
    path::PathBuf,
    sync::{Arc, OnceLock, Weak},
};

use app_system_net::{DataFolder, Net};
use fuyu_api::PluginRuntime::{Node, Rust};
use serde_json::{Value, json};

use super::*;
use crate::{
    fake::{World, quiet},
    market::{Document, Doing, Hosts, Index, Place, Setup, fetch::part_of, sign::sha256},
};

const A: &str = "@fuyu/sample-a";
const B: &str = "@fuyu/sample-b";
const C: &str = "@fuyu/sample-c";

fn market(world: &World, tell: impl Fn(&Market) + Send + Sync + 'static) -> Arc<Market> {
    world.fakes.script("quiet", quiet);
    let reference = Arc::new(OnceLock::<Weak<Market>>::new());
    let weak = reference.clone();
    let sources = Arc::new(DataFolder(Arc::new(|_| PathBuf::new())));
    let market = Market::open(Setup {
        kernel: world.kernel.clone(),
        net: Net::new("offline-test", sources, Arc::new(|_| {})),
        data: world.home.path(),
        place: Place {
            folder: "http://127.0.0.1:1".into(), hosts: Hosts::AlsoThisMachine,
            mirrors: Vec::new(), ..Place::default()
        },
        version: "1.0.0",
        now: || 0,
        locale: Box::new(|| "en".into()),
        tell: Box::new(move || {
            if let Some(market) = weak.get().and_then(Weak::upgrade) {
                tell(&market);
            }
        }),
    }).unwrap();
    reference.set(Arc::downgrade(&market)).unwrap();
    market
}

fn version(number: &str, runtime: PluginRuntime) -> Value {
    json!({
        "version": number, "runtime": runtime, "repository": "https://github.com/TixXin/fuyu",
        "commit": "0".repeat(40), "url": "http://127.0.0.1:1/sample.fuyu",
        "sha256": "0".repeat(64), "size": 1, "publishedAt": "1970-01-01T00:00:00Z",
        "title": {"zh": "甲", "en": "A"}, "summary": {"zh": "乙", "en": "B"}, "icon": "puzzle",
    })
}

fn cached(world: &World, market: &Market, id: &str, number: &str, runtime: PluginRuntime) -> Value {
    let more = format!("runtime = \"{}\"", runtime.as_str());
    let folder = world.package(id, number, "quiet", &more);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for file in fs::read_dir(folder).unwrap() {
        let file = file.unwrap();
        zip.start_file(file.file_name().to_str().unwrap(), zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&fs::read(file.path()).unwrap()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let hash = sha256(&bytes);
    let downloads = market.kept.downloads();
    fs::create_dir_all(&downloads).unwrap();
    fs::write(part_of(&downloads, &hash), &bytes).unwrap();
    let mut release = version(number, runtime);
    release["sha256"] = hash.into();
    release["size"] = bytes.len().into();
    release
}

fn catalog(market: &Market, entries: &[(&str, &[Value])]) {
    let plugins: Vec<_> = entries.iter().map(|(id, versions)| json!({
        "id": id, "publisher": {"github": "TixXin", "official": true}, "versions": versions,
    })).collect();
    let text = json!({
        "format": 4, "serial": 1, "generatedAt": "1970-01-01T00:00:00Z", "expires": "1970-01-02T00:00:00Z",
        "revokedSerial": 1, "plugins": plugins,
    });
    let index = Index::read(text.to_string().as_bytes(), Hosts::AlsoThisMachine).unwrap();
    assert!(index.unread.is_empty(), "{:?}", index.unread);
    let mut now = market.now();
    Arc::make_mut(&mut now.revoked).head = Some(index.head.clone());
    now.index = Some(Arc::new(index));
}

#[tokio::test]
async fn missing_or_changed_types_do_not_even_open_the_download_folder() {
    let world = World::new();
    let market = market(&world, |_| {});
    let mut win = version("3.0.0", Node);
    win["systems"] = json!(["windows"]);
    let mut mac = version("2.0.0", Rust);
    mac["systems"] = json!(["macos"]);
    let (here, other) = if cfg!(windows) { (Node, Rust) } else { (Rust, Node) };
    catalog(&market, &[(A, &[win, mac]), (B, &[version("1.0.0", other)]), (C, &[version("1.0.0", Rust)])]);
    let items = [A, B, C].map(|id| BatchItem::official(id.into()));
    let expected = BTreeMap::from([(A.into(), other), (B.into(), here)]);
    let mut outcomes = Vec::new();
    market.restore_batch(&items, &expected, &AtomicBool::new(false), |_, outcome| outcomes.push(outcome)).await;
    assert_eq!(outcomes, vec![Outcome::Skipped(Skipped::NeedsConfirmation); 3]);
    assert!(!market.kept.downloads().exists());
    assert!(!world.home.path().join("runtime").exists());
    assert!(market.shelf().items.iter().all(|item| item.stuck.is_none() && item.node.is_none()));
    assert!(world.kernel.plugins().is_empty());
    world.kernel.close().await;
}

#[tokio::test]
async fn the_second_pick_sees_a_refresh_and_the_third_can_still_install_a_new_version() {
    let world = World::new();
    let market = market(&world, |_| {});
    let first = cached(&world, &market, A, "1.0.0", Rust);
    let old = version("1.0.0", Rust);
    let mut newer = cached(&world, &market, C, "2.0.0", Rust);
    newer["title"]["zh"] = "新名字".into();
    catalog(&market, &[(A, &[first]), (B, std::slice::from_ref(&old)), (C, std::slice::from_ref(&old))]);
    let expected = market.shelf().items.into_iter().map(|item| (item.id, item.runtime)).collect();
    let items = [A, B, C].map(|id| BatchItem::official(id.into()));
    let mut outcomes = Vec::new();
    market.restore_batch(&items, &expected, &AtomicBool::new(false), |item, outcome| {
        outcomes.push(outcome);
        if item.id == A {
            catalog(&market, &[(B, &[version("2.0.0", Node), old.clone()]), (C, std::slice::from_ref(&newer))]);
        }
    }).await;
    assert_eq!(outcomes, [
        Outcome::Installed("1.0.0".into()), Outcome::Skipped(Skipped::NeedsConfirmation),
        Outcome::Installed("2.0.0".into()),
    ]);
    assert!(!market.was_installed(B));
    assert!(world.kernel.status(B).is_none());
    assert!(!world.home.path().join("runtime").exists());
    world.kernel.close().await;
}

#[tokio::test]
async fn a_refresh_after_download_blocks_node_preparation_and_the_final_install_in_both_directions() {
    for (before, after) in [(Rust, Node), (Node, Rust)] {
        let world = World::new();
        let market = market(&world, move |market| {
            let installing = market.now().doing.get(A) == Some(&Doing::Installing);
            if installing {
                catalog(market, &[(A, &[version("2.0.0", after)])]);
            }
        });
        let first = cached(&world, &market, A, "1.0.0", before);
        catalog(&market, &[(A, &[first])]);
        let expected = BTreeMap::from([(A.into(), before)]);
        let mut outcomes = Vec::new();
        market.restore_batch(&[BatchItem::official(A.into())], &expected, &AtomicBool::new(false), |_, outcome| {
            outcomes.push(outcome);
        }).await;
        assert_eq!(outcomes, [Outcome::Skipped(Skipped::NeedsConfirmation)]);
        assert!(!market.was_installed(A));
        assert!(world.kernel.plugins().is_empty());
        assert!(!world.home.path().join("runtime").exists());
        world.kernel.close().await;
    }
}

#[test]
fn a_refresh_while_reading_the_cached_download_stops_before_unpacking() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(1).build().unwrap();
    runtime.block_on(async {
        let world = World::new();
        let market = market(&world, |_| {});
        let mut first = version("1.0.0", Rust);
        let hash = sha256(b"x");
        fs::create_dir_all(market.kept.downloads()).unwrap();
        fs::write(part_of(&market.kept.downloads(), &hash), b"x").unwrap();
        first["sha256"] = hash.into();
        catalog(&market, &[(A, &[first])]);
        let items = [BatchItem::official(A.into())];
        let expected = BTreeMap::from([(A.into(), Rust)]);
        let stop = AtomicBool::new(false);
        let mut outcomes = Vec::new();
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let occupied = tokio::task::spawn_blocking(move || {
            let _ = wait.recv();
        });
        {
            let work = market.restore_batch(&items, &expected, &stop, |_, outcome| outcomes.push(outcome));
            let mut work = std::pin::pin!(work);
            assert!(futures::poll!(work.as_mut()).is_pending());
            catalog(&market, &[(A, &[version("2.0.0", Node)])]);
            release.send(()).unwrap();
            work.await;
        }
        occupied.await.unwrap();
        assert_eq!(outcomes, [Outcome::Skipped(Skipped::NeedsConfirmation)]);
        assert!(!market.was_installed(A));
        assert!(market.shelf().items[0].stuck.is_none());
        world.kernel.close().await;
    });
}
