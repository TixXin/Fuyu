mod fake;
#[path = "line_install/accept.rs"]
mod accept;

use std::{
    fs,
    sync::{Arc, OnceLock, atomic::Ordering},
};

use app_kernel::{InstallError, News, Patience, Placed, Source, Status};
use fake::{World, lock, plain, quiet};
use fuyu_api::{
    Inbound, Outbound, PluginRuntime, Point, Surface, UserAct, raw,
    view::{Action, Line, Span},
};

const ID: &str = "@sample/line";
const POINTS: &str = r#"points = [
    { kind = "island.line/v2", id = "progress", title = { zh = "进度", en = "Progress" } },
    { kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } },
]"#;

fn at(instance: &str) -> Surface {
    Surface::new(Point::Line, "progress").with_instance(Some(instance.into()))
}

fn line(text: &str) -> Line {
    Line::new()
        .with_spans(vec![Span::new(text)])
        .with_on(Action::of(&"open"))
        .with_ttl_ms(5000)
}

fn put(instance: &str, text: &str) -> Outbound {
    Outbound::Put { surface: at(instance), content: raw(&line(text)).unwrap() }
}

fn posts(mut messages: Vec<Outbound>) -> fake::Act {
    plain(&[], move |message, out| {
        if matches!(message, Inbound::Start(_)) {
            out.said.append(&mut messages);
        }
        Ok(())
    })
}

fn take_placements(world: &World) -> Vec<Surface> {
    lock(&world.news)
        .drain(..)
        .filter_map(|news| match news {
            News::Placed { plugin, surface } if &*plugin == ID => Some(surface),
            _ => None,
        })
        .collect()
}

fn only_line(world: &World) -> Placed {
    let mut lines = world.kernel.placed(Point::Line);
    assert_eq!(lines.len(), 1);
    lines.pop().unwrap()
}

fn expiry_matches(world: &World, due: &Placed) -> bool {
    world.kernel.placed(Point::Line).iter().any(|item| {
        item.plugin == due.plugin && item.surface == due.surface && item.revision == due.revision
    })
}

async fn installed() -> World {
    let world = World::new();
    world.fakes.script("a", || posts(vec![put("one", "1")]));
    world.install(ID, "a", POINTS).await;
    world.up(ID).await;
    assert_eq!(take_placements(&world), [at("one")]);
    world
}

