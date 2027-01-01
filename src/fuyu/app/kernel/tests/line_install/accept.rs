use std::{path::PathBuf, sync::Mutex};

use app_kernel::{Kernel, KernelRef, Options, Refusal};
use fuyu_api::{Closed, PluginRuntime::{Node, Rust}, view::{Banner, Trail}};

use super::*;

const OTHER: &str = "@sample/other";
type History = Arc<Mutex<Vec<(Surface, Vec<Placed>)>>>;

fn observed() -> (World, History) {
    let home = Arc::new(tempfile::tempdir().unwrap());
    let fakes = Arc::new(fake::Fakes::default());
    fakes.node.store(true, Ordering::SeqCst);
    let news: Arc<Mutex<Vec<News>>> = Arc::default();
    let history = History::default();
    let host = Arc::new(OnceLock::<KernelRef>::new());
    let (log, frames, current) = (news.clone(), history.clone(), host.clone());
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("plugins"),
        runner: Arc::new(fake::FakeRunner(fakes.clone())),
        tells: Arc::new(move |event| {
            if let News::Placed { plugin, surface } = &event && &**plugin == ID {
                let k = current.get().unwrap().upgrade().unwrap();
                let rows = k.placed(Point::Line);
                lock(&frames).push((surface.clone(), rows));
            }
            lock(&log).push(event);
        }),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: Default::default(),
        limits: fake::quick(),
        runtime: tokio::runtime::Handle::current(),
    }));
    assert!(host.set(kernel.downgrade()).is_ok());
    (World { home, fakes, news, kernel }, history)
}

fn steps(history: &History, expected: &[&Surface]) -> Vec<Vec<Placed>> {
    let frames = std::mem::take(&mut *lock(history));
    assert_eq!(frames.iter().map(|(at, _)| at).collect::<Vec<_>>(), expected);
    frames.into_iter().map(|(_, rows)| rows).collect()
}

fn revisions<const N: usize>(
    rows: &[Placed], plugin: &str, expected: [(&Surface, &str); N],
) -> [u64; N] {
    let own: Vec<_> = rows.iter().filter(|row| &*row.plugin == plugin).collect();
    assert_eq!(own.len(), N, "{rows:?}");
    expected.map(|(at, text)| {
        let row = own.iter().find(|row| row.surface == *at).unwrap();
        assert_eq!(serde_json::from_str::<Line>(row.content.get()).unwrap(), line(text));
        row.revision
    })
}

fn key(runtime: PluginRuntime, name: &str) -> Surface {
    if runtime == Node { at(name) } else { Surface::new(Point::Line, name) }
}

fn post(at: &Surface, text: &str) -> Outbound {
    Outbound::Put { surface: at.clone(), content: raw(&line(text)).unwrap() }
}

