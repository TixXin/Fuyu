use std::sync::atomic::AtomicUsize;

use futures::FutureExt;
use tokio::sync::Notify;

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Download,
    Unpack,
    Node,
    Install,
}

struct Memory<'a> {
    market: &'a Market,
    pause: Option<At>,
    resume: Arc<Notify>,
    failure: Option<(At, Stuck)>,
    calls: Mutex<Vec<At>>,
}

impl<'a> Memory<'a> {
    fn new(market: &'a Market, pause: Option<At>) -> Self {
        Self { market, pause, resume: Arc::default(), failure: None, calls: Mutex::default() }
    }

    async fn step(&self, at: At) -> Result<(), Stuck> {
        self.calls.lock().unwrap().push(at);
        if self.pause == Some(at) {
            self.resume.notified().await;
        }
        match &self.failure {
            Some((step, why)) if *step == at => Err(why.clone()),
            _ => Ok(()),
        }
    }

    fn counts(&self, accepted: &AtomicUsize) -> (usize, usize, usize) {
        let calls = self.calls.lock().unwrap();
        let count = |at| calls.iter().filter(|&&step| step == at).count();
        (accepted.swap(0, Ordering::SeqCst), count(At::Download), count(At::Install))
    }
}

impl Packages for Memory<'_> {
    type Unpacked = String;

    async fn download(&self, busy: &Busy<'_>, release: &Release) -> Result<Vec<u8>, Stuck> {
        busy.progress(release.size)?(2);
        self.step(At::Download).await?;
        Ok(vec![1, 2])
    }

    async fn unpack(&self, id: &str, _: &Release, bytes: Vec<u8>) -> Result<(String, bool), Stuck> {
        assert_eq!(self.market.now().doing.get(id), Some(&Doing::Installing));
        assert_eq!(bytes, [1, 2]);
        self.step(At::Unpack).await?;
        Ok((id.to_owned(), false))
    }

    async fn prepare_node(&self, id: &str) -> Result<(), Stuck> {
        self.market.now().using_node.insert(id.into());
        self.step(At::Node).await
    }

    async fn install_package(&self, id: String, install: Installation<'_>) -> Result<(), Stuck> {
        assert_eq!(install.listing.id, id);
        assert_eq!(install.release.version_text(), "2.0.0");
        self.step(At::Install).await
    }
}

fn counted(world: &World, runtime: PluginRuntime) -> (Arc<Market>, Arc<AtomicUsize>) {
    let accepted = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&accepted);
    let market = with_events(world, runtime, move |market| {
        if market.now().doing.get(ID) == Some(&Doing::Waiting) {
            count.fetch_add(1, Ordering::SeqCst);
        }
    });
    (market, accepted)
}

fn idle(market: &Market) {
    let now = market.now();
    assert!(now.doing.is_empty() && now.cancels.is_empty());
    assert!(now.retrying.is_empty() && now.using_node.is_empty());
    assert!(now.node_failures.is_empty());
    assert!(!market.kept.downloads().exists());
}

