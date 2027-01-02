use app_sandbox::Reopen;

use super::*;

#[test]
fn standing_down_and_closing_waits_for_guard_exit_without_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let mark = folder.path().join("reopened");
    let (program, args) = if cfg!(windows) {
        (
            "cmd".to_owned(),
            vec!["/c".to_owned(), "mkdir".to_owned(), mark.display().to_string()],
        )
    } else {
        ("mkdir".to_owned(), vec![mark.display().to_string()])
    };
    let sandbox = Sandbox::new(Options {
        program: PROCESS.into(),
        args: Vec::new(),
        reopen: Some(Reopen { program, args }),
        note: Arc::new(|_| {}),
    });
    sandbox.stand_guard().unwrap();
    sandbox.stand_down();
    sandbox.close();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!mark.exists(), "guard reopened main after stand_down and close");
}

#[tokio::test(flavor = "multi_thread")]
async fn wait_stopped_waits_for_rust_plugin_leftover() {
    let bench = Bench::new();
    let sleepy = bench.runs_on("@t/sleepy-wait", plugins::FOUR_SECONDS).await;
    sleepy.copy.stop();
    assert_eq!(bench.left(), 1);
    tokio::time::timeout(STUCK, bench.sandbox.wait_stopped("@t/sleepy-wait"))
        .await
        .expect("wait_stopped timed out");
    assert_eq!(bench.left(), 0);

    let held = bench.hold_exit("@t/stuck-wait").await;
    assert_eq!(bench.left(), 1);
    tokio::time::timeout(Duration::from_secs(10), bench.sandbox.wait_stopped("@t/stuck-wait"))
        .await
        .expect("wait_stopped hung on stuck leftover");
    drop(held);
    assert_eq!(bench.left(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn bye_stops_running_guests_gracefully_before_exiting() {
    let bench = Bench::new();
    let tape = bench.folder.path().join("tapes").join("bye.run");
    let Ok(mut echo) = bench.taped("@t/bye-clean", plugins::ECHO, true, Some(tape.clone())).await
    else {
        panic!("did not start");
    };
    assert_eq!(echo.ask("[1]").await, answer("[1]"));
    assert!(tape.exists());
    bench.sandbox.close();
    assert!(!tape.exists(), "BYE exited before running guest cleanup");
}
