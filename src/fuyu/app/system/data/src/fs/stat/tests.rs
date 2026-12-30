use std::{
    cell::Cell,
    collections::HashSet,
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

#[cfg(target_os = "macos")]
#[test]
fn a_hung_share_written_another_way_holds_up_nothing_on_the_startup_disk() {
    for written in [
        "/volumes/share/there",
        "/System/Volumes/Data/Volumes/share/there",
    ] {
        let there = PathBuf::from(written);
        let (release, held) = mpsc::channel::<()>();
        let held = Mutex::new(held);
        let stuck = there.clone();
        let look: Look = Arc::new(move |path| {
            if path == stuck {
                let _ = held.lock().unwrap().recv();
            }
            unknown(State::Present)
        });
        let found = Disks::default().ask(
            &[there, "/here".into()],
            Duration::from_secs(1),
            look,
            Arc::new(|_| true),
            nowhere(),
        );
        assert_eq!(found[1].state, State::Present, "{written}");
        drop(release);
    }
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
        let ways = Ways {
            remote: &remote,
            link: &link,
            shortcut: &|_| Vec::new(),
        };
        let led = ways.follow(&at(path), &mut plain);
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

#[test]
fn a_shortcut_counts_as_what_it_points_to_and_other_disks_are_not_read_for_it() {
    let [own, other] = if cfg!(windows) {
        ["C:/", "D:/"]
    } else {
        ["/", "/Volumes/other/"]
    };
    let at = |rest: &str| PathBuf::from(format!("{own}{rest}"));
    let away = |rest: &str| PathBuf::from(format!("{other}{rest}"));
    let shortcuts = [
        (at("menu/share.lnk"), vec![at("own.exe"), at("share/a.exe")]),
        (at("menu/own.lnk"), vec![at("own.exe")]),
        (at("menu/twice.lnk"), vec![away("again.LNK")]),
        (away("again.LNK"), vec![at("share/a.exe")]),
        (at("menu/linked.lnk"), vec![at("tools/a.exe")]),
        (at("menu/other.lnk"), vec![away("game.exe")]),
        (at("menu/loop.lnk"), vec![at("menu/loop.lnk")]),
    ];
    let shortcut = |path: &Path| {
        let mut known = shortcuts.iter().filter(|(from, _)| from == path);
        known.next().map(|(_, to)| to.clone()).unwrap_or_default()
    };
    let read = Mutex::new(Vec::new());
    let link = |path: &Path| {
        read.lock().unwrap().push(path.to_path_buf());
        if path == at("tools") {
            Some(at("share"))
        } else if path == at("tool") {
            Some(at("menu/share.lnk"))
        } else {
            None
        }
    };
    let share = at("share");
    let ways = Ways {
        remote: &|path| path.starts_with(&share),
        link: &link,
        shortcut: &shortcut,
    };
    let mut plain = Plain::new();
    for (path, far, real) in [
        ("menu/share.lnk", true, None),
        ("menu/own.lnk", false, None),
        ("menu/twice.lnk", true, None),
        ("menu/linked.lnk", true, None),
        ("menu/other.lnk", false, None),
        ("menu/loop.lnk", true, None),
        ("tool", true, Some("menu/share.lnk")),
    ] {
        let led = ways.follow(&at(path), &mut plain);
        assert_eq!((led.remote, led.real), (far, real.map(at)), "{path}");
    }
    let game = away("game.exe");
    assert!(!read.lock().unwrap().contains(&game));
}

#[test]
fn a_long_chain_of_links_is_followed_as_far_as_the_system_does() {
    let base = if cfg!(windows) { "C:/" } else { "/" };
    let link = |path: &Path| {
        let number: usize = path.file_name()?.to_str()?.parse().ok()?;
        Some(PathBuf::from(if number < 63 {
            format!("{}", number + 1)
        } else {
            format!("{base}share/a")
        }))
    };
    let share = PathBuf::from(format!("{base}share"));
    let ways = Ways {
        remote: &|path| path.starts_with(&share),
        link: &link,
        shortcut: &|_| Vec::new(),
    };
    let first = PathBuf::from(format!("{base}1"));
    assert!(ways.follow(&first, &mut Plain::new()).remote);
}

#[cfg(windows)]
#[test]
fn a_substituted_drive_is_followed_through_the_links_in_its_target() {
    let link = |place: &Path| match place.to_string_lossy().as_ref() {
        "X:" | r"X:\" => Some(PathBuf::from(r"C:\dir\tools")),
        "Y:" | r"Y:\" => Some(PathBuf::from(r"C:\dir\apps")),
        r"C:\dir\tools" => Some(PathBuf::from(r"\\server\share")),
        _ => None,
    };
    let shortcut = |place: &Path| match place.to_string_lossy().as_ref() {
        r"C:\dir\apps\remote.lnk" => vec![PathBuf::from(r"\\server\share\tool.exe")],
        _ => Vec::new(),
    };
    let ways = Ways {
        remote: &|path| path.to_string_lossy().starts_with(r"\\"),
        link: &link,
        shortcut: &shortcut,
    };
    for (path, far) in [
        (r"X:\tool.exe", true),
        ("X:tool.exe", true),
        (r"Y:\tool.exe", false),
        (r"Y:\sub\..\..\remote.lnk", true),
        (r"Y:sub\..\..\remote.lnk", true),
    ] {
        let led = ways.follow(Path::new(path), &mut Plain::new());
        assert_eq!(led.remote, far, "{path}");
    }
}

#[test]
fn a_hung_file_on_a_live_disk_is_not_probed_twice_or_allowed_to_block_its_neighbour() {
    let disks = Disks::default();
    let [near, _] = paths();
    let slow = near.join("slow");
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let count = Arc::new(AtomicUsize::new(0));
    let tries = count.clone();
    let look: Look = Arc::new(move |path| {
        if path.ends_with("slow") {
            tries.fetch_add(1, Ordering::SeqCst);
            let _ = held.lock().unwrap().recv();
        }
        unknown(State::Present)
    });
    let ask =
        |wanted: &[PathBuf]| disks.ask(wanted, WAIT, look.clone(), Arc::new(|_| true), nowhere());
    assert_eq!(
        ask(std::slice::from_ref(&slow))[0].state,
        State::Unreachable
    );
    let found = ask(&[slow, near]);
    assert_eq!(found[0].state, State::Unreachable);
    assert_eq!(found[1].state, State::Present);
    assert_eq!(count.load(Ordering::SeqCst), 1);
    drop(release);
}

#[test]
fn a_folder_is_judged_once_for_a_whole_batch() {
    let [root, _] = paths().map(|path| volume_root(&path));
    let below = root.join("out/a/b/c/d/e/f");
    let paths: Vec<PathBuf> = (0..1_000)
        .map(|at| below.join(format!("folder{}/file{at}.txt", at / 10)))
        .collect();
    let places: HashSet<&Path> = paths.iter().flat_map(|path| path.ancestors()).collect();
    let (asked, read) = (Cell::new(0), Cell::new(0));
    let count = |of: &Cell<usize>| of.set(of.get() + 1);
    let ways = Ways {
        remote: &|_| {
            count(&asked);
            false
        },
        link: &|_| {
            count(&read);
            None
        },
        shortcut: &|_| Vec::new(),
    };
    let mut plain = Plain::new();
    for path in &paths {
        assert!(!ways.follow(path, &mut plain).remote);
    }
    assert!(read.get() <= places.len() && asked.get() <= places.len(), "{asked:?} {read:?}");
}

#[test]
fn many_who_ask_at_once_are_all_told() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("settings.json");
    std::fs::write(&file, "{}").unwrap();
    let disks = Disks::default();
    let look: Look = Arc::new(|path| {
        thread::sleep(Duration::from_millis(5));
        super::look(path)
    });
    let asking: Vec<_> = (0..12)
        .map(|_| {
            let (disks, look, file) = (disks.clone(), look.clone(), file.clone());
            thread::spawn(move || disks.ask(&[file], LONG, look, Arc::new(|_| true), nowhere())[0].state)
        })
        .collect();
    for one in asking {
        assert_eq!(one.join().unwrap(), State::Present);
    }
}
