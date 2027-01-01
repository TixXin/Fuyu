use super::*;

async fn next(rig: &mut Rig, expected: impl FnOnce(&Msg) -> bool) {
    let msg = tokio::time::timeout(Duration::from_secs(10), rig.mail.recv()).await.unwrap().unwrap();
    assert!(expected(&msg));
    rig.unit.hear(msg).await;
}

#[tokio::test]
async fn two_plain_gestures_before_and_during_first_start_wake_one_copy_and_arrive_once_each() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::bar(runtime);
        let mut installed = bar_manifest(runtime);
        installed.commands[0].opens_island = false;
        installed.commands[0].extra.clear();
        let mut package = rig.package(installed);
        let path = rig.world.home.path().join(if runtime == Node { "plugin.mjs" } else { "plugin.wasm" });
        std::fs::write(&path, "bar").unwrap();
        Arc::make_mut(&mut package).code = Some(path);
        rig.register(&package);
        rig.unit.package = Some(package);
        let received = Arc::new(Mutex::new(Vec::new()));
        let author = received.clone();
        rig.world.fakes.script("bar", move || {
            let author = author.clone();
            crate::fake::plain(&[], move |message, out| {
                if let Inbound::Command { id, command, input } = message {
                    assert!(input.is_none());
                    lock(&author).push(command.clone());
                    out.done(*id, json!(null));
                }
                Ok(())
            })
        });
        let first = rig.gesture();
        assert_eq!(rig.mail.len(), 1);
        assert!(!rig.unit.wants_to_run());
        rig.receive(1).await;
        assert!(rig.unit.wants_to_run());
        rig.unit.tick().await;
        next(&mut rig, |msg| matches!(msg, Msg::Launched { .. })).await;
        assert!(matches!(rig.unit.phase, Phase::Starting { .. }));
        rig.unit.pump();
        let second = rig.gesture();
        next(&mut rig, |msg| matches!(msg, Msg::Ask(_))).await;
        next(&mut rig, |msg| matches!(msg, Msg::Answer { .. })).await;
        assert!(matches!(rig.unit.phase, Phase::Running));
        assert_eq!(rig.unit.queue.len(), 2);
        assert!(lock(&received).is_empty() && rig.opened().is_empty());
        rig.unit.pump();
        next(&mut rig, |msg| matches!(msg, Msg::Answer { .. })).await;
        assert!(first.await.unwrap().is_none() && second.await.unwrap().is_none());
        assert_eq!(rig.world.fakes.launches.load(Ordering::SeqCst), 1);
        assert_eq!(*lock(&received), [COMMAND, COMMAND]);
        assert!(rig.unit.calm() && rig.mail.is_empty() && rig.opened().is_empty());
        rig.unit.end_run(false).await;
        drop((rig.unit, rig.mail));
        rig.world.kernel.close().await;
    }
}
