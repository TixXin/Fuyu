use std::sync::atomic::AtomicBool;

use super::*;
use crate::shop::offer::{PutOutcome, ShopOffer, StopStatus};

fn shown(reader: &ShopReader) -> ShopOffer {
    reader.read().for_plugin("clock").unwrap().offer.unwrap().clone()
}

#[test]
fn two_windows_can_reuse_the_same_candidate_but_never_the_previous_stop() {
    for runtime in [Rust, Node] {
        for update in [false, true] {
            let read = AtomicUsize::new(0);
            let calls = Arc::new(Mutex::new(Vec::new()));
            let (first, a) = oneshot::channel();
            let (second, b) = oneshot::channel();
            let waiting = Mutex::new([a, b].into_iter());
            let reader = ShopReader::with_tickets(
                move || {
                    let mut row = good("clock", runtime);
                    if update {
                        row.installed = Some("1.0.0".into());
                        row.can_update = true;
                        row.moved = Some(Moved::Signer);
                    }
                    listing(vec![(row, Some(Candidate::new(42, read.fetch_add(1, SeqCst))))])
                },
                Candidate::same_candidate,
                Candidate::confirm_move,
                |states| {
                    let flag = Arc::new(AtomicBool::new(false));
                    (Arc::clone(&flag), move || {
                        flag.store(true, SeqCst);
                        states.requested
                    })
                },
                {
                    let calls = Arc::clone(&calls);
                    move |candidate, worker| {
                        let stop: Arc<AtomicBool> = worker.unwrap();
                        lock(&calls).push((candidate.read, candidate.confirmed, Arc::clone(&stop)));
                        let release = lock(&waiting).next().unwrap();
                        Box::pin(async move {
                            release.await.unwrap();
                            Ok((!stop.load(SeqCst)).then(|| "2.0.0+installed".into()))
                        })
                    }
                },
            );
            let other = reader.clone();
            let left = shown(&reader);
            let right = shown(&other);
            assert!(left.same_candidate(&right));
            let submit = |offer: &ShopOffer| {
                if update { offer.put_confirmed_checked() } else { offer.put_checked() }
            };
            let (early, queued) = submit(&left);
            let (old, mut one) = submit(&left);
            let (new, mut two) = submit(&right);
            assert!(old.same_request(&old.clone()));
            assert!(!early.same_request(&old) && !old.same_request(&new));
            assert_eq!(early.clone().cancel(), StopStatus::Requested);
            assert_eq!(block_on(queued), Ok(PutOutcome::Stopped));
            assert_eq!(early.cancel(), StopStatus::Stopped);
            assert!(lock(&calls).is_empty());

            assert!((&mut one).now_or_never().is_none());
            assert_eq!(old.cancel(), StopStatus::Requested);
            assert_eq!(old.clone().cancel(), StopStatus::Requested);
            assert_eq!(lock(&calls).len(), 1);
            first.send(()).unwrap();
            assert_eq!(block_on(one), Ok(PutOutcome::Stopped));
            drop(reader);
            assert!((&mut two).now_or_never().is_none());
            assert_eq!(old.cancel(), StopStatus::Stopped);
            {
                let calls = lock(&calls);
                assert_eq!(calls.len(), 2);
                assert_eq!((calls[0].0, calls[0].1, calls[0].2.load(SeqCst)), (0, update, true));
                assert_eq!((calls[1].0, calls[1].1, calls[1].2.load(SeqCst)), (1, update, false));
            }
            let (late, unstarted) = submit(&right);
            drop(other);
            assert_eq!(block_on(unstarted), Err(PutError::Unavailable));
            assert_eq!(late.cancel(), StopStatus::Finished);
            second.send(()).unwrap();
            assert_eq!(block_on(two), Ok(PutOutcome::Installed("2.0.0+installed".into())));
            assert_eq!(new.cancel(), StopStatus::Finished);
            assert_eq!(lock(&calls).len(), 2);
        }
    }
}

