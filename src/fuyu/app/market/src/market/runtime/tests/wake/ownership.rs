use fuyu_api::PluginRuntime::{self, Node, Rust};
use serde_json::json;

use super::*;
use crate::{
    market::{Doing, Index, Item, Listing, OfferError, OfferTicket, index::Release, seal::Head},
    node::State,
};

fn catalog(market: &Market, entries: &[(&str, PluginRuntime)]) {
    let head: Head = serde_json::from_value(json!({
        "format": 4, "serial": 1, "generatedAt": "1970-01-01T00:00:00Z", "expires": "1970-01-02T00:00:00Z"
    })).unwrap();
    let listings = entries.iter().map(|&(id, runtime)| {
        let mut release: Release = serde_json::from_value(json!({
            "version": "2.0.0", "runtime": runtime, "repository": "https://github.com/sample/clock",
            "commit": "1".repeat(40), "url": "https://example.invalid/clock.fuyu",
            "size": 5, "sha256": "a".repeat(64), "publishedAt": "1970-01-01T00:00:00Z",
            "title": {"zh": "时钟", "en": "Clock"}, "summary": {"zh": "时钟", "en": "Clock"}, "icon": "clock"
        })).unwrap();
        release.version = release.version_text().parse().unwrap();
        Listing {
            id: id.into(), official: false, publisher: "sample".into(),
            author_keys: Vec::new(), releases: vec![release],
        }
    }).collect();
    let mut now = market.now();
    Arc::make_mut(&mut now.revoked).head = Some(head.clone());
    now.index = Some(Arc::new(Index { head, revoked_serial: 1, listings, unread: Vec::new() }));
}

fn item(market: &Market, id: &str) -> Item {
    market.shelf().items.into_iter().find(|item| item.id == id).unwrap()
}

fn failed(market: &Market, id: &str, why: &Failure, stuck: &Stuck, retrying: bool) {
    let row = item(market, id);
    assert_eq!(row.doing, None);
    assert_eq!(row.retrying, retrying);
    assert_eq!(row.node, Some(State::Broken(why.clone())));
    assert_eq!(row.stuck.as_ref(), Some(stuck));
}

fn cleared(market: &Market, id: &str) {
    let row = item(market, id);
    assert_eq!((row.doing, row.retrying, row.node, row.stuck), (None, false, None, None));
}

fn waiting(market: &Market, id: &str) {
    let row = item(market, id);
    assert_eq!((row.doing, row.retrying, row.node, row.stuck), (Some(Doing::Waiting), true, None, None));
}

fn retry(market: &Market, id: &str, why: &Failure) -> Stuck {
    let busy = market.busy(id).unwrap();
    waiting(market, id);
    assert!(matches!(market.busy(id), Err(Stuck::Busy)));
    let stuck = record(market, id, why.clone());
    drop(busy);
    failed(market, id, why, &stuck, false);
    stuck
}

