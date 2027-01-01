use super::*;

#[derive(Clone, Copy)]
enum Change {
    Package,
    Channel,
    Run,
    Pause,
    Update,
    Missing,
    Close,
}

#[tokio::test(start_paused = true)]
async fn invalidated_during_preparation_leaves_the_replacement_alone() {
    use Change::*;
    for runtime in [Rust, Node] {
        for change in [Package, Channel, Run, Pause, Update, Missing, Close] {
            let (mut rig, seen) = start(runtime).await;
            let weak = Arc::downgrade(&rig.unit.shared);
            let (tx, rx) = mpsc::unbounded_channel();
            rig.world.kernel.verify_market_packages(move |_| {
                let shared = weak.upgrade().unwrap();
                let mut book = lock(&shared.book);
                match change {
                    Package => {
                        let replacement = Arc::new((*book.packages[ID]).clone());
                        book.packages.insert(ID.into(), replacement);
                    }
                    Channel => book.units.get_mut(ID).unwrap().tx = tx.clone(),
                    Run => {
                        let status = &book.units[ID].status;
                        let new = crate::copy::Run::new(book.packages[ID].clone(), status, 77);
                        lock(&shared.launched).insert(ID.into(), Arc::new(new));
                    }
                    Pause => { book.roster.paused.insert(ID.into()); }
                    Update => book.roster.plugins.get_mut(ID).unwrap().updating = Some("old".into()),
                    Missing => { book.roster.missing_runtime.insert(ID.into()); }
                    Close => shared.closing.store(true, SeqCst),
                }
                if matches!(change, Package | Channel | Run) {
                    *lock(&book.units[ID].status) = Status::Running;
                }
                None
            });
            rig.lost(false).await;
            next(&mut rig.unit, &mut rig.rx).await;
            seen.expect(&rig.world, ID, 1, 1, 1, 1);
            assert!(rig.unit.beginning.is_none() && rig.unit.copy.is_none());
            assert!(rig.unit.next_deadline().is_none());
            let shared = &rig.unit.shared;
            let status = rig.world.kernel.status(ID).unwrap();
            match change {
                Package | Channel | Run => assert_eq!(status, Status::Running),
                Pause => assert_eq!(status, Status::Off { why: Some(Why::Paused) }),
                Update => assert_eq!(status, Status::Updating),
                Missing => assert!(matches!(status, Status::Broken { .. })),
                Close => {
                    assert!(matches!(rig.unit.phase, Phase::Resting));
                    shared.closing.store(false, SeqCst);
                }
            }
            if matches!(change, Run) {
                let package = rig.unit.package.as_ref().unwrap();
                assert!(lock(&shared.launched)[ID].matches(&rig.unit.status, 77, package));
            } else {
                assert!(!lock(&shared.launched).contains_key(ID));
            }
            drop(rx);
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn hunt_takes_effect_before_off_and_resumes_the_original_package() {
    for runtime in [Rust, Node] {
        let (mut rig, seen) = start(runtime).await;
        let kernel = rig.world.kernel.clone();
        let before = switch(&rig.world, ID);
        rig.world.fakes.end(ID, &loss(false));
        let ended = receive(&mut rig.rx).await;
        assert!(matches!(ended, Msg::Ended { run: 1, .. }));
        let deliver = async {
            let off = receive(&mut rig.rx).await;
            assert!(matches!(off, Msg::Off { why: Some(Why::Paused), .. }));
            assert!(switch(&rig.world, ID).hunted());
            rig.unit.hear(ended).await;
            rig.no_restart();
            rig.unit.hear(off).await;
        };
        let (hunt, ()) = tokio::join!(kernel.begin_hunt(), deliver);
        hunt.unwrap();
        assert!(switch(&rig.world, ID).paused());
        seen.expect(&rig.world, ID, 1, 1, 1, 1);
        let release = async {
            let released = receive(&mut rig.rx).await;
            assert!(matches!(released, Msg::Released(_)));
            rig.unit.hear(released).await;
        };
        let (result, ()) = tokio::join!(kernel.end_hunt(), release);
        result.unwrap();
        rig.consume_on().await;
        assert_eq!(before, switch(&rig.world, ID));
        seen.expect(&rig.world, ID, 2, 2, 2, 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn loss_while_stopping_returns_the_requested_receipt() {
    for runtime in [Rust, Node] {
        for close in [false, true] {
            let (mut rig, seen) = start(runtime).await;
            let (done, receipt) = oneshot::channel();
            let msg = if close { Msg::Close { done } } else { Msg::Rest { patience: None, done } };
            rig.unit.hear(msg).await;
            rig.unit.tick().await;
            assert!(matches!(rig.unit.phase, Phase::Stopping { .. }));
            rig.lost(false).await;
            assert!(receipt.await.unwrap().is_none());
            rig.no_restart();
            seen.expect(&rig.world, ID, 1, 1, 1, 1);
            rig.close().await;
        }
        let (mut rig, seen) = start(runtime).await;
        let (off, receipt) = rig.disable().await;
        rig.unit.hear(off).await;
        assert!(matches!(rig.unit.phase, Phase::Stopping { .. }));
        rig.lost(false).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        rig.no_restart();
        seen.expect(&rig.world, ID, 1, 1, 1, 1);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn first_start_lost_before_ready_honors_rest_or_retries_after_backoff() {
    for runtime in [Rust, Node] {
        for rest in [false, true] {
            let (rig, seen) = start(runtime).await;
            let (mut unit, mut rx) = controlled(&rig.world, OTHER);
            rig.world.fakes.script("quiet", || Box::new(|_, _| Err(loss(true))));
            install_as(&rig.world, runtime, OTHER).await;
            next(&mut unit, &mut rx).await;
            next(&mut unit, &mut rx).await;
            assert!(matches!(unit.phase, Phase::Starting { .. }));
            let (done, mut receipt) = oneshot::channel();
            if rest {
                unit.hear(Msg::Rest { patience: None, done }).await;
                unit.tick().await;
            }
            next(&mut unit, &mut rx).await;
            assert!(unit.faults.is_empty());
            seen.expect(&rig.world, OTHER, 1, 1, 1, 1);
            if rest {
                assert!(receipt.try_recv().unwrap().is_none());
                assert!(matches!(unit.phase, Phase::Resting));
                assert!(unit.next_deadline().is_none());
            } else {
                rig.world.fakes.script("quiet", quiet);
                let until = unit.next_deadline().unwrap();
                assert!(until > Instant::now());
                advance(until - Instant::now()).await;
                unit.tick().await;
                next(&mut unit, &mut rx).await;
                next(&mut unit, &mut rx).await;
                assert!(unit.open() && unit.faults.is_empty());
                seen.expect(&rig.world, OTHER, 2, 2, 2, 1);
                unit.end_run(false).await;
            }
            drop((unit, rx));
            rig.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn loss_during_idle_stop_preserves_same_package_wake() {
    for runtime in [Rust, Node] {
        let (mut rig, seen) = start(runtime).await;
        rig.unit.hear(Msg::MemoryPressure(1)).await;
        rig.lost(false).await;
        assert!(matches!(rig.unit.phase, Phase::Idle));
        seen.expect(&rig.world, ID, 1, 1, 1, 1);
        rig.unit.hear(Msg::Visible { surface: fuyu_api::Surface::page("clock"), visible: true }).await;
        rig.finish_launch().await;
        seen.expect(&rig.world, ID, 2, 2, 2, 1);
        rig.close().await;
    }
}