#[test]
fn confirmation_and_retry_keep_the_original_offer_and_preserve_each_failure() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let reader = ShopReader::with_tickets(
        || {
            let mut moved = good("clock", Node);
            moved.moved = Some(Moved::Repository);
            listing(vec![(moved, Some(Candidate::new(9, 3)))])
        },
        Candidate::same_candidate,
        Candidate::confirm_move,
        |states| ((), move || states.installing),
        {
            let calls = Arc::clone(&calls);
            move |candidate, ticket| {
                assert!(ticket.is_some());
                let mut calls = lock(&calls);
                calls.push((candidate.target, candidate.read, candidate.confirmed));
                let result = match calls.len() {
                    1 => Err(PutError::NeedsConfirmation(Moved::Repository)),
                    2 => Err(PutError::Busy),
                    3 => Err(PutError::Stale),
                    4 => Err(PutError::WriteFailed("full".into())),
                    _ => Ok(Some("2.0.0".into())),
                };
                Box::pin(async move { result })
            }
        },
    );
    let offer = shown(&reader);
    let (stop, task) = offer.put_checked();
    assert_eq!(block_on(task), Err(PutError::NeedsConfirmation(Moved::Repository)));
    assert_eq!(stop.cancel(), StopStatus::Finished);
    for expected in [
        Err(PutError::Busy),
        Err(PutError::Stale),
        Err(PutError::WriteFailed("full".into())),
        Ok(PutOutcome::Installed("2.0.0".into())),
    ] {
        let (stop, task) = offer.put_confirmed_checked();
        assert_eq!(block_on(task), expected);
        assert_eq!(stop.cancel(), StopStatus::Finished);
    }
    assert_eq!(*lock(&calls), [(9, 3, false), (9, 3, true), (9, 3, true), (9, 3, true), (9, 3, true)]);
}

#[test]
fn installation_and_lost_workers_never_claim_a_stop() {
    for result in [Ok(Some("actual".to_owned())), Err(PutError::WriteFailed("full".into())), Err(PutError::Unavailable)] {
        let (done, answer) = oneshot::channel();
        let pending = Mutex::new(Some(answer));
        let reader = ShopReader::with_tickets(
            || listing(vec![(good("clock", Rust), Some(Candidate::new(7, 0)))]),
            Candidate::same_candidate,
            Candidate::confirm_move,
            |states| ((), move || states.installing),
            move |_, _| {
                let answer = lock(&pending).take().unwrap();
                Box::pin(async move { answer.await.unwrap() })
            },
        );
        let offer = shown(&reader);
        let (rejected, task) = offer.put_confirmed_checked();
        assert_eq!(block_on(task), Err(PutError::Stale));
        assert_eq!(rejected.cancel(), StopStatus::Finished);
        let (stop, mut work) = offer.put_checked();
        assert!((&mut work).now_or_never().is_none());
        assert_eq!(stop.cancel(), StopStatus::Installing);
        done.send(result.clone()).unwrap();
        match result {
            Err(PutError::Unavailable) => {
                assert_eq!(block_on(work), Ok(PutOutcome::Unknown));
                assert_eq!(stop.cancel(), StopStatus::Unknown);
            }
            known => {
                assert_eq!(block_on(work), known.map(|version| PutOutcome::Installed(version.unwrap())));
                assert_eq!(stop.cancel(), StopStatus::Finished);
            }
        }
    }
}

#[test]
fn a_legacy_seller_can_be_stopped_before_dispatch_only() {
    let (done, wait) = oneshot::channel();
    let pending = Mutex::new(Some(wait));
    let reader = ShopReader::new(
        || listing(vec![(good("clock", Node), Some(Candidate::new(1, 0)))]),
        Candidate::same_candidate,
        Candidate::confirm_move,
        move |_| {
            let wait = lock(&pending).take().unwrap();
            Box::pin(async move { wait.await.unwrap() })
        },
    );
    let offer = shown(&reader);
    let (first, queued) = offer.put_checked();
    assert_eq!(first.cancel(), StopStatus::Requested);
    assert_eq!(block_on(queued), Ok(PutOutcome::Stopped));
    let (second, mut active) = offer.put_checked();
    assert!((&mut active).now_or_never().is_none());
    assert_eq!(second.cancel(), StopStatus::Unsupported);
    done.send(Ok("real".into())).unwrap();
    assert_eq!(block_on(active), Ok(PutOutcome::Installed("real".into())));
    assert_eq!(second.cancel(), StopStatus::Finished);
}

#[test]
fn a_detached_worker_can_still_be_stopped_by_its_own_handle() {
    let running = Arc::new(Mutex::new(None));
    let reader = ShopReader::with_tickets(
        || listing(vec![(good("clock", Node), Some(Candidate::new(1, 0)))]),
        Candidate::same_candidate,
        Candidate::confirm_move,
        |states| {
            let flag = Arc::new(AtomicBool::new(false));
            let weak = Arc::downgrade(&flag);
            (flag, move || {
                let Some(worker) = weak.upgrade() else { return states.unknown };
                worker.store(true, SeqCst);
                states.requested
            })
        },
        {
            let running = Arc::clone(&running);
            move |_, worker| {
                *lock(&running) = worker;
                Box::pin(std::future::pending())
            }
        },
    );
    let (stop, mut observer) = shown(&reader).put_checked();
    assert!((&mut observer).now_or_never().is_none());
    drop(reader);
    drop(observer);
    assert_eq!(stop.clone().cancel(), StopStatus::Requested);
    assert!(lock(&running).take().unwrap().load(SeqCst));
    assert_eq!(stop.cancel(), StopStatus::Unknown);
}
