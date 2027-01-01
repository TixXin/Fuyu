use std::io;

use super::*;

#[tokio::test]
async fn a_busy_commit_view_never_cancels_an_existing_direct_reader() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        let direct = rig.send(Direct, layout("left"));
        rig.step().await;
        rig.batch(vec![Call(1, layout("left"))]);
        let queued = rig.send(Loader, layout("left"));
        rig.step().await;
        rig.unit.heard(b"[]", true).await;
        let handle = rig.handle();
        {
            let _publishing = handle.gate.options.write();
            failed(rig.request(Direct, layout("left")), "busy");
            rig.unit.pump();
        }
        failed(queued, "busy");
        assert!(lock(&rig.author.batches).is_empty());
        rig.answer(vec![done(1, "layout", "first")]).await;
        assert_eq!(ready(direct).unwrap().items, [json!("first")]);
        rig.success("left", 3).await;
    }
}

#[tokio::test]
async fn consuming_an_intermediate_notification_cannot_revert_the_latest_commit() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        rig.kernel.set(ID, "screen", Some(json!("right"))).unwrap();
        let intermediate = rig.send(Direct, layout("right"));
        rig.kernel.set(ID, "screen", Some(json!("middle"))).unwrap();
        rig.step().await;
        rig.batch(vec![Settings(json!("right"))]);
        rig.step().await;
        failed(intermediate, Failure::CANCELLED);
        assert!(rig.unit.queue.is_empty());
        rig.step().await;
        rig.answer(vec![]).await;
        rig.batch(vec![Settings(json!("middle"))]);
        rig.answer(vec![]).await;
        rig.success("middle", 1).await;
    }
}

#[tokio::test]
async fn neither_side_of_a_change_can_be_answered_before_the_notification_is_sent() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        let handle = rig.handle();
        let package = rig.package();
        let raw = [("screen".into(), json!("right"))].into();
        {
            let _writing = lock(&rig.kernel.0.setting);
            let (paper, _) = rig.kernel.0.settings_paper(ID).unwrap();
            handle.save_settings(&package, &raw, || paper.save(&serde_json::to_vec(&raw)?)).unwrap();
        }
        assert_eq!(rig.kernel.settings(ID).unwrap()["screen"], "right");
        failed(rig.request(Direct, layout("left")), Failure::CANCELLED);
        assert!(rig.mail.is_empty());
        let ahead = rig.send(Loader, layout("right"));
        handle.tx.send(Msg::Settings(package.settings(&raw))).unwrap();
        rig.step().await;
        failed(ahead, "busy");
        assert!(rig.unit.calm() && lock(&rig.author.batches).is_empty());
        rig.step().await;
        rig.batch(vec![Settings(json!("right"))]);
        rig.answer(vec![]).await;
        rig.success("right", 1).await;
    }
}

#[tokio::test]
async fn an_unresolved_save_is_busy_only_for_affected_readers_and_failure_allows_retry() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        rig.previous();
        let old = rig.send(Direct, layout("left"));
        let style = query("style", "dark", "");
        let other = rig.send(Loader, style.clone());
        rig.step().await;
        rig.step().await;
        rig.answer(vec![]).await;
        rig.batch(vec![Call(1, layout("left")), Call(2, style.clone())]);
        let waiting = rig.send(Loader, layout("left"));
        rig.step().await;
        rig.answer(vec![done(2, "style", "plain")]).await;
        rig.batch(vec![Call(3, layout("left"))]);
        assert_eq!(ready(other).unwrap().items, [json!("plain")]);
        let queued = rig.send(Loader, layout("left"));
        let unaffected = rig.send(Loader, style.clone());
        rig.step().await;
        rig.step().await;
        rig.unit.heard(b"[]", true).await;
        let handle = rig.handle();
        let raw = [("screen".into(), json!("right"))].into();
        let result = handle.save_settings(&rig.package(), &raw, || {
            failed(rig.request(Direct, layout("left")), "busy");
            failed(rig.request(Direct, layout("right")), "busy");
            rig.unit.pump();
            rig.batch(vec![Call(5, style)]);
            Err(io::Error::other("disk full"))
        });
        assert!(result.is_err() && rig.mail.is_empty());
        failed(queued, "busy");
        rig.answer(vec![done(3, "layout", "third"), done(5, "style", "fifth"), done(1, "layout", "first")]).await;
        for (request, value) in [(waiting, "third"), (unaffected, "fifth"), (old, "first")] {
            assert_eq!(ready(request).unwrap().items, [json!(value)]);
        }
        assert_eq!(rig.kernel.settings(ID).unwrap()["screen"], "left");
        rig.success("left", 6).await;
    }
}

