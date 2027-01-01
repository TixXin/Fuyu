use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering::SeqCst},
};

use futures::{FutureExt, channel::oneshot, executor::block_on};
use fuyu_api::PluginRuntime::{self, Node, Rust};

use crate::{
    Going, Good, Hitch, Moved, PutError, ShopListing, ShopReader, Source, Stock,
    tests::{lock, source::Told, words},
};

mod order;
mod ticket;

struct Candidate {
    target: usize,
    read: usize,
    confirmed: bool,
}

impl Candidate {
    fn new(target: usize, read: usize) -> Self {
        Self { target, read, confirmed: false }
    }

    fn same_candidate(&self, other: &Self) -> bool {
        self.target == other.target
    }

    fn confirm_move(&self) -> Self {
        Self { target: self.target, read: self.read, confirmed: true }
    }
}

fn good(id: &str, runtime: PluginRuntime) -> Good {
    Good {
        id: id.into(),
        runtime,
        title: words("同名", "Clock"),
        summary: Default::default(),
        notes: Default::default(),
        icon: None,
        categories: Vec::new(),
        publisher: "one".into(),
        official: false,
        version: "2.0.0".into(),
        size: 20,
        needs: Vec::new(),
        part_of: None,
        company: Default::default(),
        bundle: None,
        web_window: None,
        native_page: None,
        installed: None,
        can_update: false,
        moved: None,
        beta: false,
        has_beta: true,
        pictures: Vec::new(),
        going: None,
        hitch: None,
    }
}

fn listing(rows: Vec<(Good, Option<Candidate>)>) -> ShopListing<Candidate> {
    ShopListing {
        stock: Stock::Ready,
        rows,
        by_itself: true,
        is_checking: true,
        checked: Some(42),
        hitch: Some(Hitch::Offline),
    }
}

#[test]
fn rows_keep_their_offers_when_sorted_and_ambiguous_or_missing_ones_stay_visible() {
    let reader = ShopReader::new(
        || listing(vec![
            (good("second", Node), Some(Candidate::new(2, 1))),
            (good("duplicate", Rust), Some(Candidate::new(3, 1))),
            (good("first", Rust), Some(Candidate::new(1, 1))),
            (good("duplicate", Node), None),
            (good("shown", Node), None),
        ]),
        Candidate::same_candidate,
        Candidate::confirm_move,
        |offer| Box::pin(async move {
            assert!(!offer.confirmed);
            Ok(format!("2.0.{}", offer.target))
        }),
    );
    let shown = reader.read();
    let shop = shown.shop();
    assert_eq!((shop.stock, shop.checked), (Stock::Ready, Some(42)));
    assert!(shop.by_itself && shop.is_checking);
    assert_eq!(shop.hitch, Some(Hitch::Offline));
    assert_eq!(shop.goods.len(), 5);
    assert_eq!(shop.goods[0].runtime, Node);
    assert!(matches!(shown.for_plugin("duplicate"), Err(PutError::Ambiguous)));
    assert!(matches!(shown.for_plugin("shown").unwrap().offer, Err(PutError::Missing)));
    let mut rows: Vec<_> = shown.rows().collect();
    rows.sort_by_key(|row| row.good.id.as_str());
    assert!(rows[..2].iter().all(|row| matches!(row.offer, Err(PutError::Ambiguous))));
    assert_eq!(block_on(rows[2].offer.as_ref().unwrap().put()), Ok("2.0.1".into()));
    assert_eq!(block_on(rows[3].offer.as_ref().unwrap().put()), Ok("2.0.2".into()));
    let old = Told::default();
    lock(&old.facts).shop = Some(shop.clone());
    assert!(old.shop_with_offers().is_none());
    assert!(old.take().is_empty());
}

