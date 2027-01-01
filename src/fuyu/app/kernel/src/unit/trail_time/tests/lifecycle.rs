use std::sync::atomic::Ordering;

use super::*;
use crate::{News, Patience, Why, fake::{self, World}};

const ID: &str = "@sample/progress";
const POINTS: &str = r#"points = [
    { kind = "island.collapsed/v2", id = "job", title = { zh = "进度", en = "Progress" } },
    { kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } }
]"#;

fn folder(world: &World, runtime: PluginRuntime, name: &str) -> std::path::PathBuf {
    let manifest = format!("runtime = \"{}\"\n{POINTS}", runtime.as_str());
    let folder = world.package(ID, "1.0.0", name, &manifest);
    if runtime == Node {
        world.fakes.node.store(true, Ordering::SeqCst);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

async fn install(world: &World, runtime: PluginRuntime, name: &str, ttl: u64) {
    world.fakes.script(name, move || fake::plain(&[], move |message, out| {
        if matches!(message, Inbound::Start(_)) {
            out.said.push(post(runtime, &at("job"), Some(ttl)));
        }
        Ok(())
    }));
    world.kernel.install(folder(world, runtime, name), false, Patience::User).await.unwrap();
    world.up(ID).await;
}

fn placements(world: &World) -> Vec<Surface> {
    lock(&world.news).iter().filter_map(|news| match news {
        News::Placed { plugin, surface } if &**plugin == ID => Some(surface.clone()),
        _ => None,
    }).collect()
}

#[tokio::test(start_paused = true)]
async fn the_unit_wakes_for_removal_while_the_plugin_stays_asleep() {
    for runtime in [Rust, Node] {
        let world = World::with(crate::Limits { idle: Duration::from_secs(1), ..fake::quick() });
        install(&world, runtime, "clock", 5000).await;
        world.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
        assert_eq!(world.fakes.running(ID), 0);
        assert_eq!(placements(&world), [at("job")]);
        assert_eq!(world.kernel.placed_trails().len(), 1);
        world.until(|w| placements(w).len() == 2).await;
        assert_eq!(world.kernel.0.board.remove(&Arc::from(ID), &at("job")), None);
        advance(FIVE).await;
        assert_eq!(placements(&world), [at("job"), at("job")]);
        assert_eq!(world.kernel.status(ID), Some(Status::Idle));
        assert_eq!(world.fakes.running(ID), 0);
        assert_eq!(world.heard(ID, "\"start\""), 1);
        assert_eq!(world.heard(ID, "\"closed\""), 0);
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn held_replacements_start_on_acceptance_even_with_the_same_bytes_and_version() {
    for (first, next) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let (k, mut u, _mail) = setup(first);
        let a = at("job");
        send(&mut u, &[post(first, &a, Some(5000))]).await;
        let (old, _) = row(&k, &a);
        let due = k.0.board.next_trail(&u.id).unwrap();
        u.end_run(false).await;
        let mut package = u.package.as_deref().unwrap().clone();
        Arc::make_mut(&mut package.manifest).runtime = next;
        u.package = Some(Arc::new(package));
        u.phase = Phase::Running;
        u.copy = Some(Arc::new(Recorder::default()));
        u.held = Some(Default::default());
        u.show(Status::Updating);
        send(&mut u, &[post(next, &a, Some(5000))]).await;
        advance(Duration::from_secs(4)).await;
        u.tick().await;
        assert_eq!(row(&k, &a).0.revision, old.revision);
        {
            let mut book = lock(&k.0.book);
            book.packages.insert(u.id.clone(), u.package.clone().unwrap());
            book.roster.plugins.get_mut(&*u.id).unwrap().runtime = next;
        }
        u.accept();
        let (new, _) = row(&k, &a);
        assert!(new.revision > old.revision);
        assert_eq!(u.trail_deadline.as_ref().unwrap().at, Instant::now() + FIVE);
        advance(Duration::from_secs(1)).await;
        assert!(k.0.board.expire_trail(due, Instant::now()).is_none());
        u.tick().await;
        assert_eq!(row(&k, &a).0.revision, new.revision);
        advance(Duration::from_secs(4)).await;
        u.tick().await;
        assert!(k.placed_trails().is_empty() && u.trail_deadline.is_none());
    }
}

#[tokio::test(start_paused = true)]
async fn an_expired_old_publication_is_not_resurrected_by_dropping_the_trial_buffer() {
    for runtime in [Rust, Node] {
        let (k, mut u, _mail) = setup(runtime);
        let a = at("job");
        send(&mut u, &[post(runtime, &a, Some(5000))]).await;
        u.held = Some(Default::default());
        u.show(Status::Updating);
        send(&mut u, &[post(runtime, &a, None)]).await;
        advance(FIVE).await;
        u.tick().await;
        u.end_run(false).await;
        assert!(k.placed_trails().is_empty() && u.trail_deadline.is_none());
        assert_eq!(k.0.board.remove(&u.id, &a), None);
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_trial_rolls_back_without_cancelling_or_renewing_the_old_clock() {
    for (old, trial) in [(Rust, Node), (Node, Rust)] {
        let world = World::new();
        install(&world, old, "first", 60000).await;
        let k = &world.kernel;
        let a = at("job");
        let (placed, held) = row(k, &a);
        let end = k.0.board.next_trail(&placed.plugin).unwrap().at;
        world.fakes.script("first", fake::quiet);
        world.fakes.script("broken", move || fake::plain(&[], move |message, out| {
            match message {
                Inbound::Start(_) => out.said.push(post(trial, &at("job"), None)),
                Inbound::Render { .. } => return fake::crash(),
                _ => {}
            }
            Ok(())
        }));
        assert!(k.install(folder(&world, trial, "broken"), false, Patience::User).await.is_err());
        world.up(ID).await;
        let (same, stamp) = row(k, &a);
        assert_eq!(same.revision, placed.revision);
        assert!(stamp.same_action(&held));
        assert_eq!(k.0.board.next_trail(&placed.plugin).unwrap().at, end);
        assert_eq!(placements(&world), [a]);
        advance(end.saturating_duration_since(Instant::now())).await;
        world.until(|w| placements(w).len() == 2).await;
        assert!(Instant::now() >= end && k.placed_trails().is_empty());
        k.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn new_instances_can_fill_both_slots_and_an_install_without_code_leaves_no_timer() {
    for runtime in [Rust, Node] {
        let (k, mut u, _mail) = setup(runtime);
        send(&mut u, &[post(runtime, &at("old"), Some(5000)), post(runtime, &at("other"), None)]).await;
        u.end_run(false).await;
        u.held = Some(Default::default());
        u.copy = Some(Arc::new(Recorder::default()));
        u.phase = Phase::Running;
        let a = at("job").with_instance(Some("a".into()));
        let b = at("job").with_instance(Some("b".into()));
        send(&mut u, &[post(runtime, &a, Some(20000)), post(runtime, &b, Some(10000))]).await;
        u.accept();
        advance(FIVE).await;
        u.tick().await;
        assert_eq!(k.placed(Point::Collapsed).into_iter().map(|p| p.surface).collect::<Vec<_>>(), [a, b]);
        u.end_run(false).await;
        Arc::make_mut(u.package.as_mut().unwrap()).code = None;
        u.held = Some(Default::default());
        u.accept();
        assert!(k.placed_trails().is_empty() && u.next_deadline().is_none());
    }
}

#[tokio::test(start_paused = true)]
async fn switching_runtime_restoring_and_uninstalling_leave_only_the_new_publication() {
    let world = World::new();
    let k = &world.kernel;
    let a = at("job");
    install(&world, Rust, "first", 60000).await;
    let (old, _) = row(k, &a);
    let stale = k.0.board.next_trail(&old.plugin).unwrap();
    install(&world, Node, "second", 60000).await;
    let node = row(k, &a).0;
    assert!(node.revision > old.revision);
    let snapshot = k.snapshots(ID).remove(0);
    k.go_back_to(ID, &snapshot.name).await.unwrap();
    world.up(ID).await;
    let restored = row(k, &a).0;
    assert!(restored.revision > node.revision);
    assert_eq!(k.plugins()[0].runtime, Rust);
    assert_eq!(placements(&world), [a.clone(), a.clone(), a.clone()]);
    k.turn_off(ID, Why::User).await.unwrap();
    assert!(k.placed_trails().is_empty() && k.0.board.next_trail(&old.plugin).is_none());
    k.uninstall(ID, false).await.unwrap();
    install(&world, Node, "new", 0).await;
    let current = row(k, &a).0;
    advance(Duration::from_secs(65)).await;
    assert!(k.0.board.expire_trail(stale, Instant::now()).is_none());
    assert_eq!(row(k, &a).0.revision, current.revision);
    assert_eq!(placements(&world), vec![a; 5]);
    k.close().await;
}

#[tokio::test(start_paused = true)]
async fn concurrent_deadlines_retire_once_per_surface_and_shutdown_drops_the_remaining_timer() {
    for runtime in [Rust, Node] {
        let world = World::new();
        let k = &world.kernel;
        let left = at("job").with_instance(Some("left".into()));
        let right = at("job").with_instance(Some("right".into()));
        let (a, b) = (left.clone(), right.clone());
        world.fakes.script("pair", move || {
            let (a, b) = (a.clone(), b.clone());
            fake::plain(&[], move |message, out| {
                if matches!(message, Inbound::Start(_)) {
                    out.said.push(post(runtime, &a, Some(5000)));
                    out.said.push(post(runtime, &b, Some(5000)));
                    out.said.push(post(runtime, &at("job"), Some(1)));
                    out.said.push(Outbound::Put { surface: a.clone(), content: raw(&json!({"ttl_ms":0})).unwrap() });
                }
                Ok(())
            })
        });
        k.install(folder(&world, runtime, "pair"), false, Patience::User).await.unwrap();
        world.up(ID).await;
        assert_eq!(placements(&world), [left.clone(), right.clone()]);
        advance(FIVE).await;
        world.until(|w| placements(w).len() == 4).await;
        let all = placements(&world);
        for surface in [&left, &right] {
            assert_eq!(all.iter().filter(|one| *one == surface).count(), 2);
            assert_eq!(k.0.board.remove(&Arc::from(ID), surface), None);
        }
        assert_eq!(world.heard(ID, "\"closed\""), 0);
        install(&world, runtime, "long", u64::MAX).await;
        assert_eq!(k.placed_trails().len(), 1);
        k.close().await;
        assert!(k.placed_trails().is_empty());
        assert!(k.0.board.next_trail(&Arc::from(ID)).is_none());
    }
}