#[tokio::test]
async fn the_effective_value_survives_an_explicit_default_a_noop_and_an_unrelated_write() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        rig.previous();
        let request = rig.send(Direct, layout("left"));
        rig.step().await;
        rig.release(vec![]);
        let kernel = &rig.kernel;
        let initial = kernel.settings_snapshot(ID).await.unwrap();
        let values = [("screen".into(), json!("left"))].into();
        let saved = kernel.patch_settings(ID, &initial, values, Default::default()).await.unwrap();
        assert!(saved.is_set("screen") && !initial.is_set("screen"));
        let same = [("screen".into(), json!("left"))].into();
        kernel.patch_settings(ID, &saved, same, Default::default()).await.unwrap();
        assert!(!kernel.adopt(ID, "screen", json!("right")).unwrap());
        kernel.set(ID, "note", Some(json!("new"))).unwrap();
        kernel.set(ID, "screen", None).unwrap();
        assert_eq!(rig.mail.len(), 4);
        rig.step().await;
        rig.batch(vec![Call(1, layout("left"))]);
        for _ in 0..3 { rig.step().await; }
        rig.answer(vec![done(1, "layout", "ok")]).await;
        assert_eq!(ready(request).unwrap().items, [json!("ok")]);
        rig.batch(vec![Settings(json!("left")), Settings(json!("left")), Settings(json!("left"))]);
        rig.answer(vec![]).await;
        rig.quiet();
    }
}

#[tokio::test]
async fn clearing_a_written_choice_restores_the_declared_default_before_delivery() {
    for runtime in [Rust, Node] {
        for patch in [false, true] {
            let world = World::new();
            let mut rig = Rig::new(&world, ID, runtime);
            rig.kernel.set(ID, "screen", Some(json!("right"))).unwrap();
            rig.step().await;
            rig.batch(vec![Settings(json!("right"))]);
            let old = rig.send(Direct, layout("right"));
            rig.step().await;
            rig.release(vec![]);
            if patch {
                let before = rig.kernel.settings_snapshot(ID).await.unwrap();
                let clear = ["screen".to_owned()].into();
                let saved = rig.kernel.patch_settings(ID, &before, Values::new(), clear).await.unwrap();
                assert!(!saved.is_set("screen") && saved.values()["screen"] == "left");
            } else {
                rig.kernel.set(ID, "screen", None).unwrap();
            }
            rig.step().await;
            failed(old, Failure::CANCELLED);
            assert!(rig.unit.calm() && lock(&rig.author.batches).is_empty());
            rig.step().await;
            rig.batch(vec![Settings(json!("left"))]);
            rig.answer(vec![]).await;
            rig.success("left", 2).await;
        }
    }
}

#[tokio::test]
async fn a_full_batch_carries_the_original_query_into_the_next_commit_check() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        for _ in 0..256 {
            rig.unit.say(&Inbound::Drive { name: "x".into(), value: 0., final_value: true });
        }
        let old = rig.send(Loader, layout("left"));
        rig.step().await;
        rig.batch((0..256).map(|_| Drive).collect());
        assert_eq!(rig.unit.queue.len(), 1);
        rig.release(vec![]);
        rig.kernel.set(ID, "screen", Some(json!("right"))).unwrap();
        rig.step().await;
        failed(old, Failure::CANCELLED);
        assert!(rig.unit.calm() && lock(&rig.author.batches).is_empty());
        rig.step().await;
        rig.batch(vec![Settings(json!("right"))]);
        rig.answer(vec![]).await;
        rig.success("right", 2).await;
    }
}

#[tokio::test]
async fn a_fully_refused_batch_leaves_a_wakeup_for_the_next_reader_even_if_saving_fails() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let mut rig = Rig::new(&world, ID, runtime);
        rig.previous();
        let mut pending = Vec::new();
        for _ in 0..256 {
            pending.push(rig.send(Loader, layout("left")));
            rig.step().await;
        }
        let style = query("style", "dark", "");
        let tail = rig.send(Loader, style.clone());
        rig.step().await;
        rig.unit.heard(b"[]", true).await;
        let raw = [("screen".into(), json!("right"))].into();
        let result = rig.handle().save_settings(&rig.package(), &raw, || {
            rig.unit.pump();
            Err(io::Error::other("disk full"))
        });
        assert!(result.is_err() && lock(&rig.author.batches).is_empty());
        assert_eq!((rig.unit.queue.len(), rig.mail.len()), (1, 1));
        rig.step().await;
        rig.batch(vec![Call(257, style)]);
        rig.answer(vec![done(257, "style", "ok")]).await;
        assert_eq!(ready(tail).unwrap().items, [json!("ok")]);
        for request in pending {
            assert!(request.await.unwrap_err().is("busy"));
        }
        rig.quiet();
    }
}
