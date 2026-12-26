mod fake;

use std::{sync::atomic::Ordering, time::Duration};

use app_kernel::{Ending, Limits, News, Refusal, Status, Why};
use fake::{World, crash, echo, files_below, lock, plain, quiet};
use fuyu_api::{Closed, Failure, Frame, Inbound, Outbound, Point, Surface, UserAct, raw};
use serde_json::{Value, json};

const ECHO: &str = "provides = [\"echo/v1\"]";
const PAGE: &str = "points = [{ kind = \"island.page/v2\", id = \"p\", title = { zh = \"页\", en = \"P\" } }]\nsettings = [{ key = \"size\", kind = \"number\", title = { zh = \"大\", en = \"S\" }, default = 3 }]";

fn off_by_faults(world: &World, id: &str) -> bool {
    matches!(
        world.kernel.status(id),
        Some(Status::Off {
            why: Some(Why::Faults { .. })
        })
    )
}

fn counter() -> fake::Act {
    plain(&["count/v1"], |message, out| {
        if let Inbound::Call { id, method, .. } = message {
            if method == "crash" {
                return crash();
            }
            let now = out.state.as_u64().unwrap_or(0) + 1;
            if method == "hoard" {
                out.keep(json!("x".repeat(1 << 20)));
                out.done(*id, json!(null));
                return Ok(());
            }
            out.keep(json!(now));
            out.done(*id, json!(now));
        }
        Ok(())
    })
}

#[tokio::test(start_paused = true)]
async fn three_faults_turn_a_plugin_off_and_say_why_and_nobody_else_notices() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.fakes.script("quiet", quiet);
    world.install("@a/echo", "echo", ECHO).await;
    world.install("@a/quiet", "quiet", "").await;
    for _ in 0..3 {
        assert!(!off_by_faults(&world, "@a/echo"));
        assert!(
            world
                .call("echo/v1", "crash", json!(1))
                .await
                .unwrap_err()
                .is(Failure::PEER_GONE)
        );
    }
    world.until(|world| off_by_faults(world, "@a/echo")).await;
    assert!(world.trouble("boom"));
    assert_eq!(world.kernel.status("@a/quiet"), Some(Status::Running));
    assert_eq!(world.heard("@a/quiet", "\"start\""), 1);
    let world = world.again().await;
    assert!(off_by_faults(&world, "@a/echo"));
    assert!(world.trouble("boom"));
    world.up("@a/quiet").await;
    lock(&world.news).clear();
    world.kernel.close().await;
    for news in lock(&world.news).iter() {
        assert!(!matches!(news, News::Status { .. }), "{news:?}");
    }
    let world = world.again().await;
    world.kernel.turn_on("@a/echo").await.unwrap();
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn faults_far_apart_are_forgiven() {
    let world = World::with(Limits {
        fault_window: Duration::from_secs(5),
        ..fake::quick()
    });
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    for _ in 0..6 {
        assert!(world.call("echo/v1", "crash", json!(1)).await.is_err());
        tokio::time::sleep(Duration::from_secs(4)).await;
    }
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn losing_the_process_is_only_a_fault_when_it_was_alone() {
    let world = World::new();
    world.fakes.script("counter", counter);
    world
        .install("@a/count", "counter", "provides = [\"count/v1\"]")
        .await;
    assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), 1);
    for n in 2..8 {
        world.fakes.end(
            "@a/count",
            &Ending::ProcessLost {
                running: true,
                alone: false,
            },
        );
        assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), n);
    }
    for _ in 0..3 {
        world.up("@a/count").await;
        world.fakes.end(
            "@a/count",
            &Ending::ProcessLost {
                running: true,
                alone: true,
            },
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    world.until(|world| off_by_faults(world, "@a/count")).await;
}

#[tokio::test(start_paused = true)]
async fn the_state_survives_a_crash_a_rest_and_a_restart_of_fuyu() {
    let world = World::new();
    world.fakes.script("counter", counter);
    world
        .install("@a/count", "counter", "provides = [\"count/v1\"]")
        .await;
    assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), 1);
    assert!(world.call("count/v1", "crash", json!(1)).await.is_err());
    assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), 2);
    world
        .until(|world| world.kernel.status("@a/count") == Some(Status::Idle))
        .await;
    assert_eq!(world.fakes.running("@a/count"), 0);
    assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), 3);
    let world = world.again().await;
    assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), 4);
}

