use std::{fs, path::PathBuf};

use sha2::{Digest, Sha256};

use super::*;

fn available() -> Runtime<u8> {
    let mut runtime = Runtime::new();
    runtime.begin_check("stable").unwrap();
    runtime.complete_check(Some((1, "1.2.0".into(), "Notes".into())), true);
    runtime
}

fn make_staged(label: &str, bytes: &[u8]) -> (StagedPackage, PathBuf) {
    let mut rand = [0u8; 4];
    getrandom::fill(&mut rand).unwrap();
    let suffix = u32::from_le_bytes(rand);
    let path = std::env::temp_dir().join(format!(
        "fuyu-update-runtime-{label}-{}-{suffix}.part",
        std::process::id()
    ));
    fs::write(&path, bytes).unwrap();
    let digest: [u8; 32] = Sha256::digest(bytes).into();
    (StagedPackage::new(path.clone(), bytes.len() as u64, digest), path)
}

#[test]
fn check_reservation_rejects_other_checks_and_installs() {
    let mut runtime = available();
    runtime.begin_check("stable").unwrap();
    assert!(runtime.begin_check("beta").is_err());
    assert!(runtime.begin_install(Some("1.2.0"), Some("stable")).is_err());
    assert_eq!(runtime.snapshot.next_version, "1.2.0");
    assert_eq!(runtime.snapshot.notes, "Notes");
}

#[test]
fn installation_pins_target_and_blocks_background_work() {
    let mut runtime = available();
    assert!(runtime.begin_install(Some("1.1.0"), Some("stable")).is_err());
    assert!(runtime.begin_install(Some("1.2.0"), Some("beta")).is_err());
    assert_eq!(runtime.pending, Some(1));
    assert_eq!(runtime.begin_install(Some("1.2.0"), Some("stable")), Ok((1, None)));
    assert!(runtime.begin_check("beta").is_err());
    assert!(runtime.begin_install(None, None).is_err());
}

#[test]
fn failures_preserve_success_and_candidates_and_success_resets_backoff() {
    let mut runtime = available();
    let last_success = runtime.snapshot.last_checked_at;
    runtime.begin_check("beta").unwrap();
    runtime.fail("offline", true);
    assert_eq!(runtime.snapshot.error_kind, Some(ErrorKind::Check));
    assert_eq!(runtime.snapshot.last_checked_at, last_success);
    assert_eq!(runtime.snapshot.next_version, "1.2.0");
    assert_eq!(runtime.snapshot.check_failures, 1);
    assert_eq!(runtime.snapshot.channel.as_deref(), Some("stable"));
    assert!(runtime.begin_install(Some("1.2.0"), Some("beta")).is_err());
    runtime.begin_check("stable").unwrap();
    runtime.complete_check(None, true);
    assert_eq!(runtime.snapshot.check_failures, 0);
    assert!(runtime.pending.is_none());
    assert!(runtime.snapshot.next_version.is_empty());
}

#[test]
fn install_failure_does_not_change_check_retry_count() {
    let mut runtime = available();
    runtime.begin_install(None, None).unwrap();
    runtime.fail("download failed", false);
    assert_eq!(runtime.snapshot.check_failures, 0);
    assert_eq!(runtime.snapshot.stage, Stage::Error);
    assert_eq!(runtime.snapshot.error_kind, Some(ErrorKind::Install));
    runtime.begin_check("stable").unwrap();
    assert_eq!(runtime.snapshot.error_kind, None);
}

#[test]
fn a_background_download_stages_its_installer_on_disk_until_installed() {
    let mut runtime = available();
    assert!(runtime.begin_download("1.1.0", "stable").is_err());
    let update = runtime.begin_download("1.2.0", "stable").unwrap();
    assert!(runtime.begin_check("stable").is_err());
    let (staged, path) = make_staged("keep", b"package-bytes");
    runtime.finish_download(update, staged);
    assert_eq!(runtime.snapshot.stage, Stage::Ready);
    assert!(path.is_file());
    runtime.begin_check("stable").unwrap();
    runtime.complete_check(Some((2, "1.2.0".into(), "Notes".into())), true);
    assert_eq!(runtime.snapshot.stage, Stage::Ready);
    assert!(path.is_file());
    let (installed, taken) = runtime.begin_install(Some("1.2.0"), Some("stable")).unwrap();
    assert_eq!(installed, 2);
    let taken = taken.expect("staged package returned for install");
    assert_eq!(taken.read_verified().unwrap(), b"package-bytes");
    assert_eq!(runtime.snapshot.stage, Stage::Installing);
    drop(taken);
    assert!(!path.exists());
}