fn package(
    world: &World, plugin: &str, name: &str, runtime: PluginRuntime, ids: &[&str], extra: &str,
) -> PathBuf {
    let ids = if runtime == Node { &["progress"][..] } else { ids };
    let entries = ids.iter().map(|id| format!(
        r#"{{ kind = "island.line/v2", id = "{id}", title = {{ zh = "提示", en = "Line" }} }},"#
    )).collect::<String>();
    let manifest = format!(r#"runtime = "{}"
points = [
    {entries}
    {extra}
    {{ kind = "island.page/v2", id = "main", title = {{ zh = "主页", en = "Home" }} }},
]
commands = [{{ id = "sync", title = {{ zh = "同步", en = "Sync" }} }}]"#, runtime.as_str());
    let version = if name == "old" { "1.0.0" } else { "2.0.0" };
    let folder = world.package(plugin, version, name, &manifest);
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

async fn install(world: &World, name: &str, runtime: PluginRuntime, ids: &[&str]) {
    let folder = package(world, ID, name, runtime, ids, "");
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(ID).await;
    let installed = world.kernel.plugins().into_iter().find(|p| &*p.id == ID).unwrap();
    assert_eq!(installed.runtime, runtime);
    assert!(world.kernel.launched().is_copy_of(ID, &installed.folder));
}

async fn full(runtime: PluginRuntime) -> (World, History, [u64; 2]) {
    let (world, history) = observed();
    let [a, b] = ["a", "b"].map(|id| key(runtime, id));
    world.fakes.script("old", move || {
        posts(vec![post(&key(runtime, "a"), "甲"), post(&key(runtime, "b"), "乙")])
    });
    install(&world, "old", runtime, &["a", "b"]).await;
    let initial = steps(&history, &[&a, &b]);
    let [first] = revisions(&initial[0], ID, [(&a, "甲")]);
    let old = revisions(&initial[1], ID, [(&a, "甲"), (&b, "乙")]);
    assert_eq!(first, old[0]);
    assert!(old[1] > first);
    lock(&world.news).clear();
    (world, history, old)
}

async fn sync(k: &Kernel) {
    k.command(ID, "sync", None).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_single_start_post_replaces_a_full_installation_only_after_commit() {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let (world, history, old) = full(from).await;
        let k = &world.kernel;
        let [a, b] = ["a", "b"].map(|id| key(from, id));
        let c = key(to, "c");
        world.fakes.script("other", move || posts(vec![post(&key(from, "a"), "邻居")]));
        let other = package(&world, OTHER, "other", from, &["a"], "");
        k.install(other, false, Patience::User).await.unwrap();
        world.up(OTHER).await;
        let neighbour = |rows: &[Placed]| revisions(rows, OTHER, [(&a, "邻居")]);
        let before = neighbour(&k.placed(Point::Line));
        let trial = Arc::new(OnceLock::new());
        let (capture, host, log) = (trial.clone(), k.downgrade(), history.clone());
        world.fakes.script("new", move || {
            let (capture, host, log) = (capture.clone(), host.clone(), log.clone());
            plain(&[], move |message, out| {
                match message {
                    Inbound::Start(_) => out.said.push(post(&key(to, "c"), "丙")),
                    Inbound::Render { .. } => {
                        let k = host.upgrade().unwrap();
                        capture.set((k.status(ID), k.placed(Point::Line), lock(&log).len())).unwrap();
                    }
                    Inbound::Act { surface, .. } => out.said.push(post(surface, "丙")),
                    Inbound::Command { id, .. } => out.done(*id, serde_json::Value::Null),
                    _ => {}
                }
                Ok(())
            })
        });
        install(&world, "new", to, &["c"]).await;
        let (status, during, count) = trial.get().unwrap();
        assert_eq!(*status, Some(Status::Updating));
        assert_eq!(*count, 0);
        assert_eq!(revisions(during, ID, [(&a, "甲"), (&b, "乙")]), old);
        assert_eq!(neighbour(during), before);
        let frames = steps(&history, &[&c, &a, &b]);
        let [kept, fresh] = revisions(&frames[0], ID, [(&b, "乙"), (&c, "丙")]);
        assert_eq!(kept, old[1]);
        assert!(fresh > old[1]);
        for rows in &frames[1..] {
            assert_eq!(revisions(rows, ID, [(&c, "丙")]), [fresh]);
        }
        assert!(frames.iter().all(|rows| neighbour(rows) == before));
        assert!(!world.trouble("takes 2 at most"));
        assert!(!k.close_line(ID, a.clone(), old[0], Closed::Expired));
        assert!(!k.close_line(ID, b, old[1], Closed::Expired));
        assert!(!k.close_line(ID, c.clone(), old[0], Closed::Expired));
        assert_eq!(revisions(&k.placed(Point::Line), ID, [(&c, "丙")]), [fresh]);
        k.act(ID, c.clone(), UserAct::new(Action::of(&"open")));
        sync(k).await;
        let repost = steps(&history, &[&c]);
        let [again] = revisions(&repost[0], ID, [(&c, "丙")]);
        assert!(again > fresh);
        assert_eq!(world.heard(ID, "\"closed\""), 0);
        assert!(!k.close_line(ID, c.clone(), fresh, Closed::Expired));
        assert!(k.close_line(ID, c.clone(), again, Closed::Expired));
        sync(k).await;
        assert_eq!(world.heard(ID, "\"closed\""), 1);
        let empty = steps(&history, &[&c]);
        revisions(&empty[0], ID, []);
        assert_eq!(neighbour(&empty[0]), before);
        k.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_retained_key_gets_one_new_revision_in_either_order_and_no_old_press() {
    for runtime in [Rust, Node] {
        for new_first in [true, false] {
            let (world, history, old) = full(runtime).await;
            let k = &world.kernel;
            let [a, b, c] = ["a", "b", "c"].map(|id| key(runtime, id));
            let host = k.downgrade();
            world.fakes.script("mixed", move || {
                let host = host.clone();
                let a = key(runtime, "a");
                let c = key(runtime, "c");
                plain(&[], move |message, out| {
                    match message {
                        Inbound::Start(_) => {
                            let mut pair = [(&a, "甲"), (&c, "丙")];
                            if new_first {
                                pair.reverse();
                            }
                            for (at, text) in pair {
                                out.said.extend([post(at, text), post(at, text)]);
                            }
                        }
                        Inbound::Render { .. } => {
                            let k = host.upgrade().unwrap();
                            k.act(ID, a.clone(), UserAct::new(Action::of(&"open")));
                        }
                        Inbound::Act { surface, .. } => out.said.push(Outbound::Remove { surface: surface.clone() }),
                        Inbound::Command { id, .. } => out.done(*id, serde_json::Value::Null),
                        _ => {}
                    }
                    Ok(())
                })
            });
            install(&world, "mixed", runtime, &["a", "c"]).await;
            sync(k).await;
            assert_eq!(world.heard(ID, "{\"act\":"), 0);
            let order = if new_first { [&c, &a, &b] } else { [&a, &c, &b] };
            let frames = steps(&history, &order);
            let expected = [(&a, "甲"), (&c, "丙")];
            let [same, new] = revisions(&frames[1], ID, expected);
            assert!(same > old[1] && new > old[1]);
            assert_eq!(new < same, new_first);
            if new_first {
                assert_eq!(revisions(&frames[0], ID, expected), [old[0], new]);
            } else {
                assert_eq!(revisions(&frames[0], ID, [(&a, "甲"), (&b, "乙")]), [same, old[1]]);
            }
            assert_eq!(revisions(&frames[2], ID, expected), [same, new]);
            assert!(!k.close_line(ID, a.clone(), old[0], Closed::Expired));
            assert_eq!(revisions(&k.placed(Point::Line), ID, expected), [same, new]);
            k.act(ID, a.clone(), UserAct::new(Action::of(&"open")));
            sync(k).await;
            assert_eq!(world.heard(ID, "{\"act\":"), 1);
            assert_eq!(world.heard(ID, "\"closed\""), 0);
            let removed = steps(&history, &[&a]);
            assert_eq!(revisions(&removed[0], ID, [(&c, "丙")]), [new]);
            k.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn two_fresh_keys_keep_the_order_of_other_points_with_the_same_id() {
    let (world, history, old) = full(Rust).await;
    let k = &world.kernel;
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|id| key(Rust, id));
    let banner = Surface::new(Point::Banner, "a");
    let trail = Surface::new(Point::Collapsed, "a");
    let extra = r#"
        { kind = "island.banner/v2", id = "a", title = { zh = "横幅", en = "Banner" } },
        { kind = "island.collapsed/v2", id = "a", title = { zh = "收起条", en = "Trail" } },
    "#;
    world.fakes.script("fresh", || posts(vec![
        post(&key(Rust, "c"), "丙"),
        Outbound::Put {
            surface: Surface::new(Point::Banner, "a"),
            content: raw(&Banner::new().with_title("横幅".into())).unwrap(),
        },
        Outbound::Put {
            surface: Surface::new(Point::Collapsed, "a"),
            content: raw(&Trail::new().with_text("收起条".into()).with_name("提示".into())).unwrap(),
        },
        post(&key(Rust, "d"), "丁"),
    ]));
    let folder = package(&world, ID, "fresh", Rust, &["c", "d"], extra);
    k.install(folder, false, Patience::User).await.unwrap();
    let frames = steps(&history, &[&c, &banner, &trail, &d, &a, &b]);
    let [left, first] = revisions(&frames[0], ID, [(&b, "乙"), (&c, "丙")]);
    assert_eq!(left, old[1]);
    assert!(first > old[1]);
    for rows in &frames[1..3] {
        assert_eq!(revisions(rows, ID, [(&b, "乙"), (&c, "丙")]), [left, first]);
    }
    let pair = [(&c, "丙"), (&d, "丁")];
    let fresh = revisions(&frames[3], ID, pair);
    assert_eq!(fresh[0], first);
    assert!(!k.close_line(ID, a, old[0], Closed::Expired));
    let card = k.banner_revision(ID, "a").unwrap();
    let bar = k.placed(Point::Collapsed);
    assert_eq!(bar.len(), 1);
    assert_eq!(bar[0].surface, trail);
    assert!(first < card && card < bar[0].revision && bar[0].revision < fresh[1]);
    for rows in &frames[4..] {
        assert_eq!(revisions(rows, ID, pair), fresh);
    }
    assert_eq!(revisions(&k.placed(Point::Line), ID, pair), fresh);
    k.close().await;
}

#[tokio::test(start_paused = true)]
async fn displaced_instances_can_be_withdrawn_and_reposted_but_a_third_never_fits() {
    let (world, history, old) = full(Node).await;
    let k = &world.kernel;
    let [a, b, c, d] = ["a", "b", "c#1", "c#2"].map(at);
    world.fakes.script("instances", || plain(&[], |message, out| {
        match message {
            Inbound::Start(_) => out.said.extend([
                put("c#1", "丙"), put("c#2", "丁"), put("extra", "多余"),
                Outbound::Remove { surface: at("a") },
                Outbound::Remove { surface: at("c#1") },
                put("a", "甲"), put("a", "甲"),
            ]),
            Inbound::Command { id, .. } => {
                out.said.push(put("extra", "多余"));
                out.done(*id, serde_json::Value::Null);
            }
            _ => {}
        }
        Ok(())
    }));
    install(&world, "instances", Node, &["progress"]).await;
    let frames = steps(&history, &[&c, &d, &a, &c, &a, &b]);
    let [kept, first] = revisions(&frames[0], ID, [(&a, "甲"), (&c, "丙")]);
    assert_eq!(kept, old[0]);
    assert!(first > old[1]);
    let [left, second] = revisions(&frames[1], ID, [(&c, "丙"), (&d, "丁")]);
    assert_eq!(left, first);
    assert!(second > first);
    assert_eq!(revisions(&frames[2], ID, [(&c, "丙"), (&d, "丁")]), [first, second]);
    assert_eq!(revisions(&frames[3], ID, [(&d, "丁")]), [second]);
    let pair = [(&a, "甲"), (&d, "丁")];
    let [again, right] = revisions(&frames[4], ID, pair);
    assert!(again > second);
    assert_eq!(right, second);
    assert_eq!(revisions(&frames[5], ID, pair), [again, second]);
    assert!(!k.close_line(ID, a.clone(), old[0], Closed::Expired));
    assert!(!k.close_line(ID, c, first, Closed::Expired));
    assert!(world.trouble("takes 2 at most"));
    lock(&world.news).clear();
    sync(k).await;
    assert!(world.trouble("takes 2 at most"));
    assert!(lock(&history).is_empty());
    assert_eq!(revisions(&k.placed(Point::Line), ID, pair), [again, second]);
    k.close().await;
}

#[tokio::test(start_paused = true)]
async fn waking_is_not_an_install_and_the_next_install_can_replace_rows_from_both_runs() {
    let (world, history, old) = full(Node).await;
    let k = &world.kernel;
    let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(at);
    world.until(|w| w.kernel.status(ID) == Some(Status::Idle)).await;
    world.fakes.script("old", || plain(&[], |message, out| {
        match message {
            Inbound::Start(_) => out.said.push(put("c", "丙")),
            Inbound::Command { id, input, .. } => {
                if input.is_some() {
                    out.said.push(put("c", "丙"));
                }
                out.done(*id, serde_json::Value::Null);
            }
            _ => {}
        }
        Ok(())
    }));
    sync(k).await;
    assert!(world.trouble("takes 2 at most"));
    assert!(lock(&history).is_empty());
    assert_eq!(revisions(&k.placed(Point::Line), ID, [(&a, "甲"), (&b, "乙")]), old);
    assert!(!k.close_line(ID, a.clone(), old[0], Closed::Expired));
    k.command(ID, "sync", Some(true.into())).await.unwrap();
    let frames = steps(&history, &[&a, &c]);
    assert_eq!(revisions(&frames[0], ID, [(&b, "乙")]), [old[1]]);
    let [kept, added] = revisions(&frames[1], ID, [(&b, "乙"), (&c, "丙")]);
    assert_eq!(kept, old[1]);
    assert!(added > kept);
    world.fakes.script("next", || posts(vec![put("d", "丁"), put("e", "戊")]));
    install(&world, "next", Node, &["progress"]).await;
    let frames = steps(&history, &[&d, &e, &b, &c]);
    let [left, first] = revisions(&frames[0], ID, [(&c, "丙"), (&d, "丁")]);
    assert_eq!(left, added);
    let pair = [(&d, "丁"), (&e, "戊")];
    let fresh = revisions(&frames[1], ID, pair);
    assert_eq!(first, fresh[0]);
    assert!(first > added && fresh[1] > first);
    assert_eq!(revisions(&frames[2], ID, pair), fresh);
    assert_eq!(revisions(&frames[3], ID, pair), fresh);
    assert_eq!(world.heard(ID, "\"closed\""), 0);
    k.close().await;
}

#[tokio::test(start_paused = true)]
async fn expiry_during_trial_frees_its_own_slot_and_only_unreplaced_expiry_is_reported() {
    for runtime in [Rust, Node] {
        for repost in [false, true] {
            let (world, history, old) = full(runtime).await;
            let k = &world.kernel;
            let [a, b, c] = ["a", "b", "c"].map(|id| key(runtime, id));
            let last = if repost { "a" } else { "d" };
            let next = key(runtime, last);
            let host = k.downgrade();
            world.fakes.script("expiry", move || {
                let host = host.clone();
                plain(&[], move |message, out| {
                    match message {
                        Inbound::Start(_) => out.said.extend([
                            post(&key(runtime, "c"), "丙"), post(&key(runtime, last), "新"),
                        ]),
                        Inbound::Render { .. } => {
                            let k = host.upgrade().unwrap();
                            assert!(!k.close_line(ID, key(runtime, "a"), old[0], Closed::Expired));
                            assert_eq!(revisions(&k.placed(Point::Line), ID, [(&key(runtime, "b"), "乙")]), [old[1]]);
                        }
                        Inbound::Command { id, .. } => out.done(*id, serde_json::Value::Null),
                        _ => {}
                    }
                    Ok(())
                })
            });
            install(&world, "expiry", runtime, &["c", last]).await;
            let mut order = vec![&c, &next, &b];
            if !repost {
                order.push(&a);
            }
            let frames = steps(&history, &order);
            let [left, first] = revisions(&frames[0], ID, [(&b, "乙"), (&c, "丙")]);
            assert_eq!(left, old[1]);
            let pair = [(&c, "丙"), (&next, "新")];
            let fresh = revisions(&frames[1], ID, pair);
            assert_eq!(fresh[0], first);
            assert!(first > old[1] && fresh[1] > first);
            for rows in &frames[2..] {
                assert_eq!(revisions(rows, ID, pair), fresh);
            }
            assert!(!k.close_line(ID, a, old[0], Closed::Expired));
            sync(k).await;
            assert_eq!(world.heard(ID, "\"closed\""), 0);
            assert_eq!(revisions(&k.placed(Point::Line), ID, pair), fresh);
            assert!(lock(&history).is_empty());
            k.close().await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_board_survives_refused_launch_failed_render_and_failed_roster_write() {
    #[derive(Clone, Copy)]
    enum Fail { Launch, Render, Roster }

    for (from, to) in [(Rust, Node), (Node, Rust)] {
        for fail in [Fail::Launch, Fail::Render, Fail::Roster] {
            let (world, history, old) = full(from).await;
            let k = &world.kernel;
            let original = k.plugins()[0].folder.clone();
            let [a, b] = ["a", "b"].map(|id| key(from, id));
            world.fakes.script("old", quiet);
            if matches!(fail, Fail::Launch) {
                lock(&world.fakes.refuse).push(Refusal::Failed("无法启动".into()));
            }
            let roster = world.inside("roster.json");
            world.fakes.script("failed", move || {
                let roster = roster.clone();
                let saved = roster.with_extension("saved");
                plain(&[], move |message, out| {
                    match message {
                        Inbound::Start(_) => out.said.push(post(&key(to, "c"), "丙")),
                        Inbound::Render { .. } if matches!(fail, Fail::Render) => return fake::crash(),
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
            let folder = package(&world, ID, "failed", to, &["c"], "");
            let error = k.install_checked(folder, Source::File, Patience::User, None).await.unwrap_err();
            assert_eq!(world.heard(ID, "{\"render\":"), usize::from(!matches!(fail, Fail::Launch)));
            match fail {
                Fail::Render => assert!(matches!(error, InstallError::Refused(_)), "{error:?}"),
                _ => assert!(matches!(error, InstallError::Failed(_)), "{error:?}"),
            }
            world.up(ID).await;
            assert_eq!(k.plugins()[0].folder, original);
            assert!(k.launched().is_copy_of(ID, &original));
            assert_eq!(revisions(&k.placed(Point::Line), ID, [(&a, "甲"), (&b, "乙")]), old);
            assert!(lock(&history).is_empty());
            assert!(!k.close_line(ID, a.clone(), old[0], Closed::Expired));
            let removed = steps(&history, &[&a]);
            assert_eq!(revisions(&removed[0], ID, [(&b, "乙")]), [old[1]]);
            assert_eq!(world.heard(ID, "\"closed\""), 0);
            k.close().await;
        }
    }
}