#[tokio::test]
async fn takeover_before_or_after_dispatch_does_not_authorize_the_old_scan_to_clear() {
    for dispatched in [false, true] {
        let (world, market, told) = scene(&[FIRST, SECOND]).await;
        catalog(&market, &[(SECOND, Node)]);
        let before = reports(&world);
        let original = snapshot(&world, SECOND);
        let old = record(&market, SECOND, Failure::Busy);
        failed(&market, SECOND, &Failure::Busy, &old, false);
        let mut first = pin!(market.wake_node_plugins());
        assert!(poll!(first.as_mut()).is_pending());
        world.until(|world| reports(world) == before + 1).await;
        assert!(snapshot(&world, FIRST).runtime_blocked());
        assert_eq!(world.fakes.launches.load(SeqCst), 0);
        failed(&market, SECOND, &Failure::Busy, &old, true);

        world.fakes.node.store(true, SeqCst);
        if dispatched {
            assert!(poll!(first.as_mut()).is_pending());
        }
        let later = retry(&market, SECOND, &Failure::Busy);
        assert_eq!(old, later);
        let mut second = pin!(market.wake_node_plugins());
        assert!(poll!(second.as_mut()).is_pending());
        assert_eq!(snapshot(&world, SECOND), original);
        failed(&market, SECOND, &Failure::Busy, &later, true);
        assert_eq!(told.load(SeqCst), 2);

        first.await;
        world.up(FIRST).await;
        if dispatched {
            world.up(SECOND).await;
        } else {
            assert!(snapshot(&world, SECOND).runtime_blocked());
            assert_eq!(reports(&world), before + 2);
            assert_eq!(world.fakes.launches.load(SeqCst), 1);
        }
        assert!(original.same_installation(&snapshot(&world, SECOND)));
        failed(&market, SECOND, &Failure::Busy, &later, true);
        assert_eq!(told.load(SeqCst), 2);
        second.await;
        world.up(SECOND).await;
        if dispatched {
            failed(&market, SECOND, &Failure::Busy, &later, false);
            assert_eq!(told.load(SeqCst), 2);
        } else {
            cleared(&market, SECOND);
            assert_eq!(told.load(SeqCst), 3);
        }
        assert_eq!(reports(&world), before + 3);
        assert_eq!(world.fakes.launches.load(SeqCst), 2);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn skipping_or_cancelling_the_old_scan_cannot_release_the_new_recovery() {
    for (why, cancel) in [(Failure::Busy, false), (Failure::DiskFull, false), (Failure::Busy, true)] {
        let (world, market, told) = scene(&[FIRST, SECOND]).await;
        catalog(&market, &[(SECOND, Node)]);
        let before = reports(&world);
        let old = record(&market, SECOND, Failure::Busy);
        world.fakes.node.store(true, SeqCst);
        let mut first = Box::pin(market.wake_node_plugins());
        assert!(poll!(first.as_mut()).is_pending());
        world.up(FIRST).await;
        failed(&market, SECOND, &Failure::Busy, &old, true);
        assert_eq!(reports(&world), before + 1);
        assert_eq!(world.fakes.launches.load(SeqCst), 1);
        let later = retry(&market, SECOND, &why);
        assert_eq!(old == later, why == Failure::Busy);
        let mut second = pin!(market.wake_node_plugins());
        assert!(poll!(second.as_mut()).is_pending());
        failed(&market, SECOND, &why, &later, true);

        if cancel {
            drop(first);
        } else {
            world.up(SECOND).await;
            first.await;
        }
        failed(&market, SECOND, &why, &later, true);
        assert!(poll!(pin!(market.wake_node_plugins())).is_ready());
        failed(&market, SECOND, &why, &later, true);
        assert_eq!(told.load(SeqCst), 2);
        second.await;
        world.up(SECOND).await;
        cleared(&market, SECOND);
        market.wake_node_plugins().await;
        assert_eq!(told.load(SeqCst), 3);
        assert_eq!(reports(&world), before + 2);
        assert_eq!(world.fakes.launches.load(SeqCst), 2);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn a_failed_switch_releases_only_its_own_claim_and_allows_a_later_retry() {
    let (world, market, told) = scene(&[FIRST]).await;
    catalog(&market, &[(FIRST, Node)]);
    let before = reports(&world);
    let backup = world.kernel.prepare_backup().await.unwrap().unwrap();
    let old = record(&market, FIRST, Failure::Busy);
    world.fakes.node.store(true, SeqCst);
    let mut first = pin!(market.wake_node_plugins());
    assert!(poll!(first.as_mut()).is_pending());
    failed(&market, FIRST, &Failure::Busy, &old, true);
    let later = retry(&market, FIRST, &Failure::Busy);
    let mut second = pin!(market.wake_node_plugins());
    assert!(poll!(second.as_mut()).is_pending());
    first.await;
    failed(&market, FIRST, &Failure::Busy, &later, true);
    second.await;
    failed(&market, FIRST, &Failure::Busy, &later, false);
    assert_eq!(reports(&world), before);
    assert_eq!(world.fakes.launches.load(SeqCst), 0);
    assert_eq!(told.load(SeqCst), 2);
    drop(backup);

    market.wake_node_plugins().await;
    world.up(FIRST).await;
    cleared(&market, FIRST);
    assert_eq!(reports(&world), before + 1);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    assert_eq!(told.load(SeqCst), 3);
    world.kernel.close().await;
}

async fn local_candidate_during_import(world: &World, market: &Market) -> Stuck {
    let folder = world.package(SECOND, "2.0.0", "quiet", "runtime = \"node\"");
    fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    let missing = world.home.path().join("absent.zip");
    let mut import = pin!(market.import_node(&missing));
    assert!(poll!(import.as_mut()).is_pending());
    let mut install = pin!(market.install_file(folder, false));
    let std::task::Poll::Ready(Err(stuck)) = poll!(install.as_mut()) else {
        panic!("导入已占位，同号候选应在准备 Node 时返回忙");
    };
    assert!(matches!(stuck, Stuck::Refused(_)));
    failed(market, SECOND, &Failure::Busy, &stuck, false);
    assert!(matches!(import.await, Err(Failure::Disk(_))));
    stuck
}

#[tokio::test]
async fn the_new_scan_can_finish_first_after_two_import_conflicts_on_the_same_installation() {
    let (world, market, told) = scene(&[FIRST, SECOND]).await;
    catalog(&market, &[(SECOND, Node)]);
    market.connect_node(|| false).await.unwrap();
    let before = reports(&world);
    let original = snapshot(&world, SECOND);
    let old = local_candidate_during_import(&world, &market).await;
    world.fakes.node.store(true, SeqCst);
    let mut first = pin!(market.wake_node_plugins());
    assert!(poll!(first.as_mut()).is_pending());
    world.up(FIRST).await;
    failed(&market, SECOND, &Failure::Busy, &old, true);
    let later = local_candidate_during_import(&world, &market).await;
    assert_eq!(later, old);
    assert_eq!(snapshot(&world, SECOND), original);
    let settled = told.load(SeqCst);
    let mut second = pin!(market.wake_node_plugins());
    assert!(poll!(second.as_mut()).is_pending());
    failed(&market, SECOND, &Failure::Busy, &later, true);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    second.await;
    world.up(SECOND).await;
    cleared(&market, SECOND);
    assert_eq!(told.load(SeqCst), settled + 1);
    first.await;
    cleared(&market, SECOND);
    assert_eq!(told.load(SeqCst), settled + 1);
    assert_eq!(reports(&world), before + 2);
    assert_eq!(world.fakes.launches.load(SeqCst), 2);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_late_result_and_a_rejected_offer_leave_the_registered_manual_retry_alone() {
    let (world, market, told) = scene(&[FIRST]).await;
    catalog(&market, &[(FIRST, Node)]);
    let before = reports(&world);
    let old = record(&market, FIRST, Failure::Busy);
    let (_, offer) = market.shelf_with_offers().items.pop().unwrap();
    world.fakes.node.store(true, SeqCst);
    let mut first = pin!(market.wake_node_plugins());
    assert!(poll!(first.as_mut()).is_pending());
    world.up(FIRST).await;
    failed(&market, FIRST, &Failure::Busy, &old, true);
    let busy = market.busy(FIRST).unwrap();
    waiting(&market, FIRST);
    let (stop, ticket) = OfferTicket::new();
    assert_eq!(market.put_offer_checked(&offer.unwrap(), ticket).await, Err(OfferError::Failed(Stuck::Busy)));
    assert_eq!(stop.cancel(), crate::market::StopStatus::Finished);
    first.await;
    waiting(&market, FIRST);
    assert_eq!(told.load(SeqCst), 1);
    assert!(market.cancel(FIRST));
    drop(busy);
    cleared(&market, FIRST);
    assert_eq!(told.load(SeqCst), 2);
    assert_eq!(reports(&world), before + 1);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    world.kernel.close().await;
}

#[tokio::test]
async fn rewriting_either_half_of_a_notice_without_a_second_scan_invalidates_the_first() {
    for rewrite in ["failure", "message", "both"] {
        let (world, market, told) = scene(&[FIRST]).await;
        catalog(&market, &[(FIRST, Node)]);
        let before = reports(&world);
        let old = record(&market, FIRST, Failure::Busy);
        world.fakes.node.store(true, SeqCst);
        let mut first = pin!(market.wake_node_plugins());
        assert!(poll!(first.as_mut()).is_pending());
        world.up(FIRST).await;
        failed(&market, FIRST, &Failure::Busy, &old, true);
        match rewrite {
            "failure" => assert_eq!(market.node_error(FIRST, &Failure::Busy), old),
            "message" => market.report(FIRST, &old),
            "both" => assert_eq!(record(&market, FIRST, Failure::Busy), old),
            _ => unreachable!(),
        }
        failed(&market, FIRST, &Failure::Busy, &old, false);
        first.await;
        failed(&market, FIRST, &Failure::Busy, &old, false);
        assert_eq!(told.load(SeqCst), 0);
        assert_eq!(reports(&world), before + 1);
        assert_eq!(world.fakes.launches.load(SeqCst), 1);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn an_independent_disk_error_reported_before_the_scan_is_not_a_paired_message() {
    let (world, market, told) = scene(&[FIRST]).await;
    catalog(&market, &[(FIRST, Node)]);
    record(&market, FIRST, Failure::DiskFull);
    let independent = Stuck::Disk("install".into());
    market.report(FIRST, &independent);
    world.fakes.node.store(true, SeqCst);
    market.wake_node_plugins().await;
    world.up(FIRST).await;
    let row = item(&market, FIRST);
    assert_eq!((row.doing, row.retrying, row.node, row.stuck), (None, false, None, Some(independent)));
    assert_eq!(told.load(SeqCst), 1);
    assert_eq!(world.fakes.launches.load(SeqCst), 1);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_registered_rust_replacement_and_a_rust_neighbor_are_not_node_retries() {
    let (world, market, told) = scene(&[FIRST, SECOND]).await;
    let other = "@c/clock";
    fake::lock(&world.fakes.refuse).push(Refusal::MissingRuntime);
    world.install(other, "quiet", "").await;
    world.until(|world| snapshot(world, other).runtime_blocked()).await;
    catalog(&market, &[(FIRST, Node), (SECOND, Node), (other, Rust)]);
    let original = snapshot(&world, SECOND);
    let unrelated = Stuck::Disk("rust".into());
    market.report(other, &unrelated);
    record(&market, FIRST, Failure::DiskFull);
    let old = record(&market, SECOND, Failure::Busy);
    world.fakes.node.store(true, SeqCst);
    let mut first = pin!(market.wake_node_plugins());
    assert!(poll!(first.as_mut()).is_pending());
    world.up(FIRST).await;
    failed(&market, SECOND, &Failure::Busy, &old, true);
    let rust = world.package(SECOND, "2.0.0", "quiet", "");
    market.install_file(rust, false).await.unwrap();
    world.up(SECOND).await;
    assert!(!original.same_installation(&snapshot(&world, SECOND)));
    assert_eq!(market.installed(SECOND).unwrap().runtime, Rust);
    catalog(&market, &[(FIRST, Node), (SECOND, Rust), (other, Rust)]);
    cleared(&market, SECOND);
    let before = reports(&world);
    let settled = told.load(SeqCst);
    first.await;
    market.wake_node_plugins().await;
    cleared(&market, FIRST);
    cleared(&market, SECOND);
    let row = item(&market, other);
    assert_eq!((row.runtime, row.doing, row.retrying, row.node, row.stuck), (Rust, None, false, None, Some(unrelated)));
    assert!(snapshot(&world, other).runtime_blocked());
    assert_eq!(world.fakes.running(other), 0);
    assert_eq!(world.fakes.launches.load(SeqCst), 3);
    assert_eq!(reports(&world), before);
    assert_eq!(told.load(SeqCst), settled + 1);
    world.kernel.close().await;
}

fn cache_candidate(world: &World, market: &Market) {
    use std::io::{Cursor, Write};

    let folder = world.package(SECOND, "2.0.0", "quiet", "runtime = \"node\"");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, file) in [("plugin.toml", "plugin.toml"), ("plugin.mjs", "plugin.wasm")] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&fs::read(folder.join(file)).unwrap()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let hash = crate::market::sign::sha256(&bytes);
    let downloads = market.kept.downloads();
    fs::create_dir_all(&downloads).unwrap();
    fs::write(crate::market::fetch::part_of(&downloads, &hash), &bytes).unwrap();
    catalog(market, &[(SECOND, Node)]);
    let mut now = market.now();
    let index = Arc::make_mut(now.index.as_mut().unwrap());
    let release = &mut index.listings[0].releases[0];
    release.sha256 = hash;
    release.size = bytes.len() as u64;
}

#[tokio::test]
async fn a_kernel_repack_does_not_register_but_the_next_market_offer_replaces_the_claim() {
    let (world, _, told) = scene(&[FIRST, SECOND]).await;
    let market = Market::for_trying(setup(&world, Arc::clone(&told)), "[]").unwrap();
    let failure = Failure::InvalidTable;
    assert_eq!(market.node_package(), Err(failure.clone()));
    cache_candidate(&world, &market);
    let offer = || market.shelf_with_offers().items.pop().unwrap().1.unwrap();
    let old_offer = offer();
    let original = snapshot(&world, SECOND);
    let Err(OfferError::Failed(old)) = market.put_offer(&old_offer).await else {
        panic!("候选包应在准备 Node 时失败");
    };
    failed(&market, SECOND, &failure, &old, false);
    world.fakes.node.store(true, SeqCst);
    let mut first = pin!(market.wake_node_plugins());
    assert!(poll!(first.as_mut()).is_pending());
    world.up(FIRST).await;
    failed(&market, SECOND, &failure, &old, true);

    world.fakes.node.store(false, SeqCst);
    install_node(&world, SECOND, "1.0.0", "").await;
    let current = snapshot(&world, SECOND);
    assert!(current.runtime_blocked() && !original.same_installation(&current));
    let before = reports(&world);
    let prior = told.load(SeqCst);
    assert_eq!(market.put_offer(&old_offer).await, Err(OfferError::Stale));
    failed(&market, SECOND, &failure, &old, true);
    assert_eq!(told.load(SeqCst), prior);
    let (stop, ticket) = OfferTicket::new();
    assert_eq!(market.put_offer_checked(&offer(), ticket).await, Err(OfferError::Failed(old.clone())));
    assert_eq!(stop.cancel(), crate::market::StopStatus::Finished);
    failed(&market, SECOND, &failure, &old, false);
    let settled = told.load(SeqCst);
    assert!(settled > prior);

    world.fakes.node.store(true, SeqCst);
    let mut second = pin!(market.wake_node_plugins());
    assert!(poll!(second.as_mut()).is_pending());
    first.await;
    world.up(SECOND).await;
    failed(&market, SECOND, &failure, &old, true);
    assert_eq!(told.load(SeqCst), settled);
    second.await;
    cleared(&market, SECOND);
    assert_eq!(reports(&world), before + 1);
    assert_eq!(world.fakes.launches.load(SeqCst), 2);
    assert_eq!(told.load(SeqCst), settled + 1);
    world.kernel.close().await;
}