#[tokio::test(start_paused = true)]
async fn identical_trial_posts_replace_the_old_line_once_and_invalidate_its_expiry() {
    let world = Arc::new(installed().await);
    let old = only_line(&world);
    let host = Arc::downgrade(&world);
    let during = Arc::new(OnceLock::new());
    let record = Arc::clone(&during);
    world.fakes.script("b", move || {
        let host = host.clone();
        let record = Arc::clone(&record);
        plain(&[], move |message, out| {
            if matches!(message, Inbound::Render { .. }) {
                let world = host.upgrade().unwrap();
                let visible = (world.kernel.status(ID), only_line(&world), take_placements(&world));
                record.set(visible).unwrap();
            }
            if matches!(message, Inbound::Start(_) | Inbound::Render { .. }) {
                out.said.push(put("one", "1"));
            }
            Ok(())
        })
    });
    world.install(ID, "b", POINTS).await;
    let (status, seen, placements) = during.get().unwrap();
    assert_eq!(*status, Some(Status::Updating));
    assert_eq!(seen.surface, old.surface);
    assert_eq!(seen.revision, old.revision);
    assert_eq!(seen.content.get(), old.content.get());
    assert!(placements.is_empty());
    let new = only_line(&world);
    assert_eq!(new.surface, old.surface);
    assert_eq!(new.content.get(), old.content.get());
    assert!(new.revision > old.revision);
    assert_eq!(take_placements(&world), [at("one")]);
    assert!(!expiry_matches(&world, &old));
    assert!(expiry_matches(&world, &new));
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_edit_in_the_trial_is_published_in_order_and_an_omitted_line_is_removed() {
    let world = installed().await;
    let old = only_line(&world);
    world.fakes.script("b", || posts(vec![put("one", "2"), put("one", "2")]));
    world.install(ID, "b", POINTS).await;
    let edited = only_line(&world);
    assert_eq!(serde_json::from_str::<Line>(edited.content.get()).unwrap(), line("2"));
    assert!(edited.revision > old.revision);
    assert_eq!(take_placements(&world), [at("one")]);

    world.fakes.script("c", || posts(vec![put("one", "2"), put("one", "3"), put("one", "3")]));
    world.install(ID, "c", POINTS).await;
    let last = only_line(&world);
    assert_eq!(serde_json::from_str::<Line>(last.content.get()).unwrap(), line("3"));
    assert!(last.revision > edited.revision);
    assert_eq!(take_placements(&world), [at("one"), at("one")]);

    world.fakes.script("silent", quiet);
    world.install(ID, "silent", POINTS).await;
    assert!(world.kernel.placed(Point::Line).is_empty());
    assert_eq!(take_placements(&world), [at("one")]);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn withdrawing_before_reposting_and_switching_instances_keep_both_notifications() {
    let world = installed().await;
    let old = only_line(&world);
    world.fakes.script("b", || {
        posts(vec![Outbound::Remove { surface: at("one") }, put("one", "1"), put("one", "1")])
    });
    world.install(ID, "b", POINTS).await;
    let repost = only_line(&world);
    assert_eq!(repost.content.get(), old.content.get());
    assert!(repost.revision > old.revision);
    assert_eq!(take_placements(&world), [at("one"), at("one")]);
    world.fakes.script("c", || posts(vec![put("two", "1")]));
    world.install(ID, "c", POINTS).await;
    let moved = only_line(&world);
    assert_eq!(moved.surface, at("two"));
    assert!(moved.revision > repost.revision);
    assert_eq!(take_placements(&world), [at("two"), at("one")]);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn each_instance_gets_one_refresh_and_a_third_still_does_not_fit() {
    let world = World::new();
    world.fakes.script("a", || posts(vec![put("one", "1"), put("two", "1")]));
    world.install(ID, "a", POINTS).await;
    world.up(ID).await;
    let old = world.kernel.placed(Point::Line);
    assert_eq!(take_placements(&world), [at("one"), at("two")]);
    world.fakes.script("b", || {
        posts(vec![put("two", "1"), put("one", "1"), put("two", "1"), put("three", "1")])
    });
    world.install(ID, "b", POINTS).await;
    assert_eq!(take_placements(&world), [at("two"), at("one")]);
    assert_eq!(world.kernel.placed(Point::Line).len(), 2);
    assert!(old.iter().all(|item| !expiry_matches(&world, item)));
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn changing_runtime_and_restoring_the_snapshot_both_publish_a_fresh_line() {
    let world = installed().await;
    let old = only_line(&world);
    world.fakes.node.store(true, Ordering::SeqCst);
    world.fakes.script("b", || posts(vec![put("one", "1")]));
    let folder = world.package(ID, "1.0.0", "b", &format!("runtime = \"node\"\n{POINTS}"));
    fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    let kernel = &world.kernel;
    kernel.install(folder, false, Patience::User).await.unwrap();
    assert_eq!(kernel.plugins()[0].runtime, PluginRuntime::Node);
    let node = only_line(&world);
    assert!(node.revision > old.revision);
    assert_eq!(node.content.get(), old.content.get());
    assert_eq!(take_placements(&world), [at("one")]);
    let snapshot = kernel.snapshots(ID).remove(0);
    kernel.go_back_to(ID, &snapshot.name).await.unwrap();
    assert_eq!(kernel.plugins()[0].runtime, PluginRuntime::Rust);
    let restored = only_line(&world);
    assert!(restored.revision > node.revision);
    assert_eq!(restored.content.get(), old.content.get());
    assert_eq!(take_placements(&world), [at("one")]);
    kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn neither_a_failed_trial_nor_a_failed_commit_exposes_the_candidate_line() {
    for fail_commit in [false, true] {
        let world = installed().await;
        let kernel = &world.kernel;
        let original = kernel.plugins()[0].folder.clone();
        let old = only_line(&world);
        world.fakes.script("a", quiet);
        let roster = world.inside("roster.json");
        world.fakes.script("b", move || {
            let roster = roster.clone();
            let saved = roster.with_extension("saved");
            plain(&[], move |message, out| {
                match message {
                    Inbound::Start(_) => out.said.push(put("one", "candidate")),
                    Inbound::Render { .. } if !fail_commit => return fake::crash(),
                    Inbound::Render { .. } => {
                        fs::rename(&roster, &saved).unwrap();
                        fs::create_dir(&roster).unwrap();
                    }
                    Inbound::Stop { .. } => {
                        fs::remove_dir(&roster).unwrap();
                        fs::rename(&saved, &roster).unwrap();
                    }
                    _ => {}
                }
                Ok(())
            })
        });
        let folder = world.package(ID, "1.0.0", "b", POINTS);
        let error = kernel
            .install_checked(folder, Source::File, Patience::User, None)
            .await
            .unwrap_err();
        assert_eq!(world.heard(ID, "{\"render\":"), 1);
        if fail_commit {
            assert!(matches!(error, InstallError::Failed(_)), "{error:?}");
        } else {
            assert!(matches!(error, InstallError::Refused(_)), "{error:?}");
        }
        world.up(ID).await;
        assert_eq!(kernel.plugins()[0].folder, original);
        assert!(kernel.launched().is_copy_of(ID, &original));
        assert_eq!(only_line(&world).content.get(), old.content.get());
        assert!(expiry_matches(&world, &old));
        assert!(take_placements(&world).is_empty());
        kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_quiet_wake_keeps_the_line_and_normal_reposts_and_edits_refresh_it() {
    let world = installed().await;
    let kernel = &world.kernel;
    let old = only_line(&world);
    world.fakes.script("a", || {
        plain(&[], |message, out| {
            match message {
                Inbound::Start(start) if start.locale == "en" => out.said.push(put("one", "1")),
                Inbound::Act { .. } => out.said.push(put("one", "2")),
                _ => {}
            }
            Ok(())
        })
    });
    world.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
    kernel.visible(ID, at("one"), true);
    world.up(ID).await;
    assert!(expiry_matches(&world, &old));
    assert!(take_placements(&world).is_empty());
    kernel.set_locale("en");
    world.until(|w| !expiry_matches(w, &old)).await;
    let repost = only_line(&world);
    assert_eq!(repost.content.get(), old.content.get());
    assert_eq!(take_placements(&world), [at("one")]);
    kernel.act(ID, at("one"), UserAct::new(Action::of(&"open")));
    world.until(|w| !expiry_matches(w, &repost)).await;
    let edited = only_line(&world);
    assert_eq!(serde_json::from_str::<Line>(edited.content.get()).unwrap(), line("2"));
    assert!(edited.by_user);
    assert_eq!(take_placements(&world), [at("one")]);
    kernel.close().await;
}