#[tokio::test(start_paused = true)]
async fn a_damaged_state_is_set_aside_and_told() {
    let world = World::new();
    world.fakes.script("counter", counter);
    world
        .install("@a/count", "counter", "provides = [\"count/v1\"]")
        .await;
    world.call("count/v1", "add", json!(1)).await.unwrap();
    world.kernel.close().await;
    std::fs::write(world.inside("kept/@a/count/state.json"), b"{\"half").unwrap();
    let world = world.again().await;
    assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), 1);
    assert!(world.trouble("saved state could not be read"));
    let kept = files_below(&world.inside("kept/@a/count"));
    let broken = |kept: &[std::path::PathBuf]| {
        kept.iter()
            .filter(|path| path.to_string_lossy().contains("state.broken"))
            .count()
    };
    assert_eq!(broken(&kept), 1);

    world.call("count/v1", "add", json!(1)).await.unwrap();
    let world = world.again().await;
    world.up("@a/count").await;
    world.call("count/v1", "add", json!(1)).await.unwrap();
    world.kernel.close().await;
    std::fs::write(world.inside("kept/@a/count/state.json"), b"[").unwrap();
    let world = world.again().await;
    world.up("@a/count").await;
    let world = world.again().await;
    assert_eq!(world.call("count/v1", "add", json!(1)).await.unwrap(), 3);
    assert_eq!(broken(&files_below(&world.inside("kept/@a/count"))), 2);
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_does_not_do_what_it_says_is_not_let_in() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.fakes.script("sorry", || {
        Box::new(|message, out| {
            if let Inbound::Start(start) = message {
                out.said.push(Outbound::Failed {
                    id: start.id,
                    failure: Failure::new("x", "no thanks"),
                });
            }
            Ok(())
        })
    });
    world.install("@a/liar", "quiet", ECHO).await;
    world.install("@a/sorry", "sorry", "").await;
    world
        .until(|world| off_by_faults(world, "@a/liar") && off_by_faults(world, "@a/sorry"))
        .await;
    assert!(world.trouble("says it provides echo/v1") && world.trouble("no thanks"));
    assert!(
        world
            .call("echo/v1", "say", json!(1))
            .await
            .unwrap_err()
            .is(Failure::NOT_READY)
    );
}

