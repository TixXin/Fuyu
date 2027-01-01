use super::*;

#[tokio::test(start_paused = true)]
async fn loss_before_first_launch_result_does_not_send_start_to_the_dead_copy() {
    for runtime in [Rust, Node] {
        let (rig, seen) = start(runtime).await;
        let (mut unit, mut rx) = controlled(&rig.world, OTHER);
        let fakes = rig.world.fakes.clone();
        *lock(&seen.before_return) = Some(Box::pin(async move {
            fakes.end(OTHER, &loss(false));
        }));
        install_as(&rig.world, runtime, OTHER).await;
        next(&mut unit, &mut rx).await;
        let ended = receive(&mut rx).await;
        assert!(matches!(ended, Msg::Ended { run: 1, .. }));
        unit.hear(ended).await;
        let stale = receive(&mut rx).await;
        assert!(matches!(stale, Msg::Launched { run: 1 }));
        unit.hear(stale).await;
        assert!(unit.faults.is_empty());
        seen.expect(&rig.world, OTHER, 1, 1, 0, 1);
        let until = unit.next_deadline().unwrap();
        advance(until - Instant::now()).await;
        unit.tick().await;
        next(&mut unit, &mut rx).await;
        next(&mut unit, &mut rx).await;
        assert!(unit.open());
        seen.expect(&rig.world, OTHER, 2, 2, 1, 1);
        unit.end_run(false).await;
        drop((unit, rx));
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn off_queued_after_dispatch_stops_the_returned_copy_before_start() {
    for runtime in [Rust, Node] {
        let (mut rig, seen) = start(runtime).await;
        let (started, pending) = oneshot::channel();
        let (finish, wait) = oneshot::channel();
        *lock(&seen.before_return) = Some(Box::pin(async move {
            started.send(()).unwrap();
            wait.await.unwrap();
        }));
        rig.lost(false).await;
        pending.await.unwrap();
        seen.expect(&rig.world, ID, 2, 2, 1, 1);
        let (off, receipt) = rig.disable().await;
        finish.send(()).unwrap();
        let stale = receive(&mut rig.rx).await;
        assert!(matches!(stale, Msg::Launched { run: 3 }));
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        rig.unit.hear(stale).await;
        rig.no_restart();
        seen.expect(&rig.world, ID, 2, 2, 1, 2);
        rig.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn disable_while_finishing_pending_cleanup_prevents_an_uncounted_restart() {
    for runtime in [Rust, Node] {
        let (mut rig, seen) = start(runtime).await;
        let (free, wait) = std::sync::mpsc::channel();
        let wait = Mutex::new(wait);
        let cleaning = Arc::new(tokio::sync::Notify::new());
        let started = cleaning.clone();
        rig.world.kernel.system("pending", |_| {}, |ctx| {
            ctx.run_ended(move |_| {
                started.notify_one();
                let _ = lock(&wait).recv();
            });
            Ok(())
        }).unwrap();
        rig.world.fakes.end(ID, &loss(false));
        let ended = receive(&mut rig.rx).await;
        let stop = rig.unit.shared.limits.stop;
        tokio::join!(rig.unit.hear(ended), async {
            cleaning.notified().await;
            advance(stop + SECOND).await;
        });
        let shared = rig.unit.shared.clone();
        assert!(lock(&shared.systems).pending(ID));
        let save = async {
            assert!(!lock(&shared.systems).pending(ID));
            let pending = pending_disable(&rig.world, &mut rig.rx).await;
            free.send(()).unwrap();
            pending
        };
        let ((), (off, receipt)) = tokio::join!(biased; rig.unit.tick(), save);
        rig.no_restart();
        assert!(rig.unit.faults.is_empty());
        rig.unit.hear(off).await;
        assert_eq!(receipt.await.unwrap(), Ok(Disabled));
        seen.expect(&rig.world, ID, 1, 1, 1, 1);
        rig.close().await;
    }
}
