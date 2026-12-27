use std::{
    io::{BufRead, BufReader},
    thread,
    time::{Duration, Instant},
};

use super::*;

const WATCHDOG_HELPER: &str = "FUYU_MAC_WATCHDOG_HELPER";

#[test]
fn what_a_shell_prints_is_read_between_the_marks() {
    let printed = format!("hello\n{MARK}PATH=/a:/b\0X=1=2\0{MARK}bye");
    let env = between_marks(&printed).unwrap();
    assert_eq!(env["PATH"], "/a:/b");
    assert_eq!(env["X"], "1=2");
    assert_eq!(between_marks("nothing"), None);
}

#[test]
fn a_process_block_holds_the_arguments_and_then_the_environment() {
    let mut block = 2i32.to_ne_bytes().to_vec();
    block.extend_from_slice(b"/bin/a b\0\0\0a b\0--x\0PATH=/bin\0\0junk=1\0");
    let (args, env) = split_arguments(&block).unwrap();
    assert_eq!(args, ["a b", "--x"]);
    assert_eq!(env.len(), 1);
    assert_eq!(env["PATH"], "/bin");
}

#[test]
fn programs_of_the_system_are_known_as_well_as_our_own() {
    let launchd = details(1).unwrap();
    assert_eq!((launchd.parent, launchd.name.as_str()), (0, "launchd"));
    assert!(launchd.args.is_empty() && launchd.env.is_empty() && launchd.tty.is_none());
    assert!(entries().unwrap().iter().any(|one| one.pid == 1));
    let own = std::process::id() as c_int;
    let (usual, other) = (about(std::process::id()).unwrap(), about_any(own).unwrap());
    assert_eq!(started(&usual), started(&other));
    assert_eq!((usual.pbi_ppid, usual.pbi_uid, usual.e_tdev), (other.pbi_ppid, other.pbi_uid, other.e_tdev));
    assert_eq!((usual.pbi_status, usual.pbi_comm), (other.pbi_status, other.pbi_comm));
    assert!(about(999_999).is_none());
}

#[test]
fn exit_status_decoding_handles_codes_signals_and_missing_flag() {
    assert_eq!(exit_code(libc::NOTE_EXIT, 7 << 8), None);
    assert_eq!(
        exit_code(libc::NOTE_EXIT | libc::NOTE_EXITSTATUS, 7 << 8),
        Some(7)
    );
    assert_eq!(
        exit_code(libc::NOTE_EXIT | libc::NOTE_EXITSTATUS, 0),
        Some(0)
    );
    assert_eq!(
        exit_code(libc::NOTE_EXIT | libc::NOTE_EXITSTATUS, libc::SIGKILL as _),
        None
    );
}

#[test]
fn search_appends_login_and_usual_folders_without_duplicates() {
    let login = "/opt/homebrew/bin:/custom/bin".to_owned();
    let combined = search(None, Some(&login));
    let dirs: Vec<_> = std::env::split_paths(&combined.path).collect();
    assert!(dirs.iter().any(|d| d == Path::new("/opt/homebrew/bin")));
    assert!(dirs.iter().any(|d| d == Path::new("/usr/local/bin")));
    assert!(dirs.iter().any(|d| d == Path::new("/custom/bin")));
    let explicit = search(Some("/only/here"), Some(&login));
    assert_eq!(explicit.path, OsStr::new("/only/here"));
}

#[test]
fn search_includes_home_tool_folders_without_login_env() {
    let composed = compose_path(
        OsStr::new("/usr/bin:/bin"),
        None,
        Some(Path::new("/Users/me")),
    );
    let dirs: Vec<_> = std::env::split_paths(&composed).collect();
    assert_eq!(
        dirs,
        [
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
            PathBuf::from("/Users/me/.local/bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/Users/me/.npm-global/bin"),
            PathBuf::from("/Users/me/.bun/bin"),
        ]
    );
    let with_login = compose_path(
        OsStr::new("/usr/bin"),
        Some("/custom/bin:/Users/me/.local/bin"),
        Some(Path::new("/Users/me")),
    );
    let dirs: Vec<_> = std::env::split_paths(&with_login).collect();
    assert_eq!(
        dirs,
        [
            PathBuf::from("/usr/bin"),
            PathBuf::from("/custom/bin"),
            PathBuf::from("/Users/me/.local/bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/Users/me/.npm-global/bin"),
            PathBuf::from("/Users/me/.bun/bin"),
        ]
    );
    let relative = compose_path(OsStr::new("/usr/bin"), None, Some(Path::new("relative")));
    let dirs: Vec<_> = std::env::split_paths(&relative).collect();
    assert_eq!(
        dirs,
        [
            PathBuf::from("/usr/bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ]
    );
    if let Some(home) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        let combined = search(None, None);
        let dirs: Vec<_> = std::env::split_paths(&combined.path).collect();
        for expected in [
            home.join(".local/bin"),
            home.join(".npm-global/bin"),
            home.join(".bun/bin"),
        ] {
            assert!(
                dirs.contains(&expected),
                "missing {} in {:?}",
                expected.display(),
                dirs
            );
        }
    }
}

#[test]
fn watch_exit_rejects_mismatched_start_time_for_system_process() {
    let opened = Alive::open(Watch::new(1).with_started(Some(1)))
    .unwrap();
    assert!(opened.is_none());
    let started = details(1).unwrap().started;
    let alive = Alive::open(Watch::new(1).with_started(started))
        .unwrap()
        .expect("launchd alive");
    assert_eq!(alive.ended(), None);
}

#[test]
fn a_terminal_is_named_from_its_device() {
    use std::os::unix::fs::MetadataExt;
    let null_dev = std::fs::metadata("/dev/null").unwrap().rdev() as u32;
    assert_eq!(terminal(null_dev).as_deref(), Some("/dev/null"));
    assert_eq!(terminal(0), None);
    assert_eq!(terminal(u32::MAX), None);
    assert_eq!(terminal(0x123456), None);
}

#[test]
fn zombie_process_is_not_reported_as_running() {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "exit 0"])
        .spawn()
        .unwrap();
    let pid = child.id();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if about(pid).is_some_and(|info| info.pbi_status == libc::SZOMB) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(about(pid).map(|info| info.pbi_status), Some(libc::SZOMB));
    assert_eq!(
        details(pid).unwrap_err().code,
        app_system_base::Code::NotFound
    );
    assert!(!entries().unwrap().iter().any(|entry| entry.pid == pid));
    let _ = child.wait();
}

