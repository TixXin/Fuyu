use std::{
    sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering::SeqCst}, mpsc},
    thread,
    time::{Duration, Instant},
};

use futures::executor::block_on;
use fuyu_api::PluginRuntime::{self, Node, Rust};

use super::{Candidate, good, listing};
use crate::{Going, Good, Moved, OfferedShop, PutError, ShopListing, ShopOffer, ShopReader, tests::lock};

const LIMIT: Duration = Duration::from_secs(5);

fn reader(read: impl Fn() -> ShopListing<Candidate> + Send + Sync + 'static) -> ShopReader {
    ShopReader::new(read, Candidate::same_candidate, Candidate::confirm_move, |candidate| {
        Box::pin(async move {
            assert!(!candidate.confirmed);
            Ok(format!("{}:{}", candidate.target, candidate.read))
        })
    })
}

fn clock(shown: &OfferedShop) -> &ShopOffer {
    shown.for_plugin("clock").unwrap().offer.unwrap()
}

#[derive(Clone, Copy)]
enum Change {
    Replacement,
    Withdrawal,
    Progress,
    Missing,
    Duplicate,
}

fn snapshot(runtime: PluginRuntime, change: Change, read: usize) -> ShopListing<Candidate> {
    let mut row = good("clock", runtime);
    if read == 1 {
        match change {
            Change::Withdrawal => return listing(Vec::new()),
            Change::Missing => return listing(vec![(row, None)]),
            Change::Duplicate => return listing(vec![
                (row.clone(), Some(Candidate::new(1, read))),
                (row, Some(Candidate::new(2, read))),
            ]),
            _ => {}
        }
    }
    if matches!(change, Change::Progress) && read == 2 {
        row.going = Some(Going::Installing);
    }
    let target = if matches!(change, Change::Replacement) && read >= 2 { 2 } else { 1 };
    listing(vec![(row, Some(Candidate::new(target, read)))])
}

fn interleave(runtime: PluginRuntime, change: Change) {
    let (captured, ready) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let resume = Mutex::new(resume);
    let reads = Arc::new(AtomicUsize::new(0));
    let source = reader({
        let reads = Arc::clone(&reads);
        move || {
            let read = reads.fetch_add(1, SeqCst);
            let taken = snapshot(runtime, change, read);
            if read == 1 {
                captured.send(()).unwrap();
                lock(&resume).recv_timeout(LIMIT).unwrap();
            }
            taken
        }
    });
    let original = source.read();
    let newer = thread::scope(|scope| {
        let first = source.clone();
        let late = scope.spawn(move || first.read());
        ready.recv_timeout(LIMIT).unwrap();
        let second = source.clone();
        let fresh = scope.spawn(move || second.read());
        let start = Instant::now();
        while lock(&source.0.queue).order.len() < 2 {
            assert!(start.elapsed() < LIMIT && !fresh.is_finished());
            thread::yield_now();
        }
        assert_eq!(reads.load(SeqCst), 2);
        release.send(()).unwrap();
        let newer = fresh.join().unwrap();
        let older = late.join().unwrap();
        match change {
            Change::Withdrawal => assert_eq!(older.rows().len(), 0),
            Change::Missing => assert!(matches!(older.for_plugin("clock").unwrap().offer, Err(PutError::Missing))),
            Change::Duplicate => assert!(matches!(older.for_plugin("clock"), Err(PutError::Ambiguous))),
            Change::Replacement | Change::Progress => assert!(clock(&original).same_candidate(clock(&older))),
        }
        newer
    });
    let next = source.read();
    let offer = clock(&newer);
    assert_eq!(offer.same_candidate(clock(&original)), matches!(change, Change::Progress));
    assert!(offer.same_candidate(clock(&next)));
    if matches!(change, Change::Progress) {
        assert_eq!(newer.for_plugin("clock").unwrap().good.going, Some(Going::Installing));
        assert_eq!(next.shop(), original.shop());
    } else {
        assert_eq!(newer.shop(), original.shop());
    }
    let target = if matches!(change, Change::Replacement) { 2 } else { 1 };
    assert_eq!(block_on(offer.put()), Ok(format!("{target}:2")));
    assert_eq!(block_on(clock(&next).put()), Ok(format!("{target}:3")));
    assert_eq!(reads.load(SeqCst), 4);
}

