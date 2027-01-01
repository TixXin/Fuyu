mod fake;
#[path = "line_expiry/rotation.rs"]
mod rotation;

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, atomic::Ordering},
};

use app_kernel::{Kernel, News, Patience, Placed, Status};
use fake::{Act, World, lock, plain};
use fuyu_api::{
    Closed, Inbound, Outbound, PluginRuntime::{self, Node, Rust}, Point, Surface, raw,
    view::{Line, Span},
};

const ID: &str = "@sample/line";
const POINTS: &str = r#"points = [
    { kind = "island.line/v2", id = "progress", title = { zh = "进度", en = "Progress" } },
    { kind = "island.line/v2", id = "count", title = { zh = "计数", en = "Count" } },
    { kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } },
]
commands = [{ id = "sync", title = { zh = "同步", en = "Sync" } }]"#;

type Received = Arc<Mutex<Vec<(&'static str, Surface)>>>;

fn surface() -> Surface {
    Surface::new(Point::Line, "progress").with_instance(Some("a#b".into()))
}

fn post() -> Outbound {
    let line = Line::new().with_spans(vec![Span::new("八秒")]).with_ttl_ms(8000);
    Outbound::Put { surface: surface(), content: raw(&line).unwrap() }
}

fn script(name: &'static str, received: &Received, publish: bool) -> Act {
    let received = received.clone();
    plain(&[], move |message, out| {
        match message {
            Inbound::Start(_) | Inbound::Render { .. } if publish => out.said.push(post()),
            Inbound::Closed { surface, why: Closed::Expired } => {
                lock(&received).push((name, surface.clone()));
                out.said.push(post());
            }
            Inbound::Command { id, input, .. } => {
                if input.is_some() {
                    out.said.push(post());
                }
                out.done(*id, serde_json::Value::Null);
            }
            _ => {}
        }
        Ok(())
    })
}

fn package(world: &World, name: &str, runtime: PluginRuntime) -> PathBuf {
    let manifest = format!("runtime = \"{}\"\n{POINTS}", runtime.as_str());
    let folder = world.package(ID, "1.0.0", name, &manifest);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

async fn install(world: &World, name: &str, runtime: PluginRuntime) {
    let folder = package(world, name, runtime);
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(ID).await;
    assert_eq!(world.kernel.plugins()[0].runtime, runtime);
}

async fn first(runtime: PluginRuntime) -> (World, Received) {
    let world = World::new();
    world.fakes.node.store(true, Ordering::SeqCst);
    let received = Received::default();
    let log = received.clone();
    world.fakes.script("a", move || script("a", &log, true));
    install(&world, "a", runtime).await;
    (world, received)
}

fn line(kernel: &Kernel) -> Placed {
    let mut lines = kernel.placed(Point::Line);
    assert_eq!(lines.len(), 1);
    let placed = lines.pop().unwrap();
    assert_eq!(placed.surface, surface());
    placed
}

fn expire(kernel: &Kernel, revision: u64) -> bool {
    kernel.close_line(ID, surface(), revision, Closed::Expired)
}

async fn sync(kernel: &Kernel) {
    kernel.command(ID, "sync", None).await.unwrap();
}

fn placements(world: &World) -> Vec<Surface> {
    lock(&world.news).iter().filter_map(|news| match news {
        News::Placed { plugin, surface } if &**plugin == ID => Some(surface.clone()),
        _ => None,
    }).collect()
}

#[tokio::test(start_paused = true)]
async fn a_due_line_between_stop_and_trial_or_just_before_start_cannot_reach_the_candidate() {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        for before_trial in [true, false] {
            let (world, received) = first(from).await;
            let k = &world.kernel;
            let original = line(k);
            let revision = original.revision;
            lock(&world.news).clear();
            let observed = Arc::new(OnceLock::new());
            let record = observed.clone();
            let weak = Arc::downgrade(k);
            let due = move || {
                let kernel = weak.upgrade().unwrap();
                let result = (kernel.status(ID), line(&kernel).revision, expire(&kernel, revision));
                assert!(kernel.placed(Point::Line).is_empty());
                record.set(result).unwrap();
            };
            let log = received.clone();
            if before_trial {
                *lock(&world.fakes.stopping) = Some(Box::pin(async move { due() }));
                world.fakes.script("b", move || script("b", &log, true));
            } else {
                world.fakes.script("b", move || {
                    due();
                    script("b", &log, true)
                });
            }
            install(&world, "b", to).await;
            assert_eq!(observed.get(), Some(&(Some(Status::Updating), revision, false)));
            let fresh = line(k);
            assert_eq!(fresh.content.get(), original.content.get());
            assert!(fresh.revision > revision);
            assert_eq!(lock(&world.news).iter().filter(|news| matches!(news,
                News::Placed { plugin, surface: at } if &**plugin == ID && *at == surface()
            )).count(), 1);
            assert!(!expire(k, revision));
            sync(k).await;
            assert!(lock(&received).is_empty());
            assert!(expire(k, fresh.revision));
            sync(k).await;
            assert_eq!(*lock(&received), [("b", surface())]);
            assert!(line(k).revision > fresh.revision);
            k.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn an_expiry_can_repost_and_neither_a_snapshot_nor_a_reinstall_inherits_it() {
    for runtime in [Rust, Node] {
        let (world, received) = first(runtime).await;
        let k = &world.kernel;
        let original = line(k);
        assert!(expire(k, original.revision));
        sync(k).await;
        let repost = line(k);
        assert_eq!(original.content.get(), repost.content.get());
        assert!(repost.revision > original.revision);
        assert_eq!(*lock(&received), [("a", surface())]);
        let log = received.clone();
        world.fakes.script("b", move || script("b", &log, true));
        install(&world, "b", if runtime == Rust { Node } else { Rust }).await;
        let b = line(k);
        let snapshot = k.snapshots(ID).remove(0);
        let log = received.clone();
        world.fakes.script("a", move || script("restored", &log, true));
        k.go_back_to(ID, &snapshot.name).await.unwrap();
        let restored = line(k);
        assert!(restored.revision > b.revision && b.revision > repost.revision);
        assert!(!expire(k, repost.revision) && !expire(k, b.revision));
        assert!(expire(k, restored.revision));
        sync(k).await;
        let previous = line(k);
        k.uninstall(ID, false).await.unwrap();
        let log = received.clone();
        world.fakes.script("again", move || script("again", &log, true));
        install(&world, "again", runtime).await;
        let again = line(k);
        assert!(again.revision > previous.revision);
        assert!(!expire(k, previous.revision));
        assert!(expire(k, again.revision));
        sync(k).await;
        assert_eq!(*lock(&received), [("a", surface()), ("restored", surface()), ("again", surface())]);
        k.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_trial_preserves_the_old_line_but_cannot_renew_its_run() {
    for runtime in [Rust, Node] {
        let (world, received) = first(runtime).await;
        let k = &world.kernel;
        let original = line(k);
        let log = received.clone();
        world.fakes.script("a", move || script("resumed", &log, false));
        world.fakes.script("broken", || plain(&[], |message, out| {
            match message {
                Inbound::Start(_) => out.said.push(post()),
                Inbound::Render { .. } => return fake::crash(),
                _ => {}
            }
            Ok(())
        }));
        let folder = package(&world, "broken", runtime);
        assert!(k.install(folder, false, Patience::User).await.is_err());
        world.up(ID).await;
        assert_eq!(world.heard(ID, "{\"render\":"), 1);
        assert_eq!(line(k).revision, original.revision);
        assert!(!expire(k, original.revision));
        assert!(k.placed(Point::Line).is_empty());
        k.command(ID, "sync", Some(true.into())).await.unwrap();
        let fresh = line(k);
        assert!(fresh.revision > original.revision && lock(&received).is_empty());
        assert!(expire(k, fresh.revision));
        sync(k).await;
        assert_eq!(*lock(&received), [("resumed", surface())]);
        k.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn an_idle_expiry_does_not_launch_a_copy_or_wait_for_the_next_one() {
    let (world, received) = first(Node).await;
    let k = &world.kernel;
    let revision = line(k).revision;
    world.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
    let launches = world.fakes.launches.load(Ordering::SeqCst);
    lock(&world.news).clear();
    assert!(!expire(k, revision));
    assert!(k.placed(Point::Line).is_empty());
    assert!(!expire(k, revision));
    assert_eq!(placements(&world), [surface()]);
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches);
    assert_eq!(k.status(ID), Some(Status::Idle));
    sync(k).await;
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches + 1);
    assert!(lock(&received).is_empty());
    k.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_resource_only_install_does_not_save_the_old_expiry_for_the_next_plugin() {
    let (world, received) = first(Rust).await;
    let k = &world.kernel;
    let revision = line(k).revision;
    let observed = Arc::new(OnceLock::new());
    let record = observed.clone();
    let weak = Arc::downgrade(k);
    lock(&world.news).clear();
    *lock(&world.fakes.stopping) = Some(Box::pin(async move {
        record.set(expire(&weak.upgrade().unwrap(), revision)).unwrap();
    }));
    let folder = world.package(ID, "1.0.0", "theme", r#"themes = [{id = "day"}]"#);
    fs::remove_file(folder.join("plugin.wasm")).unwrap();
    k.install(folder, false, Patience::User).await.unwrap();
    assert_eq!(observed.get(), Some(&false));
    assert_eq!(k.status(ID), Some(Status::Idle));
    assert!(k.placed(Point::Line).is_empty());
    assert_eq!(placements(&world), [surface()]);
    assert!(!expire(k, revision));
    let log = received.clone();
    world.fakes.script("b", move || script("b", &log, true));
    install(&world, "b", Node).await;
    sync(k).await;
    assert!(lock(&received).is_empty());
    assert!(expire(k, line(k).revision));
    sync(k).await;
    assert_eq!(*lock(&received), [("b", surface())]);
    k.close().await;
}