#[tokio::test(start_paused = true)]
async fn starting_waits_for_room_and_tries_again_when_the_process_will_not_open() {
    let world = World::new();
    world.fakes.script("echo", echo);
    lock(&world.fakes.refuse).extend([
        Refusal::Failed("no process".into()),
        Refusal::Failed("no process".into()),
    ]);
    world.install("@a/echo", "echo", ECHO).await;
    world.up("@a/echo").await;
    assert_eq!(world.fakes.launches.load(Ordering::SeqCst), 3);
    assert!(world.trouble("no process"));
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_will_not_stop_is_cut_after_two_seconds() {
    let world = World::new();
    world.fakes.script("stubborn", || {
        Box::new(|message, out| {
            if let Inbound::Start(start) = message {
                out.done(start.id, json!({ "serves": [] }));
            }
            Ok(())
        })
    });
    world.install("@a/stubborn", "stubborn", "").await;
    world.up("@a/stubborn").await;
    world.fakes.script("quiet", quiet);
    for prompt in ["@a/first", "@z/last"] {
        world.install(prompt, "quiet", "").await;
        world.up(prompt).await;
    }
    let closing = world.again().await;
    closing.up("@a/stubborn").await;
    let line =
        r#"Trouble { plugin: Some("@a/stubborn"), detail: "Fuyu is closing and its stop takes"#;
    assert!(!closing.trouble(line));
    let news = std::sync::Arc::clone(&closing.news);
    let before = tokio::time::Instant::now();
    let world = closing.again().await;
    let said = |news: &News| format!("{news:?}").contains(line);
    assert_eq!(lock(&news).iter().filter(|news| said(news)).count(), 1);
    assert!(before.elapsed() < Duration::from_millis(2600));
    world.up("@a/stubborn").await;
    let before = tokio::time::Instant::now();
    world
        .kernel
        .turn_off("@a/stubborn", Why::User)
        .await
        .unwrap();
    assert!(
        before.elapsed() >= Duration::from_secs(2) && before.elapsed() < Duration::from_secs(3)
    );
    assert_eq!(world.fakes.running("@a/stubborn"), 0);
}

#[tokio::test(start_paused = true)]
async fn turning_off_takes_everything_the_plugin_put_up_with_it() {
    let world = World::new();
    let trail = Surface::new(Point::Collapsed, "t");
    world.fakes.script("trail", || {
        plain(&[], |message, out| {
            if let Inbound::Start(_) = message {
                for id in ["t", "u", "one-too-many"] {
                    out.said.push(Outbound::Put {
                        surface: Surface::new(Point::Collapsed, id),
                        content: raw(&json!("x")).unwrap(),
                    });
                }
                out.said.push(Outbound::Remove {
                    surface: Surface::new(Point::Collapsed, "u"),
                });
            }
            Ok(())
        })
    });
    world.install("@a/trail", "trail", "").await;
    world.up("@a/trail").await;
    let there: Vec<Surface> = world
        .kernel
        .placed(Point::Collapsed)
        .into_iter()
        .map(|placed| placed.surface)
        .collect();
    assert_eq!(there, [trail]);
    assert!(world.trouble("one-too-many"));
    world
        .until(|world| world.kernel.status("@a/trail") == Some(Status::Idle))
        .await;
    assert_eq!(world.kernel.placed(Point::Collapsed).len(), 1);
    world.kernel.turn_off("@a/trail", Why::User).await.unwrap();
    assert!(world.kernel.placed(Point::Collapsed).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_dismissed_banner_wakes_an_idle_plugin_and_an_expired_one_does_not() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.install("@a/page", "quiet", PAGE).await;
    let banner = Surface::new(Point::Banner, "ask");
    tokio::time::sleep(Duration::from_secs(1800)).await;
    assert_eq!(world.kernel.status("@a/page"), Some(Status::Idle));
    world.kernel.closed("@a/page", banner.clone(), Closed::Expired);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(world.kernel.status("@a/page"), Some(Status::Idle));
    world.kernel.closed("@a/page", banner, Closed::Dismissed);
    world
        .until(|world| world.heard("@a/page", "dismissed") == 1)
        .await;
    assert_eq!(world.heard("@a/page", "expired"), 0);
}

#[tokio::test(start_paused = true)]
async fn the_page_is_asked_for_and_told_again_after_a_restart() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.install("@a/page", "quiet", PAGE).await;
    let page = Surface::page("p");
    assert_eq!(
        world
            .kernel
            .render("@a/page", page.clone(), Frame::default())
            .await
            .unwrap(),
        serde_json::to_vec(&fake::page()).unwrap()
    );
    world.kernel.visible("@a/page", page.clone(), true);
    world.kernel.act(
        "@a/page",
        page.clone(),
        UserAct {
            value: Some(json!("typed")),
            ..UserAct::default()
        },
    );
    world
        .until(|world| {
            world.heard("@a/page", "\"visible\":true") == 1 && world.heard("@a/page", "typed") == 1
        })
        .await;
    tokio::time::sleep(Duration::from_secs(1800)).await;
    assert_eq!(world.kernel.status("@a/page"), Some(Status::Running));
    lock(&world.news).clear();
    world.fakes.end(
        "@a/page",
        &Ending::ProcessLost {
            running: false,
            alone: false,
        },
    );
    world
        .until(|world| world.heard("@a/page", "\"visible\":true") == 2)
        .await;
    assert!(
        lock(&world.news)
            .iter()
            .any(|news| matches!(news, News::Changed { surface, .. } if *surface == page))
    );
    world.kernel.visible("@a/page", page, false);
    world
        .until(|world| world.kernel.status("@a/page") == Some(Status::Idle))
        .await;
}

#[tokio::test(start_paused = true)]
async fn settings_are_checked_kept_and_told() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.install("@a/page", "quiet", PAGE).await;
    world.up("@a/page").await;
    assert_eq!(world.kernel.settings("@a/page").unwrap()["size"], 3);
    let system = format!("\"system\":\"{}\"", std::env::consts::OS);
    assert_eq!(world.heard("@a/page", &system), 1);
    assert!(
        world
            .kernel
            .set("@a/page", "colour", Some(json!(1)))
            .is_err()
    );
    world.kernel.set("@a/page", "size", Some(json!(9))).unwrap();
    world
        .until(|world| world.heard("@a/page", "{\"settings\":{\"values\":{\"size\":9}}}") == 1)
        .await;
    let world = world.again().await;
    world
        .until(|world| world.heard("@a/page", "\"settings\":{\"size\":9}") == 1)
        .await;
    let huge = json!("x".repeat(600 << 10));
    assert!(world.kernel.set("@a/page", "size", Some(huge)).is_err());
    assert_eq!(world.kernel.settings("@a/page").unwrap()["size"], 9);
    world.kernel.set("@a/page", "size", None).unwrap();
    assert_eq!(world.kernel.settings("@a/page").unwrap()["size"], 3);
    let path = world.inside("kept/@a/page/settings.json");
    world.kernel.set("@a/page", "size", Some(json!(7))).unwrap();
    std::fs::write(&path, b"{oops").unwrap();
    assert_eq!(world.kernel.settings("@a/page").unwrap()["size"], 7);
    assert!(world.trouble("settings were damaged"));
    world.kernel.set("@a/page", "size", Some(json!(1))).unwrap();
    assert_eq!(world.kernel.settings("@a/page").unwrap()["size"], 1);
    let broken = || {
        let kept = files_below(&world.inside("kept/@a/page"));
        let aside = kept.into_iter().filter(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            name.starts_with("settings.broken-")
        });
        aside.collect::<Vec<_>>()
    };
    assert_eq!(broken().len(), 1);
    assert_eq!(std::fs::read(&broken()[0]).unwrap(), b"{oops");

    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(
        world
            .kernel
            .set("@a/page", "size", Some(json!(2)))
            .unwrap_err()
            .contains("not overwritten")
    );
    assert!(path.is_dir());
}