#[test]
fn progress_keeps_identity_but_each_window_submits_its_own_original_and_consent() {
    for moved in [Moved::Repository, Moved::Signer] {
        let target = Arc::new(AtomicUsize::new(1));
        let reads = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let reader = ShopReader::new(
            {
                let target = Arc::clone(&target);
                let reads = Arc::clone(&reads);
                move || {
                    let read = reads.fetch_add(1, SeqCst);
                    let mut row = good("clock", Node);
                    row.installed = Some("1.0.0".into());
                    row.can_update = true;
                    row.moved = Some(moved);
                    row.going = (read == 1).then_some(Going::Downloading(0.5));
                    let target = target.load(SeqCst);
                    listing(vec![(row, (target != 0).then(|| Candidate::new(target, read)))])
                }
            },
            Candidate::same_candidate,
            Candidate::confirm_move,
            {
                let target = Arc::clone(&target);
                let calls = Arc::clone(&calls);
                move |offer| {
                    lock(&calls).push((offer.read, offer.confirmed));
                    let stale = offer.target != target.load(SeqCst);
                    Box::pin(async move {
                        if stale {
                            Err(PutError::Stale)
                        } else if !offer.confirmed {
                            Err(PutError::NeedsConfirmation(moved))
                        } else {
                            Ok("2.0.0".into())
                        }
                    })
                }
            },
        );
        let first = reader.read();
        let a = first.for_plugin("clock").unwrap().offer.unwrap().clone();
        let other = reader.clone();
        let second = other.read();
        let b = second.for_plugin("clock").unwrap().offer.unwrap();
        assert!(a.same_candidate(b));
        let queued = a.put_confirmed();
        assert!(lock(&calls).is_empty());
        assert_eq!(block_on(b.put_confirmed()), Ok("2.0.0".into()));
        assert_eq!(block_on(a.put()), Err(PutError::NeedsConfirmation(moved)));
        assert_eq!(block_on(b.put()), Err(PutError::NeedsConfirmation(moved)));
        target.store(2, SeqCst);
        assert_eq!(block_on(queued), Err(PutError::Stale));
        assert_eq!(reads.load(SeqCst), 2);
        let next = other.read();
        assert_eq!(first.shop(), next.shop());
        let replacement = next.for_plugin("clock").unwrap().offer.unwrap();
        assert!(!a.same_candidate(replacement));
        assert_eq!(block_on(b.put()), Err(PutError::Stale));
        assert_eq!(block_on(replacement.put()), Err(PutError::NeedsConfirmation(moved)));
        assert_eq!(*lock(&calls), [(1, true), (0, false), (1, false), (0, true), (1, false), (2, false)]);
        target.store(0, SeqCst);
        assert!(matches!(reader.read().for_plugin("clock").unwrap().offer, Err(PutError::Missing)));
        target.store(2, SeqCst);
        assert!(!replacement.same_candidate(reader.read().for_plugin("clock").unwrap().offer.unwrap()));
    }
}

#[test]
fn putting_waits_for_the_worker_and_reports_failure_or_a_lost_seller() {
    for error in [
        PutError::Busy,
        PutError::WriteFailed("disk".into()),
        PutError::Failed(Hitch::Withdrawn("removed".into())),
    ] {
        let (send, receive) = oneshot::channel::<Result<String, PutError>>();
        let pending = Mutex::new(Some(receive));
        let reader = ShopReader::new(
            || listing(vec![(good("clock", Rust), Some(Candidate::new(1, 1)))]),
            Candidate::same_candidate,
            Candidate::confirm_move,
            move |_| {
                let receive = lock(&pending).take().unwrap();
                Box::pin(async move { receive.await.unwrap() })
            },
        );
        let other = reader.clone();
        let offer = reader.read().for_plugin("clock").unwrap().offer.unwrap().clone();
        drop(reader);
        assert_eq!(block_on(offer.put_confirmed()), Err(PutError::Stale));
        let mut work = offer.put();
        assert!((&mut work).now_or_never().is_none());
        let queued = offer.put();
        drop(other);
        assert_eq!(block_on(queued), Err(PutError::Unavailable));
        assert_eq!(block_on(offer.put()), Err(PutError::Unavailable));
        send.send(Err(error.clone())).unwrap();
        assert_eq!(block_on(work), Err(error));
    }
}
