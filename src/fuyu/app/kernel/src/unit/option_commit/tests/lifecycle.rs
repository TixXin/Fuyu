use std::fs;

use tokio::sync::oneshot;

use super::*;

#[tokio::test]
async fn a_new_channel_or_package_cannot_take_over_an_ask_queued_for_the_original() {
    for runtime in [Rust, Node] {
        for before_admission in [true, false] {
            for replace_channel in [true, false] {
                let world = World::new();
                let mut rig = Rig::new(&world, ID, runtime);
                rig.previous();
                let original = rig.send(Loader, layout("left"));
                if !before_admission {
                    rig.step().await;
                    assert_eq!(rig.unit.queue.len(), 1);
                }
                let (other, mailbox) = mpsc::unbounded_channel();
                {
                    let mut book = lock(&rig.kernel.0.book);
                    if replace_channel {
                        book.units.get_mut(ID).unwrap().tx = other;
                    } else {
                        let next = Arc::new((*rig.package()).clone());
                        book.packages.insert(ID.into(), next.clone());
                        rig.unit.package = Some(next);
                    }
                }
                if before_admission { rig.step().await; }
                rig.answer(vec![]).await;
                failed(original, Failure::PEER_GONE);
                assert!(mailbox.is_empty());
                rig.quiet();
            }
        }
    }
}

#[tokio::test]
async fn disabled_units_and_reinstallation_do_not_share_the_previous_commit() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        let never_started = rig.request(Direct, layout("left"));
        rig.kernel.set(ID, "screen", Some(json!("right"))).unwrap();
        rig.step().await;
        rig.batch(vec![Settings(json!("right"))]);
        rig.answer(vec![]).await;
        rig.unit.end_run(false).await;
        rig.unit.phase = Phase::Off;
        rig.unit.show(Status::Off { why: None });
        failed(rig.request(Loader, layout("right")), Failure::NOT_READY);
        let mut replacement = (*rig.package()).clone();
        replacement.manifest = Arc::new(manifest(ID, runtime));
        let replacement = Arc::new(replacement);
        lock(&rig.kernel.0.book).packages.insert(ID.into(), replacement.clone());
        fs::write(rig.kernel.0.kept(ID, "settings.json"), b"{}").unwrap();
        rig.unit.turn_on(replacement, false);
        rig.running();
        failed(never_started, Failure::PEER_GONE);
        rig.success("left", 1).await;
    }
}

#[tokio::test]
async fn rollback_and_reload_use_the_restored_file_even_for_the_same_owner_and_gate() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        let original = rig.package();
        rig.kernel.set(ID, "screen", Some(json!("right"))).unwrap();
        rig.step().await;
        rig.batch(vec![Settings(json!("right"))]);
        rig.answer(vec![]).await;
        rig.unit.end_run(false).await;
        rig.unit.phase = Phase::Resting;
        rig.unit.show(Status::Updating);
        let mut trial = (*original).clone();
        trial.code = None;
        trial.manifest = Arc::new(manifest(ID, runtime));
        let file = rig.kernel.0.kept(ID, "settings.json");
        fs::write(&file, br#"{"screen":"trial"}"#).unwrap();
        let (done, result) = oneshot::channel();
        rig.unit.try_out(Arc::new(trial), None, None, false, done);
        result.await.unwrap().unwrap();
        assert_eq!(rig.unit.settings["screen"], "trial");
        fs::write(&file, br#"{"screen":"restored"}"#).unwrap();
        let (done, result) = oneshot::channel();
        rig.unit.go_back(Some(original.clone()), None, Some((Status::Off { why: None }, false)), done).await;
        result.await.unwrap();
        assert_eq!(rig.unit.settings["screen"], "restored");
        rig.unit.turn_on(original.clone(), false);
        rig.running();
        rig.success("restored", 1).await;
        rig.unit.end_run(false).await;
        rig.unit.phase = Phase::Off;
        fs::write(&file, br#"{"screen":"reloaded"}"#).unwrap();
        rig.unit.turn_on(original, false);
        rig.running();
        failed(rig.request(Direct, layout("restored")), Failure::CANCELLED);
        rig.success("reloaded", 1).await;
    }
}