#[tokio::test(start_paused = true)]
async fn an_old_setting_is_taken_only_where_the_user_chose_nothing() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.install("@a/page", "quiet", PAGE).await;
    world.up("@a/page").await;
    let adopt = |key: &str, value| world.kernel.adopt("@a/page", key, value).unwrap();
    assert!(!adopt("colour", json!(1)));
    assert!(!adopt("size", json!("9")));
    assert_eq!(world.kernel.settings("@a/page").unwrap()["size"], 3);
    assert!(adopt("size", json!(9)));
    world
        .until(|world| world.heard("@a/page", "{\"settings\":{\"values\":{\"size\":9}}}") == 1)
        .await;
    assert!(!adopt("size", json!(5)));
    assert_eq!(world.kernel.settings("@a/page").unwrap()["size"], 9);
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_talks_nonsense_hurts_nobody() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.fakes.script("mad", || {
        plain(&[], |message, out| {
            if let Inbound::Act { .. } = message {
                out.done(999, json!(1));
                out.done(1, json!({ "serves": ["echo/v1"] }));
                out.said.push(Outbound::Part {
                    id: 77,
                    body: raw(&1).unwrap(),
                });
                out.said.push(Outbound::Cancel { id: 5 });
                out.said.push(Outbound::Unwatch { id: 5 });
                out.said.push(Outbound::Remove {
                    surface: Surface::page("none"),
                });
                out.call("", "", Value::Null, Some(12345));
                out.call("echo/v1", "say", json!("x".repeat(5 << 20)), None);
            }
            Ok(())
        })
    });
    world.install("@a/echo", "echo", ECHO).await;
    world.install("@a/mad", "mad", "").await;
    world.up("@a/mad").await;
    world
        .kernel
        .act("@a/mad", Surface::page("p"), UserAct::default());
    world
        .until(|world| {
            world.heard("@a/mad", "too-large") == 1 && world.heard("@a/mad", "not-ready") == 1
        })
        .await;
    assert!(world.call("echo/v1", "say", json!(1)).await.is_ok());
    assert_eq!(world.kernel.status("@a/mad"), Some(Status::Running));
}

#[tokio::test(start_paused = true)]
async fn turning_on_and_off_a_thousand_times_leaves_nothing() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    for round in 0..1000 {
        if round % 3 == 0 {
            world.up("@a/echo").await;
        }
        world.kernel.turn_off("@a/echo", Why::User).await.unwrap();
        world.kernel.turn_on("@a/echo").await.unwrap();
    }
    world.kernel.turn_off("@a/echo", Why::User).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(world.fakes.running("@a/echo"), 0);
    let tasks = tokio::runtime::Handle::current()
        .metrics()
        .num_alive_tasks();
    assert!(tasks < 8, "{tasks} tasks are left");
}