#[test]
fn a_newer_version_or_latest_cleans_up_the_previous_staged_file() {
    let mut runtime = available();
    let update = runtime.begin_download("1.2.0", "stable").unwrap();
    let (staged, old_path) = make_staged("superseded", b"old-installer");
    runtime.finish_download(update, staged);
    assert!(old_path.is_file());

    runtime.begin_check("stable").unwrap();
    runtime.complete_check(Some((3, "1.3.0".into(), String::new())), true);
    assert_eq!(runtime.snapshot.stage, Stage::Available);
    assert!(runtime.ready.is_none());
    assert!(!old_path.exists());

    let update = runtime.begin_download("1.3.0", "stable").unwrap();
    runtime.download_failed(update, "offline");
    assert_eq!(runtime.snapshot.stage, Stage::Available);
    assert_eq!(runtime.pending, Some(3));

    let update = runtime.begin_download("1.3.0", "stable").unwrap();
    let (staged2, path2) = make_staged("latest", b"new-installer");
    runtime.finish_download(update, staged2);
    assert!(path2.is_file());
    runtime.begin_check("stable").unwrap();
    runtime.complete_check(None, true);
    assert_eq!(runtime.snapshot.stage, Stage::Latest);
    assert!(!path2.exists());
}

#[test]
fn a_downloaded_update_stays_until_every_source_answered() {
    let mut runtime = available();
    let update = runtime.begin_download("1.2.0", "stable").unwrap();
    let (staged, path) = make_staged("unanswered", b"installer");
    runtime.finish_download(update, staged);
    runtime.snapshot.download_source = Some("GitHub".into());

    for found in [None, Some((5, "1.1.9".to_owned(), "Older".to_owned()))] {
        runtime.begin_check("stable").unwrap();
        runtime.complete_check(found, false);
        assert_eq!(runtime.snapshot.stage, Stage::Ready);
        assert_eq!(runtime.offered(), Some(("1.2.0", "Notes")));
        assert_eq!(runtime.snapshot.download_source.as_deref(), Some("GitHub"));
        assert_eq!(runtime.pending, Some(1));
        assert!(path.is_file());
    }

    runtime.begin_check("stable").unwrap();
    runtime.complete_check(Some((6, "1.3.0".into(), String::new())), false);
    assert_eq!((runtime.snapshot.stage, runtime.offered()), (Stage::Available, Some(("1.3.0", ""))));
    assert!(!path.exists());
}

#[test]
fn a_downloaded_beta_is_not_kept_for_the_stable_channel() {
    let mut runtime = Runtime::new();
    runtime.begin_check("beta").unwrap();
    runtime.complete_check(Some((1, "1.3.0-beta.1".into(), String::new())), true);
    let update = runtime.begin_download("1.3.0-beta.1", "beta").unwrap();
    let (staged, path) = make_staged("other-channel", b"installer");
    runtime.finish_download(update, staged);
    runtime.begin_check("stable").unwrap();
    runtime.complete_check(None, false);
    assert_eq!((runtime.snapshot.stage, runtime.offered()), (Stage::Latest, None));
    assert!(!path.exists());
}

#[test]
fn rollback_stages_on_disk_and_cleans_up_on_install_or_switch_back() {
    let mut runtime = available();
    runtime.begin_rollback_prepare("1.1.0").unwrap();
    let (staged, path) = make_staged("rollback", b"rollback-pkg");
    runtime.finish_rollback_prepare(9, staged);
    assert_eq!(runtime.snapshot.stage, Stage::Ready);
    assert!(path.is_file());

    runtime.begin_check("stable").unwrap();
    assert!(!path.exists());
}

#[test]
fn competing_windows_only_reserve_one_operation() {
    use std::sync::{Arc, Barrier, Mutex};
    let runtime = Arc::new(Mutex::new(available()));
    let barrier = Arc::new(Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let runtime = Arc::clone(&runtime);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                runtime.lock().unwrap().begin_check("stable").is_ok()
            })
        })
        .collect();
    let winners = threads.into_iter().map(|thread| usize::from(thread.join().unwrap())).sum::<usize>();
    assert_eq!(winners, 1);
}

#[test]
fn snapshot_serializes_the_frontend_contract() {
    let runtime: Runtime<()> = Runtime::new();
    let value = serde_json::to_value(runtime.snapshot).unwrap();
    assert_eq!(value["stage"], "idle");
    assert_eq!(value["revision"], 0);
    assert!(value["startedAt"].as_i64().unwrap() > 0);
    assert_eq!(value["launchedAtStartup"], false);
    assert!(value["lastAttemptAt"].is_null());
    assert!(value["lastCheckedAt"].is_null());
    assert_eq!(value["checkFailures"], 0);
    assert!(value["downloadSource"].is_null());
    assert!(value["errorKind"].is_null());
    let mut runtime = available();
    runtime.begin_install(None, None).unwrap();
    runtime.fail("failed to unpack", false);
    assert_eq!(serde_json::to_value(runtime.snapshot).unwrap()["errorKind"], "install");
}
