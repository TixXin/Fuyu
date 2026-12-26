use std::sync::atomic::{AtomicBool, Ordering};

use app_kernel::{Status, Why};
use app_market::market::{BatchItem, BatchMode, Market, Outcome, Skipped, Stuck};

use super::{B, Bench, official, pressed};

const C: &str = "@fuyu/c";
const D: &str = "@fuyu/d";

async fn run(market: &Market, items: &[BatchItem]) -> Vec<Outcome> {
    let mut seen = Vec::new();
    market.batch(items, &AtomicBool::new(false), |item, outcome| {
        assert_eq!(item, &items[seen.len()]);
        seen.push(outcome);
    }).await;
    assert_eq!(seen.len(), items.len());
    seen
}

fn official_item(id: &str) -> BatchItem {
    BatchItem::official(id.into())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_package_does_not_block_the_rest_and_a_duplicate_never_updates_or_turns_on() {
    let bench = Bench::new();
    let market = bench.market();
    bench.shop.list(1, &[
        official(B, &[bench.shop.release(B, "1.0.0", b"not a zip")]),
        official(C, &[bench.release(C, "1.0.0")]),
        official(D, &[bench.release(D, "1.0.0")]),
    ]);
    let off = BatchItem { mode: BatchMode::KeepOff, ..official_item(C) };
    let items = [official_item(B), off, official_item(C), official_item(D)];
    let seen = run(&market, &items).await;
    assert!(matches!(seen[0], Outcome::Failed(Stuck::Damaged(_))));
    assert_eq!(seen[1], Outcome::Installed("1.0.0".into()));
    assert_eq!(seen[2], Outcome::Skipped(Skipped::Repeated));
    assert_eq!(seen[3], Outcome::Installed("1.0.0".into()));
    assert_eq!(bench.world.kernel.status(C), Some(Status::Off { why: Some(Why::User) }));
    bench.world.up(D).await;
    bench.world.kernel.uninstall(D, false).await.unwrap();
    let again = bench.market();
    assert_eq!(run(&again, &items[2..]).await, [
        Outcome::Skipped(Skipped::Present), Outcome::Skipped(Skipped::Removed),
    ]);
    assert_eq!(bench.shop.asked("c-1.0.0.fuyu").len(), 1);
    assert_eq!(bench.shop.asked("d-1.0.0.fuyu").len(), 1);
    assert_eq!(pressed(&again, D).await, Ok("1.0.0".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_staged_package_is_checked_and_reused_offline_after_restart() {
    let bench = Bench::new();
    let market = bench.market();
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    let stage = BatchItem { mode: BatchMode::Stage, ..official_item(B) };
    assert_eq!(run(&market, &[stage]).await, [Outcome::Staged("1.0.0".into())]);
    assert_eq!(bench.version(B), None);
    bench.shop.take("b-1.0.0.fuyu");
    assert_eq!(run(&bench.market(), &[official_item(B)]).await, [Outcome::Installed("1.0.0".into())]);
    assert_eq!(bench.shop.asked("b-1.0.0.fuyu"), [0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn going_offline_pauses_the_rest_and_a_local_install_counts_towards_the_list() {
    let bench = Bench::new();
    let market = bench.market();
    let items = [B, C, D].map(official_item);
    let releases = [B, C, D].map(|id| official(id, &[bench.release(id, "1.0.0")]));
    market.set_pending(&items).await.unwrap();
    let mut seen = Vec::new();
    assert!(market.resume_pending(|_, outcome| seen.push(outcome)).await.unwrap());
    assert!(matches!(seen[0], Outcome::Failed(Stuck::Offline(_))));
    assert_eq!(seen[1..], [Outcome::Skipped(Skipped::Paused), Outcome::Skipped(Skipped::Paused)]);
    assert_eq!(bench.shop.asked("index.v4.json.sig").len(), 1);
    bench.shop.list(1, &releases);
    bench.world.install(C, "quiet", "").await;
    let again = bench.market();
    assert_eq!(again.pending().unwrap(), items);
    let mut done = Vec::new();
    assert!(!again.resume_pending(|_, outcome| done.push(outcome)).await.unwrap());
    assert!(again.pending().unwrap().is_empty());
    assert_eq!(done, [
        Outcome::Installed("1.0.0".into()),
        Outcome::Skipped(Skipped::Present),
        Outcome::Installed("1.0.0".into()),
    ]);
    assert!(bench.shop.asked("c-1.0.0.fuyu").is_empty());
    bench.world.kernel.uninstall(C, true).await.unwrap();
    assert_eq!(run(&bench.market(), &items[1..2]).await, [Outcome::Skipped(Skipped::Removed)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_during_the_first_download_never_commits_it_or_requests_the_second() {
    let bench = Bench::new();
    let market = bench.market();
    bench.shop.list(1, &[B, C].map(|id| official(id, &[bench.release(id, "1.0.0")])));
    let (started, ready) = tokio::sync::oneshot::channel();
    let (resume, waiting) = std::sync::mpsc::channel();
    super::lock(&bench.shop.shelves).pause = Some((started, waiting));
    let stop = AtomicBool::new(false);
    let items = [B, C].map(official_item);
    let mut outcomes = Vec::new();
    let work = market.batch(&items, &stop, |_, result| outcomes.push(result));
    let cancel = async {
        tokio::time::timeout(std::time::Duration::from_secs(30), ready).await.unwrap().unwrap();
        stop.store(true, Ordering::Release);
        resume.send(()).unwrap();
    };
    tokio::join!(work, cancel);
    assert_eq!(outcomes, [Outcome::Skipped(Skipped::Stopped), Outcome::Skipped(Skipped::Stopped)]);
    assert!(bench.world.kernel.plugins().is_empty());
    assert!(bench.shop.asked("c-1.0.0.fuyu").is_empty());
}