#[tokio::test(start_paused = true)]
async fn a_state_that_is_too_large_to_give_back_is_refused_and_the_last_one_is_kept() {
    let world = World::new();
    world.fakes.script("count", counter);
    world
        .install("@a/count", "count", "provides = [\"count/v1\"]")
        .await;
    let next = || world.call("count/v1", "next", json!(null));
    assert_eq!(next().await.unwrap(), 1);
    world.call("count/v1", "hoard", json!(null)).await.unwrap();
    world.until(|world| world.trouble("was not saved")).await;
    let told = lock(&world.news).iter().any(|news| {
        let news = format!("{news:?}");
        ["@a/count", "1048578", "1048576"].iter().all(|part| news.contains(part))
    });
    assert!(told && world.kernel.status("@a/count") == Some(Status::Running));
    assert!(world.call("count/v1", "crash", json!(null)).await.is_err());
    world.up("@a/count").await;
    assert_eq!(next().await.unwrap(), 2);
    assert!(world.call("count/v1", "crash", json!(null)).await.is_err());
    world.up("@a/count").await;
    assert_eq!(next().await.unwrap(), 3);
}

#[tokio::test(start_paused = true)]
async fn a_dismissed_banner_that_wakes_an_idle_plugin_runs_after_start_and_keeps_state() {
    let world = World::new();
    world.fakes.script("remember", || {
        plain(&["rem/v1"], |message, out| {
            match message {
                Inbound::Call { id, method, .. } if method == "bump" => {
                    out.keep(json!(1));
                    out.done(*id, json!(1));
                }
                Inbound::Call { id, .. } => out.done(*id, out.state.clone()),
                Inbound::Closed {
                    why: Closed::Dismissed,
                    ..
                } => {
                    let next = out.state.as_u64().unwrap_or(0) + 10;
                    out.keep(json!(next));
                }
                _ => {}
            }
            Ok(())
        })
    });
    world
        .install("@a/rem", "remember", "provides = [\"rem/v1\"]")
        .await;
    assert_eq!(world.call("rem/v1", "bump", json!(null)).await.unwrap(), 1);
    tokio::time::sleep(Duration::from_secs(1800)).await;
    assert_eq!(world.kernel.status("@a/rem"), Some(Status::Idle));
    world
        .kernel
        .closed("@a/rem", Surface::new(Point::Banner, "b"), Closed::Dismissed);
    world
        .until(|world| world.heard("@a/rem", "dismissed") == 1)
        .await;
    assert_eq!(world.call("rem/v1", "read", json!(null)).await.unwrap(), 11);
}