#[test]
fn split_arguments_skips_overflow_args_empty_env_names_and_empty_tail() {
    let total = MAX_ARGUMENTS + 2;
    let mut block = (total as c_int).to_ne_bytes().to_vec();
    block.extend_from_slice(b"/bin/tool\0\0\0");
    for _ in 0..MAX_ARGUMENTS {
        block.extend_from_slice(b"a\0");
    }
    block.extend_from_slice(b"--extra=not_env\0plain\0=ignored\0REAL=ok\0\0");
    let (args, env) = split_arguments(&block).unwrap();
    assert_eq!(args.len(), MAX_ARGUMENTS);
    assert_eq!(env.len(), 1);
    assert_eq!(env.get("REAL").map(String::as_str), Some("ok"));
    let mut empty_tail = 1i32.to_ne_bytes().to_vec();
    empty_tail.extend_from_slice(b"/bin/tool\0\0");
    assert_eq!(
        split_arguments(&empty_tail),
        Some((Vec::new(), BTreeMap::new()))
    );
}

#[test]
fn alive_detects_a_zombie_exit_with_its_code() {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "sleep 0.1; exit 9"])
        .spawn()
        .unwrap();
    let pid = child.id();
    let alive = Alive::open(Watch::new(pid).with_started(None))
        .unwrap()
        .expect("alive");
    let start = Instant::now();
    let code = loop {
        if let Some(code) = alive.ended() {
            break code;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "never saw exit");
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(code, Some(9));
    assert!(
        Alive::open(Watch::new(pid).with_started(None))
            .unwrap()
            .is_none()
    );
    let _ = child.wait();
}

#[test]
#[ignore = "started as a helper by parent_death_ends_child_and_grandchild"]
fn watchdog_helper() {
    if std::env::var_os(WATCHDOG_HELPER).is_none() {
        return;
    }
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "sleep 60 & echo $!; wait"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    prepare(&mut command);
    let mut child = command.spawn().unwrap();
    let _tree = Tree::adopt(&child).unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    println!("{} {}", child.id(), line.trim());
    let _ = child.wait();
}

#[test]
fn parent_death_ends_child_and_grandchild() {
    let mut parent = Command::new(std::env::current_exe().unwrap())
        .args([
            "process::system::tests::watchdog_helper",
            "--exact",
            "--ignored",
            "--nocapture",
        ])
        .env(WATCHDOG_HELPER, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(parent.stdout.take().unwrap());
    let (child_pid, grandchild_pid) = loop {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).unwrap() > 0);
        let mut parts = line.split_whitespace();
        if let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next())
            && let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>())
        {
            break (a, b);
        }
    };
    unsafe { libc::kill(parent.id() as c_int, libc::SIGKILL) };
    let _ = parent.wait();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        let child_gone = !poll_alive(child_pid, None);
        let grand_gone = !poll_alive(grandchild_pid, None);
        if child_gone && grand_gone {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("child {child_pid} or grandchild {grandchild_pid} survived parent death");
}

#[test]
fn the_whole_group_is_asked_to_stop_before_it_is_ended() {
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            "trap 'echo asked; exit 7' TERM; (trap '' TERM; echo deaf; exec sleep 60) & wait",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    prepare(&mut command);
    let mut child = command.spawn().unwrap();
    let tree = Tree::adopt(&child).unwrap();
    let mut said = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(said.next().unwrap().unwrap(), "deaf");
    tree.ask();
    assert_eq!(said.next().unwrap().unwrap(), "asked");
    assert_eq!(child.wait().unwrap().code(), Some(7));
    tree.kill();
    assert!(said.next().is_none());
    tree.ask();
}
