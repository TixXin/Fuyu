mod fake;

use std::time::Duration;

use app_kernel::{Did, News};
use fake::{World, echo, files_below, lock};
use serde_json::json;

const ECHO: &str = "provides = [\"echo/v1\"]";

#[tokio::test(start_paused = true)]
async fn what_a_plugin_touched_is_kept_and_outlives_it() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    let trail = world.kernel.trail();
    trail.note("@a/echo", Did::Domain, "example.com");
    trail.note("@a/echo", Did::Domain, "example.com");
    trail.note("@a/echo", Did::OtherSecret, "@b/mail:password");
    trail.note("../../x", Did::Program, "git");
    world.up("@a/echo").await;
    world.fakes.opened("@a/echo", "read C:/Users/me/.ssh/config");
    world.kernel.uninstall("@a/echo", false).await.unwrap();
    let world = world.again().await;
    let mut traces = world.kernel.traces("@a/echo");
    traces.sort_by_key(|trace| trace.did);
    let short: Vec<_> = traces
        .iter()
        .map(|trace| (trace.did, trace.what.as_str(), trace.times))
        .collect();
    assert_eq!(
        short,
        [
            (Did::OtherSecret, "@b/mail:password", 1),
            (Did::OutsideRead, "C:/Users/me/.ssh/config", 1),
            (Did::Domain, "example.com", 2),
        ]
    );
    assert!(world.kernel.traces("@a/other").is_empty());
    assert_eq!(files_below(&world.inside("trail")).len(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_log_of_a_plugin_tells_why_it_fell_and_goes_with_it() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    assert!(world.call("echo/v1", "crash", json!(1)).await.is_err());
    world.up("@a/echo").await;
    let log = world.kernel.log("@a/echo").await;
    assert!(log.contains("boom"), "{log}");
    assert!(
        lock(&world.news)
            .iter()
            .any(|news| matches!(news, News::Log { line, .. } if line.contains("boom")))
    );
    world.kernel.uninstall("@a/echo", false).await.unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(world.kernel.log("@a/echo").await, "");
    assert_eq!(world.kernel.log("../../roster").await, "");
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_fell_is_recorded_from_then_on() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.install("@a/echo", "echo", ECHO).await;
    assert!(world.call("echo/v1", "crash", json!(1)).await.is_err());
    world.up("@a/echo").await;
    assert!(world.kernel.tapes("@a/echo").is_empty());
    assert_eq!(files_below(&world.inside("tapes")).len(), 1);
    assert!(world.call("echo/v1", "crash", json!(1)).await.is_err());
    world.up("@a/echo").await;
    assert_eq!(world.kernel.tapes("@a/echo").len(), 1);
    let unveiled = world.inside("tapes/@a/echo/1.tape");
    std::fs::write(&unveiled, "hunter2").unwrap();
    let world = world.again().await;
    world.up("@a/echo").await;
    assert_eq!(files_below(&world.inside("tapes")).len(), 1);
    assert!(!unveiled.exists());
    world.kernel.record(true);
    for _ in 0..2 {
        world
            .kernel
            .turn_off("@a/echo", app_kernel::Why::User)
            .await
            .unwrap();
        world.kernel.turn_on("@a/echo").await.unwrap();
        world.up("@a/echo").await;
    }
    assert_eq!(files_below(&world.inside("tapes")).len(), 2);
    world.kernel.uninstall("@a/echo", false).await.unwrap();
    assert!(world.kernel.tapes("@a/echo").is_empty());
}

#[tokio::test(start_paused = true)]
async fn what_is_copied_for_the_author_names_no_person_and_no_secret() {
    let world = World::new();
    world.fakes.script("echo", echo);
    world.fakes.script("quiet", fake::quiet);
    world.install("@a/echo", "echo", ECHO).await;
    world.install("@a/fine", "quiet", "").await;
    for _ in 0..3 {
        assert!(world.call("echo/v1", "crash", json!(1)).await.is_err());
    }
    world
        .until(|world| {
            matches!(
                world.kernel.status("@a/echo"),
                Some(app_kernel::Status::Off { .. })
            )
        })
        .await;
    world.kernel.trail().note("@a/fine", Did::Program, "git");
    let main = world.inside("fuyu.log");
    std::fs::write(&main, "old\nopen /Users/alice/x token=abc123 failed\n").unwrap();
    let about = app_kernel::About {
        version: "0.5.0",
        logs: &[&main],
        touched: false,
    };
    let text = world.kernel.diagnostics(about).await;
    assert!(text.contains("open ~/x token=[REDACTED] failed"), "{text}");
    let alone = about.without_plugins();
    assert!(alone.contains("open ~/x token=[REDACTED] failed"), "{alone}");
    assert!(alone.contains("not running") && !alone.contains("@a/echo"));
    assert!(text.contains("@a/echo") && text.contains("boom"));
    assert!(!text.contains("### @a/fine") && !text.contains("git"));
    let touched = app_kernel::About {
        touched: true,
        ..about
    };
    assert!(
        world
            .kernel
            .diagnostics(touched)
            .await
            .contains("Program git x1")
    );
    std::fs::write(&main, "错".repeat(20_000)).unwrap();
    assert!(world.kernel.diagnostics(about).await.len() <= 16 << 10);
    let long = format!("token={}\nthe last line\n", "x".repeat(70_000));
    std::fs::write(&main, long).unwrap();
    let alone = about.without_plugins();
    assert!(alone.contains("the last line") && !alone.contains("xxx"), "{alone}");
}