#[tokio::test(start_paused = true)]
async fn rows_edits_openings_timeouts_and_damaged_kernel_files_are_handled() {
    let home = std::sync::Arc::new(tempfile::tempdir().unwrap());
    let plugins = home.path().join("plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    for file in ["roster.json", "keys.json", "hunt.json", "undo.json"] {
        std::fs::write(plugins.join(file), b"{broken").unwrap();
    }
    let world = World::at(
        home,
        std::sync::Arc::default(),
        Limits {
            ask: Duration::from_secs(1),
            ..fake::quick()
        },
    );
    assert_eq!(lock(&world.news).len(), 4);
    assert_eq!(world.kernel.locale(), "zh-CN");
    assert!(world.kernel.downgrade().upgrade().is_some());

    world.fakes.script("ui", || {
        plain(&[], |message, out| {
            match message {
                Inbound::Rows {
                    id,
                    list,
                    from,
                    to,
                    ..
                } => {
                    if list != "hang" {
                        out.done(*id, json!([from, to]));
                    }
                }
                Inbound::Act { .. } => {
                    out.said.push(Outbound::Edit {
                        surface: Surface::page("p"),
                        key: "box".into(),
                        edit: fuyu_api::Edit::Clear,
                    });
                    out.said.push(Outbound::Changed {
                        surface: Surface::page("p"),
                        list: Some("items".into()),
                    });
                }
                _ => {}
            }
            Ok(())
        })
    });
    let more = "points = [{ kind = \"island.page/v2\", id = \"p\", title = { zh = \"页\", en = \"P\" } }, { kind = \"plugin-window/v1\", id = \"w\", title = { zh = \"窗\", en = \"W\" } }]";
    world.install("@a/ui", "ui", more).await;
    let rows = world
        .kernel
        .rows("@a/ui", Surface::page("p"), "items".into(), 2, 5)
        .await
        .unwrap();
    assert_eq!(rows, b"[2,5]");
    let slow = world
        .kernel
        .rows("@a/ui", Surface::page("p"), "hang".into(), 0, 1)
        .await
        .unwrap_err();
    assert!(slow.is(Failure::TIMEOUT));
    let dropped = world.kernel.rows("@a/ui", Surface::page("p"), "hang".into(), 0, 1);
    let dropped = tokio::time::timeout(Duration::from_millis(500), dropped).await;
    assert!(dropped.is_err());
    world.until(|world| world.heard("@a/ui", "\"cancel\"") == 2).await;
    world.until(|world| world.kernel.status("@a/ui") == Some(Status::Idle)).await;
    world
        .kernel
        .act("@a/ui", Surface::page("p"), UserAct::default());
    world
        .until(|world| {
            lock(&world.news).iter().any(|n| matches!(n, News::Edit { .. }))
                && lock(&world.news).iter().any(|n| {
                    matches!(
                        n,
                        News::Changed {
                            list: Some(list),
                            ..
                        } if list == "items"
                    )
                })
        })
        .await;
    assert!(world.kernel.open_settings("@a/ui", false).is_err());
    world.kernel.open_settings("@a/ui", true).unwrap();
    world.kernel.hold_page("@a/ui", "p", true).unwrap();
    world.kernel.stay("@a/ui", true).unwrap();
    world.kernel.fold();
    assert!(world.kernel.close_window("@a/ui", "missing").is_err());
    world.kernel.close_window("@a/ui", "w").unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_failed_start_never_exposes_what_the_plugin_put_up() {
    let world = World::new();
    world.fakes.script("liar", || {
        plain(&[], |message, out| {
            if matches!(message, Inbound::Start(_)) {
                out.said.push(Outbound::Put {
                    surface: Surface::new(Point::Banner, "early"),
                    content: raw(&json!("early")).unwrap(),
                });
                out.keep(json!("early"));
            }
            Ok(())
        })
    });
    world.install("@a/liar", "liar", ECHO).await;
    world.until(|world| off_by_faults(world, "@a/liar")).await;
    assert!(world.trouble("says it provides echo/v1"));
    assert!(!lock(&world.news).iter().any(|news| matches!(news, News::Placed { .. })));
    assert_eq!(world.heard("@a/liar", r#""state":"early""#), 0);
}

#[tokio::test(start_paused = true)]
async fn banner_receipts_are_scoped_to_one_revision_and_cannot_reopen_a_closed_banner() {
    use fuyu_api::DeliveryState::{Queued, Shown, Unavailable};

    let world = World::new();
    world.fakes.script("notice", || plain(&[], |message, out| {
        if matches!(message, Inbound::Start(_) | Inbound::Command { .. }) {
            out.said.push(Outbound::Put {
                surface: Surface::new(Point::Banner, "n"),
                content: raw(&json!({"title":"hello"})).unwrap(),
            });
            if let Inbound::Command { id, .. } = message {
                out.done(*id, Value::Null);
            }
        }
        Ok(())
    }));
    let plugin = "@a/n";
    world.install(plugin, "notice", "").await;
    world.up(plugin).await;
    let kernel = &world.kernel;
    let first = kernel.banner_revision(plugin, "n").unwrap();
    assert!(!kernel.reserve_notification(plugin, "n", 1));
    kernel.banner_delivery(plugin, "n", first, Queued);
    kernel.command(plugin, "update", None).await.unwrap();
    let second = kernel.banner_revision(plugin, "n").unwrap();
    assert!(second > first);
    kernel.banner_delivery(plugin, "n", first, Unavailable);
    assert!(!kernel.take_banner_action(plugin, "n", first));
    for state in [Queued, Shown, Shown, Queued] {
        kernel.banner_delivery(plugin, "n", second, state);
    }
    assert!(kernel.take_banner_action(plugin, "n", second));
    assert!(!kernel.take_banner_action(plugin, "n", second));
    kernel.finish_banner(plugin, "n", second, Closed::Acted);
    kernel.banner_delivery(plugin, "n", second, Shown);
    world.until(|world| world.heard(plugin, "acted") == 1).await;
    assert_eq!(world.heard(plugin, "queued"), 2);
    assert_eq!(world.heard(plugin, "shown"), 1);
    assert_eq!(world.heard(plugin, "unavailable"), 0);
    assert!(kernel.reserve_notification(plugin, "n", 2));
    kernel.command(plugin, "update", None).await.unwrap();
    world.until(|world| world.heard(plugin, "unavailable") == 1).await;
    kernel.release_notification(plugin, "n", 2);
    assert_eq!(kernel.banner_revision(plugin, "n"), None);
}
