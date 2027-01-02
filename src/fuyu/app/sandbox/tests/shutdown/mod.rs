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
