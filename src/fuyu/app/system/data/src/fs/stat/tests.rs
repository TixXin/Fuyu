use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use super::*;

const LONG: Duration = Duration::from_secs(10);

fn paths() -> [PathBuf; 2] {
    if cfg!(windows) {
        [r"C:\here".into(), r"\\nas\share\there".into()]
    } else {
        ["/here".into(), "/Volumes/share/there".into()]
    }
}

fn present() -> Look {
    Arc::new(|_| unknown(State::Present))
}

#[test]
fn a_disk_that_hangs_costs_the_wait_once_and_is_then_left_alone() {
    let disks = Disks::default();
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let [here, there] = paths();
    let hung = volume_root(&there);
    let probes = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&probes);
    let alive: Alive = Arc::new(move |root| {
        if root == hung {
            count.fetch_add(1, Ordering::SeqCst);
            let _ = held.lock().unwrap().recv();
        }
        true
    });
    let both = [here, there];
    for _ in 0..2 {
        let found = disks.ask(
            &both,
            Duration::from_millis(300),
            present(),
            Arc::clone(&alive),
        );
        assert_eq!(
            (found[0].state, found[1].state),
            (State::Present, State::Unreachable)
        );
    }
    assert_eq!(probes.load(Ordering::SeqCst), 1);
    drop(release);
}

#[test]
fn a_disk_pulled_out_is_unreachable_not_missing() {
    let disks = Disks::default();
    let calls = AtomicUsize::new(0);
    let alive: Alive = Arc::new(move |_| calls.fetch_add(1, Ordering::SeqCst) == 0);
    let look: Look = Arc::new(|_| unknown(State::Missing));
    let found = disks.ask(&paths()[..1], LONG, look, alive);
    assert_eq!(found[0].state, State::Unreachable);
    let dead: Alive = Arc::new(|_| false);
    assert_eq!(
        disks.ask(&paths()[..1], LONG, present(), dead)[0].state,
        State::Unreachable
    );
}

#[test]
fn paths_are_grouped_by_the_disk_they_are_on() {
    let [here, there] = paths();
    if cfg!(windows) {
        assert_eq!(volume_root(&here), PathBuf::from(r"C:\"));
        assert_eq!(volume_root(&there), PathBuf::from(r"\\nas\share\"));
    } else {
        assert_eq!(volume_root(&here), PathBuf::from("/"));
        assert_eq!(volume_root(&there), PathBuf::from("/Volumes/share"));
    }
}

#[test]
fn a_place_that_may_not_be_looked_at_is_not_called_missing() {
    let state = gone(&io::ErrorKind::PermissionDenied.into());
    let expected = if cfg!(windows) {
        State::Present
    } else {
        State::Unreachable
    };
    assert_eq!(state, expected);
    assert_eq!(gone(&io::ErrorKind::NotFound.into()), State::Missing);
}

#[cfg(unix)]
#[test]
fn nothing_is_said_to_be_there_below_a_closed_folder() {
    use std::os::unix::fs::PermissionsExt;

    let dir = app_system_base::test_dir::TestDir::new("stat-closed");
    let closed = dir.join("closed");
    fs::create_dir(&closed).unwrap();
    let allow = |mode| fs::set_permissions(&closed, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    let state = look(&closed.join("nothing")).state;
    allow(0o700);
    assert_eq!(state, State::Unreachable);
    assert_eq!(look(&closed.join("nothing")).state, State::Missing);
}
