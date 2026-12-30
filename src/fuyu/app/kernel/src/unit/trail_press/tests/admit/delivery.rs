use std::sync::atomic::Ordering;

use fuyu_api::{Outbound, view::{Amount, Trail}};
use tokio::time::timeout;

use super::*;
use crate::{Patience, fake::{World, plain}, unit::{After, UnitHandle, UnitSeed}};

#[tokio::test(start_paused = true)]
async fn a_full_batch_defers_an_admitted_press_and_rechecks_the_install_before_encoding() {
    for runtime in [Rust, Node] {
        for by_size in [false, true] {
            for replace in [false, true] {
                let (k, mut u, mut mail) = setup(runtime);
                let author = running(&mut u);
                let mut target = surface();
                if by_size {
                    target.instance = Some("x".repeat(crate::BATCH_LIMIT - 8192));
                }
                let at = Instant::now();
                let receipt = k.submit_trail(&u.id, &selected(&k, &u), target.clone(), Action::of(&0)).unwrap();
                u.hear(mail.try_recv().unwrap()).await;
                assert_eq!(receipt.await, Queued);
                if by_size {
                    u.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
                } else {
                    for id in 0..256 {
                        u.say_first(&Inbound::Cancel { id });
                    }
                }
                u.pump();
                assert!(u.turn.is_some() && u.queue.len() == 1 && u.wants_to_run());
                assert!(lock(&author.0).is_empty());
                untouched(&u);
                u.heard(b"[]", true).await;
                advance(Duration::from_secs(12)).await;
                if replace {
                    let next = another(&u, runtime, "1");
                    install(&u, next.clone());
                    u.package = Some(next);
                }
                u.pump();
                assert!(mail.is_empty() && u.queue.is_empty());
                if replace {
                    assert!(u.calm() && lock(&author.0).is_empty());
                    untouched(&u);
                } else {
                    assert_eq!(*lock(&author.0), [(target, Action::of(&0))]);
                    let cause = u.causes.of(Some(u.next));
                    assert_eq!((cause.by_user, u.user_at), (Some(at), Some(at)));
                    assert!(!cause.is_by_user() && cause.click.is_none());
                }
            }
        }
    }
}

fn progress(value: f64) -> Outbound {
    let item = Trail::new().with_name("进度".into()).with_on(Action::of(&false))
        .with_progress(Some(Amount::Value(value)));
    Outbound::Put { surface: surface(), content: raw(&item).unwrap() }
}

async fn next(u: &mut Unit, mail: &mut mpsc::UnboundedReceiver<Msg>, expected: impl FnOnce(&Msg) -> bool) {
    let msg = timeout(Duration::from_secs(10), mail.recv()).await.unwrap().unwrap();
    assert!(expected(&msg));
    u.hear(msg).await;
}

async fn launch(u: &mut Unit, mail: &mut mpsc::UnboundedReceiver<Msg>) {
    next(u, mail, |m| matches!(m, Msg::Launched { .. })).await;
    u.pump();
    next(u, mail, |m| matches!(m, Msg::Answer { .. })).await;
    assert!(matches!(u.phase, Phase::Running));
}

#[tokio::test(start_paused = true)]
async fn two_clicks_wake_one_copy_and_the_author_receives_both_after_progress_changes() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let k = &world.kernel;
        let (tx, mut mail) = mpsc::unbounded_channel();
        let seed = UnitSeed {
            id: "@sample/progress".into(), shared: k.0.clone(), tx,
            status: Arc::new(Mutex::new(Status::Off { why: None })), slowed: Arc::default(),
        };
        let mut u = Unit::new(&seed);
        lock(&k.0.book).units.insert(seed.id, UnitHandle {
            tx: seed.tx, status: seed.status, slowed: seed.slowed, gate: Arc::default(), task: Arc::default(),
        });
        let (sent, mut received) = mpsc::unbounded_channel();
        world.fakes.node.store(true, Ordering::SeqCst);
        world.fakes.script("progress", move || {
            let sent = sent.clone();
            plain(&[], move |message, out| {
                match message {
                    Inbound::Start(_) => out.said.push(progress(0.1)),
                    Inbound::Act { seq, surface, act } => {
                        sent.send((*seq, surface.clone(), act.action.clone())).unwrap();
                    }
                    _ => {}
                }
                Ok(())
            })
        });
        let points = r#"points = [
            { kind = "island.collapsed/v2", id = "progress", title = { zh = "进度", en = "Progress" } }
        ]"#;
        let more = format!("runtime = \"{}\"\n{points}", runtime.as_str());
        let folder = world.package(&u.id, "1.0.0", "progress", &more);
        if runtime == Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        k.install(folder, false, Patience::User).await.unwrap();
        next(&mut u, &mut mail, |m| matches!(m, Msg::On { .. })).await;
        launch(&mut u, &mut mail).await;
        let owner = selected(k, &u);
        let (old, stamp) = k.placed_trails().remove(0);
        u.stop(After::Idle);
        u.pump();
        next(&mut u, &mut mail, |m| matches!(m, Msg::Answer { .. })).await;
        assert_eq!(k.status(&u.id), Some(Status::Idle));

        let first = Instant::now();
        let a = k.submit_trail(&u.id, &owner, old.surface.clone(), Action::of(&false)).unwrap();
        advance(Duration::from_millis(100)).await;
        let second = Instant::now();
        let b = k.submit_trail(&u.id, &owner, old.surface.clone(), Action::of(&false)).unwrap();
        assert_eq!(mail.len(), 2);
        u.obey(progress(0.5));
        let (updated, current) = k.placed_trails().remove(0);
        assert_ne!(old.revision, updated.revision);
        assert!(stamp.same_action(&current) && stamp.same_presence(&current));
        next(&mut u, &mut mail, |m| matches!(m, Msg::TrailPress(..))).await;
        assert_eq!(a.await, Queued);
        u.tick().await;
        assert!(matches!(u.phase, Phase::Launching));
        next(&mut u, &mut mail, |m| matches!(m, Msg::TrailPress(..))).await;
        assert_eq!(b.await, Queued);
        assert!(u.queue.len() == 2 && u.user_at.is_none() && received.is_empty());
        advance(Duration::from_secs(12)).await;
        launch(&mut u, &mut mail).await;
        assert_eq!(world.fakes.launches.load(Ordering::SeqCst), 2);
        assert!(u.user_at.is_none() && received.is_empty());
        u.pump();
        assert!(u.turn.is_some() && u.queue.is_empty() && received.is_empty());
        next(&mut u, &mut mail, |m| matches!(m, Msg::Answer { .. })).await;
        for pressed in [first, second] {
            let (seq, at, action) = received.try_recv().unwrap();
            assert_eq!((at, action), (surface(), Action::of(&false)));
            let cause = u.causes.of(Some(seq));
            assert_eq!(cause.by_user, Some(pressed));
            assert!(!cause.is_by_user() && cause.click.is_none() && cause.window.is_none());
        }
        assert_eq!(u.user_at, Some(second));
        assert!(received.is_empty() && u.calm() && mail.is_empty());
        u.end_run(false).await;
        drop((u, mail));
        k.close().await;
    }
}