#[test]
fn cloned_readers_keep_the_newer_registration_when_the_first_result_arrives_late() {
    for runtime in [Rust, Node] {
        for change in [Change::Replacement, Change::Withdrawal, Change::Missing, Change::Duplicate, Change::Progress] {
            interleave(runtime, change);
        }
    }
}

#[test]
fn another_seller_can_read_the_same_item_while_one_is_blocked() {
    let (captured, ready) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let resume = Mutex::new(resume);
    let first = reader(move || {
        captured.send(()).unwrap();
        lock(&resume).recv_timeout(LIMIT).unwrap();
        snapshot(Rust, Change::Progress, 0)
    });
    let second = reader(|| snapshot(Rust, Change::Progress, 0));
    thread::scope(|scope| {
        let waiting = scope.spawn(|| first.read());
        ready.recv_timeout(LIMIT).unwrap();
        let b = second.read();
        release.send(()).unwrap();
        let a = waiting.join().unwrap();
        assert_eq!(a.shop(), b.shop());
        assert!(!clock(&a).same_candidate(clock(&b)));
    });
}

#[test]
fn changes_to_the_displayed_release_break_identity_even_if_the_comparator_misses_them() {
    let changes: [fn(&mut Good); 7] = [
        |row| row.version = "2.0.1".into(),
        |row| row.installed = Some("1.0.0".into()),
        |row| row.runtime = Node,
        |row| row.publisher = "two".into(),
        |row| row.official = true,
        |row| row.beta = true,
        |row| row.moved = Some(Moved::Signer),
    ];
    for change in changes {
        let reads = AtomicUsize::new(0);
        let source = reader(move || {
            let read = reads.fetch_add(1, SeqCst);
            let mut row = good("clock", Rust);
            if read == 1 {
                change(&mut row);
            }
            listing(vec![(row, Some(Candidate::new(1, read)))])
        });
        let first = source.read();
        let changed = source.read();
        let restored = source.read();
        assert!(!clock(&first).same_candidate(clock(&changed)));
        assert!(!clock(&changed).same_candidate(clock(&restored)));
        assert!(!clock(&first).same_candidate(clock(&restored)));
    }
}

#[test]
fn a_recursive_read_cannot_wait_for_itself_or_clear_the_outer_identity() {
    let nested = Arc::new(Mutex::new(None::<ShopReader>));
    let source = reader({
        let nested = Arc::clone(&nested);
        move || {
            let again = lock(&nested).take();
            if let Some(again) = again {
                assert_eq!(again.read().rows().len(), 0);
            }
            snapshot(Node, Change::Progress, 0)
        }
    });
    let first = source.read();
    *lock(&nested) = Some(source.clone());
    let next = source.read();
    assert!(clock(&first).same_candidate(clock(&next)));
    assert!(clock(&next).same_candidate(clock(&source.read())));
}

#[test]
fn registration_alone_does_not_keep_the_last_candidate_alive() {
    let source = reader(|| snapshot(Node, Change::Progress, 0));
    let first = source.read();
    let identity = Arc::downgrade(&clock(&first).identity);
    let next = source.read();
    drop(first);
    assert!(identity.upgrade().is_some());
    drop(next);
    assert!(identity.upgrade().is_none());
    assert_eq!(block_on(clock(&source.read()).put()), Ok("1:0".into()));
}

#[test]
fn a_seller_inside_put_cannot_keep_accepting_requests_after_the_last_reader_drops() {
    let (started, ready) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let resume = Mutex::new(resume);
    let calls = Arc::new(AtomicUsize::new(0));
    let source = ShopReader::new(
        || snapshot(Node, Change::Progress, 0),
        Candidate::same_candidate,
        Candidate::confirm_move,
        {
            let calls = Arc::clone(&calls);
            move |_| {
                if calls.fetch_add(1, SeqCst) == 0 {
                    started.send(()).unwrap();
                    lock(&resume).recv_timeout(LIMIT).unwrap();
                }
                Box::pin(async { Ok("2.0.0".into()) })
            }
        },
    );
    let shown = source.read();
    let offer = clock(&shown);
    let first = offer.put();
    thread::scope(|scope| {
        let worker = scope.spawn(move || block_on(first));
        ready.recv_timeout(LIMIT).unwrap();
        assert!(clock(&source.read()).same_candidate(offer));
        drop(source);
        assert_eq!(block_on(offer.put()), Err(PutError::Unavailable));
        assert_eq!(calls.load(SeqCst), 1);
        release.send(()).unwrap();
        assert_eq!(worker.join().unwrap(), Ok("2.0.0".into()));
    });
}