#[tokio::test]
async fn queued_and_running_requests_for_the_same_offer_never_share_the_stop() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let (market, accepted) = counted(&world, runtime);
        let (_, left) = shown(&market);
        let (_, right) = shown(&market);
        assert!(left.same_candidate(&right));

        let queued = Memory::new(&market, None);
        let (early, ticket) = OfferTicket::new();
        let waiting = market.run_offer(&left, ticket, &queued);
        assert_eq!(early.cancel(), StopStatus::Requested);
        assert_eq!(early.clone().cancel(), StopStatus::Requested);
        assert_eq!(waiting.await, Ok(OfferOutcome::Stopped));
        assert_eq!(early.cancel(), StopStatus::Stopped);
        assert_eq!(queued.counts(&accepted), (0, 0, 0));
        idle(&market);

        let first = Memory::new(&market, Some(At::Download));
        let (old, ticket) = OfferTicket::new();
        let mut running = std::pin::pin!(market.run_offer(&left, ticket, &first));
        assert!((&mut running).now_or_never().is_none());
        assert_eq!(first.counts(&accepted), (1, 1, 0));
        assert!(!market.cancel(ID));
        assert_eq!(market.now().doing.get(ID), Some(&Doing::Downloading { have: 2, all: 5 }));
        let blocked = Memory::new(&market, None);
        let (other, ticket) = OfferTicket::new();
        assert_eq!(market.run_offer(&right, ticket, &blocked).await, Err(OfferError::Failed(Stuck::Busy)));
        assert_eq!(blocked.counts(&accepted), (0, 0, 0));
        assert_eq!(other.cancel(), StopStatus::Finished);
        assert_eq!(old.cancel(), StopStatus::Requested);
        assert_eq!(old.clone().cancel(), StopStatus::Requested);
        assert_eq!(running.now_or_never(), Some(Ok(OfferOutcome::Stopped)));
        assert_eq!(old.status(), StopStatus::Stopped);
        idle(&market);

        let next = Memory::new(&market, Some(At::Download));
        let (current, ticket) = OfferTicket::new();
        let mut waiting = std::pin::pin!(market.run_offer(&right, ticket, &next));
        assert!((&mut waiting).now_or_never().is_none());
        assert_eq!(old.cancel(), StopStatus::Stopped);
        assert_eq!(other.cancel(), StopStatus::Finished);
        assert_eq!(current.status(), StopStatus::Open);
        next.resume.notify_one();
        assert_eq!(waiting.await, Ok(OfferOutcome::Installed("2.0.0".into())));
        assert_eq!(current.cancel(), StopStatus::Finished);
        assert_eq!(next.counts(&accepted), (1, 1, 1));
        idle(&market);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn showing_installing_does_not_close_cancellation_during_unpack_or_shared_node_preparation() {
    for (runtime, pause) in [(Rust, At::Unpack), (Node, At::Unpack), (Node, At::Node)] {
        let world = World::new();
        let (market, accepted) = counted(&world, runtime);
        let (_, offer) = shown(&market);
        let job = Memory::new(&market, Some(pause));
        let (stop, ticket) = OfferTicket::new();
        let mut work = std::pin::pin!(market.run_offer(&offer, ticket, &job));
        assert!((&mut work).now_or_never().is_none());
        assert_eq!(market.now().doing.get(ID), Some(&Doing::Installing));
        assert_eq!(stop.cancel(), StopStatus::Requested);
        if pause == At::Unpack {
            assert!((&mut work).now_or_never().is_none());
            job.resume.notify_one();
        }
        assert_eq!(work.now_or_never(), Some(Ok(OfferOutcome::Stopped)));
        assert_eq!(stop.cancel(), StopStatus::Stopped);
        assert_eq!(job.counts(&accepted), (1, 1, 0));
        assert_eq!(job.calls.lock().unwrap().contains(&At::Node), pause == At::Node);
        assert!(market.now().stuck.is_empty());
        idle(&market);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn handover_protects_the_real_version_or_error_and_a_late_stop_cannot_cancel_retry() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let (market, accepted) = counted(&world, runtime);
        let (_, offer) = shown(&market);
        let mut failed = Memory::new(&market, Some(At::Install));
        failed.failure = Some((At::Install, Stuck::Disk("full".into())));
        let (old, ticket) = OfferTicket::new();
        let mut first = std::pin::pin!(market.run_offer(&offer, ticket, &failed));
        assert!((&mut first).now_or_never().is_none());
        assert_eq!(old.cancel(), StopStatus::Installing);
        assert_eq!(old.clone().cancel(), StopStatus::Installing);
        failed.resume.notify_one();
        assert_eq!(first.await, Err(OfferError::Failed(Stuck::Disk("full".into()))));
        assert_eq!(failed.counts(&accepted), (1, 1, 1));
        assert_eq!(market.now().stuck.get(ID), Some(&Stuck::Disk("full".into())));
        idle(&market);

        let retry = Memory::new(&market, Some(At::Install));
        let (active, ticket) = OfferTicket::new();
        let mut second = std::pin::pin!(market.run_offer(&offer, ticket, &retry));
        assert!((&mut second).now_or_never().is_none());
        assert!(market.now().retrying.contains(ID));
        assert_eq!(old.cancel(), StopStatus::Finished);
        assert_eq!(active.cancel(), StopStatus::Installing);
        retry.resume.notify_one();
        assert_eq!(second.await, Ok(OfferOutcome::Installed("2.0.0".into())));
        assert_eq!(active.cancel(), StopStatus::Finished);
        assert_eq!(retry.counts(&accepted), (1, 1, 1));
        assert!(market.now().stuck.is_empty());
        idle(&market);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn stale_before_and_after_download_stays_distinct_from_a_stop() {
    let world = World::new();
    let (market, accepted) = counted(&world, Node);
    let (_, offer) = shown(&market);
    let first = Memory::new(&market, Some(At::Download));
    let (old, ticket) = OfferTicket::new();
    let mut task = std::pin::pin!(market.run_offer(&offer, ticket, &first));
    assert!((&mut task).now_or_never().is_none());
    change(&market, |row| row.releases[0].sha256 = "b".repeat(64));
    first.resume.notify_one();
    assert_eq!(task.await, Err(OfferError::Stale));
    assert_eq!(first.counts(&accepted), (1, 1, 0));
    assert_eq!(old.cancel(), StopStatus::Finished);
    let second = Memory::new(&market, None);
    let (stale, ticket) = OfferTicket::new();
    assert_eq!(market.run_offer(&offer, ticket, &second).await, Err(OfferError::Stale));
    assert_eq!(stale.cancel(), StopStatus::Finished);
    assert_eq!(second.counts(&accepted), (0, 0, 0));
    let (_, new) = shown(&market);
    let retry = Memory::new(&market, None);
    let (current, ticket) = OfferTicket::new();
    assert_eq!(market.run_offer(&new, ticket, &retry).await, Ok(OfferOutcome::Installed("2.0.0".into())));
    assert_eq!(current.cancel(), StopStatus::Finished);
    assert_eq!(retry.counts(&accepted), (1, 1, 1));
    idle(&market);
    world.kernel.close().await;
}

#[tokio::test]
async fn cancellation_from_the_registration_or_installing_notification_beats_the_next_stage() {
    for (when, downloads) in [(Doing::Waiting, 0), (Doing::Installing, 1)] {
        let world = World::new();
        let (stop, ticket) = OfferTicket::new();
        let interrupt = stop.clone();
        let accepted = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&accepted);
        let market = with_events(&world, Node, move |market| {
            let doing = market.now().doing.get(ID).copied();
            if doing == Some(Doing::Waiting) {
                count.fetch_add(1, Ordering::SeqCst);
            }
            if doing == Some(when) {
                assert_eq!(interrupt.cancel(), StopStatus::Requested);
            }
        });
        let (_, offer) = shown(&market);
        let job = Memory::new(&market, None);
        assert_eq!(market.run_offer(&offer, ticket, &job).await, Ok(OfferOutcome::Stopped));
        assert_eq!(job.counts(&accepted), (1, downloads, 0));
        assert!(!job.calls.lock().unwrap().contains(&At::Unpack));
        assert_eq!(stop.status(), StopStatus::Stopped);
        idle(&market);
        world.kernel.close().await;
    }
}

#[test]
fn exactly_one_of_stop_and_handover_wins() {
    let (stop, ticket) = OfferTicket::new();
    let gate = std::sync::Barrier::new(2);
    let (answer, installed) = std::thread::scope(|scope| {
        let claim = scope.spawn(|| {
            gate.wait();
            ticket.0.take_install()
        });
        gate.wait();
        (stop.cancel(), claim.join().unwrap())
    });
    assert!(matches!((answer, installed), (StopStatus::Requested, false) | (StopStatus::Installing, true)));
    assert!(!ticket.0.take_install());
    assert_eq!(ticket.0.finish(), !installed);
    assert_eq!(stop.cancel(), if installed { StopStatus::Finished } else { StopStatus::Stopped });
}

#[tokio::test]
async fn losing_the_worker_is_unknown_and_cannot_touch_a_later_install() {
    let world = World::new();
    let (market, accepted) = counted(&world, Rust);
    let (_, offer) = shown(&market);
    let lost = Memory::new(&market, Some(At::Install));
    let (old, ticket) = OfferTicket::new();
    let mut work = Box::pin(market.run_offer(&offer, ticket, &lost));
    assert!((&mut work).now_or_never().is_none());
    assert_eq!(old.cancel(), StopStatus::Installing);
    drop(work);
    assert_eq!(lost.counts(&accepted), (1, 1, 1));
    assert_eq!(old.cancel(), StopStatus::Unknown);
    idle(&market);
    let next = Memory::new(&market, Some(At::Download));
    let (stop, ticket) = OfferTicket::new();
    let mut work = std::pin::pin!(market.run_offer(&offer, ticket, &next));
    assert!((&mut work).now_or_never().is_none());
    assert_eq!(old.cancel(), StopStatus::Unknown);
    assert_eq!(stop.status(), StopStatus::Open);
    next.resume.notify_one();
    assert_eq!(work.await, Ok(OfferOutcome::Installed("2.0.0".into())));
    assert_eq!(next.counts(&accepted), (1, 1, 1));
    assert_eq!(stop.status(), StopStatus::Finished);
    idle(&market);
    world.kernel.close().await;
}

#[tokio::test]
async fn a_late_download_callback_cannot_change_the_next_requests_progress() {
    let world = World::new();
    let market = market(&world, Rust);
    let first = market.busy(ID).unwrap();
    let late = first.progress(5).unwrap();
    late(1);
    assert_eq!(market.now().doing.get(ID), Some(&Doing::Downloading { have: 1, all: 5 }));
    drop(first);
    let second = market.busy(ID).unwrap();
    second.progress(5).unwrap()(2);
    late(5);
    assert_eq!(market.now().doing.get(ID), Some(&Doing::Downloading { have: 2, all: 5 }));
    drop(second);
    idle(&market);
    world.kernel.close().await;
}

#[tokio::test]
async fn cancelling_one_waiter_does_not_interrupt_another_plugin_preparing_node() {
    let world = World::new();
    let market = market(&world, Node);
    {
        let mut now = market.now();
        let index = Arc::make_mut(now.index.as_mut().unwrap());
        let mut second = index.listings[0].clone();
        second.id = "@sample/other".into();
        index.listings.push(second);
    }
    let mut offers = market.shelf_with_offers().items.into_iter().map(|(_, offer)| offer.unwrap());
    let first = offers.next().unwrap();
    let second = offers.next().unwrap();
    let a = Memory::new(&market, Some(At::Node));
    let b = Memory { resume: Arc::clone(&a.resume), ..Memory::new(&market, Some(At::Node)) };
    let (left, first_ticket) = OfferTicket::new();
    let (right, second_ticket) = OfferTicket::new();
    let mut first_job = std::pin::pin!(market.run_offer(&first, first_ticket, &a));
    let mut second_job = std::pin::pin!(market.run_offer(&second, second_ticket, &b));
    assert!((&mut first_job).now_or_never().is_none());
    assert!((&mut second_job).now_or_never().is_none());
    assert_eq!(market.now().using_node.len(), 2);
    assert_eq!(left.cancel(), StopStatus::Requested);
    assert_eq!(first_job.now_or_never(), Some(Ok(OfferOutcome::Stopped)));
    assert_eq!(left.cancel(), StopStatus::Stopped);
    assert_eq!(right.status(), StopStatus::Open);
    assert!(market.now().using_node.contains(second.id()));
    assert!((&mut second_job).now_or_never().is_none());
    b.resume.notify_waiters();
    assert_eq!(second_job.await, Ok(OfferOutcome::Installed("2.0.0".into())));
    assert_eq!(right.status(), StopStatus::Finished);
    assert_eq!(*a.calls.lock().unwrap(), [At::Download, At::Unpack, At::Node]);
    assert_eq!(*b.calls.lock().unwrap(), [At::Download, At::Unpack, At::Node, At::Install]);
    idle(&market);
    world.kernel.close().await;
}
