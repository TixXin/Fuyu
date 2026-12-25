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

fn nowhere() -> Follow {
    Arc::new(|_, _| Leads::default())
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
            nowhere(),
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
    let found = disks.ask(&paths()[..1], LONG, look, alive, nowhere());
    assert_eq!(found[0].state, State::Unreachable);
    let dead: Alive = Arc::new(|_| false);
    assert_eq!(
        disks.ask(&paths()[..1], LONG, present(), dead, nowhere())[0].state,
        State::Unreachable
    );
}

#[test]
fn a_network_place_is_told_also_when_it_does_not_answer() {
    let disks = Disks::default();
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let [_, there] = paths();
    let hung = volume_root(&there);
    let alive: Alive = Arc::new(move |root| {
        if root == hung {
            let _ = held.lock().unwrap().recv();
        }
        true
    });
    let follow: Follow = Arc::new(|path, _| Leads {
        remote: true,
        real: Some(path.to_path_buf()),
    });
    for _ in 0..2 {
        let found = disks.ask(
            std::slice::from_ref(&there),
            Duration::from_millis(300),
            present(),
            Arc::clone(&alive),
            Arc::clone(&follow),
        );
        assert_eq!(
            (found[0].state, found[0].remote, found[0].real.clone()),
            (State::Unreachable, true, Some(to_slash(&there)))
        );
    }
    drop(release);
}

#[test]
fn links_are_followed_one_step_at_a_time_and_a_network_place_is_never_read() {
    let base = if cfg!(windows) { "C:/" } else { "/" };
    let at = |rest: &str| PathBuf::from(format!("{base}{rest}"));
    let links = [
        ("tools", at("share")),
        ("near", PathBuf::from("apps")),
        ("loop", at("loop")),
        ("apps/up", PathBuf::from("../share/x")),
        ("desk/tool", at("tmp/tool")),
    ]
    .map(|(from, to)| (at(from), to));
    let read = Mutex::new(Vec::new());
    let link = |path: &Path| {
        read.lock().unwrap().push(path.to_path_buf());
        links
            .iter()
            .find(|(from, _)| from == path)
            .map(|(_, to)| to.clone())
    };
    let share = at("share");
    let remote = |path: &Path| path.starts_with(&share);
    let mut plain = Plain::new();
    for (path, far, real) in [
        ("share/tool", true, None),
        ("tools/tool", true, Some("share/tool")),
        ("apps/up/tool", true, Some("share/x/tool")),
        ("near/up/tool", true, Some("share/x/tool")),
        ("near/own", false, Some("apps/own")),
        ("desk/tool", false, Some("tmp/tool")),
        ("apps/own", false, None),
        ("loop/tool", false, None),
    ] {
        let led = leads(&at(path), &remote, &link, &mut plain);
        assert_eq!((led.remote, led.real), (far, real.map(at)), "{path}");
    }
    assert!(
        !read.lock().unwrap().iter().any(|path| remote(path)),
        "nothing on the share is read"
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

#[test]
fn links_that_cannot_be_read_cost_the_wait_once() {
    let disks = Disks::default();
    let (release, held) = mpsc::channel::<()>();
    let held = Arc::new(Mutex::new(held));
    let hang = Arc::clone(&held);
    let [_, there] = paths();
    let alive: Alive = Arc::new(move |_| hang.lock().unwrap().recv().is_ok());
    let tries = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&tries);
    let follow: Follow = Arc::new(move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        let _ = held.lock().unwrap().recv();
        Leads::default()
    });
    for _ in 0..3 {
        let found = disks.ask(
            std::slice::from_ref(&there),
            Duration::from_millis(100),
            present(),
            Arc::clone(&alive),
            Arc::clone(&follow),
        );
        assert_eq!(found[0].state, State::Unreachable);
    }
    assert_eq!(tries.load(Ordering::SeqCst), 1);
    drop(release);
}

#[test]
fn a_link_to_a_disk_that_does_not_answer_leaves_the_rest_of_its_disk_alone() {
    let disks = Disks::default();
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let [near, _] = paths();
    let away = near.join("away");
    let hung = away.clone();
    let follow: Follow = Arc::new(move |path, _| {
        if path == hung {
            let _ = held.lock().unwrap().recv();
        }
        Leads::default()
    });
    let ask = |paths: &[PathBuf]| -> Vec<State> {
        let wait = Duration::from_millis(300);
        let alive: Alive = Arc::new(|_| true);
        let found = disks.ask(paths, wait, present(), alive, Arc::clone(&follow));
        found.iter().map(|status| status.state).collect()
    };
    let first = ask(&[near.clone(), away]);
    assert_eq!(first, [State::Present, State::Unreachable]);
    assert_eq!(ask(&[near]), [State::Present]);
    drop(release);
}
