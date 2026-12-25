use std::{
    fs,
    io::{BufWriter, ErrorKind, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use super::{
    super::{Old, old_name, wait_out_the_old},
    claim_for, hear_the_old,
};
use crate::{places, start::Asks};

const SOON: Duration = Duration::from_secs(5);

fn the_old_one_starts(name: &Path, args: &[&str]) -> std::io::Result<()> {
    let stream = UnixStream::connect(name)?;
    let mut out = BufWriter::new(&stream);
    out.write_all(b"/somewhere")?;
    out.write_all(b"\0\0")?;
    out.write_all(args.join("\0").as_bytes())?;
    out.flush()
}

#[test]
fn only_the_released_app_uses_the_name_of_the_old_one() {
    let released = old_name("com.tixxin.fuyu");
    assert_eq!(released.as_deref(), Some(Path::new("/tmp/com_tixxin_fuyu_si.sock")));
    assert_eq!(old_name("com.tixxin.fuyu-next.dev"), None);
    assert_eq!(old_name(places::NAME), None);
}

#[test]
fn an_old_fuyu_started_later_ends_itself_and_what_it_was_asked_comes_here() {
    let folder = tempfile::tempdir().unwrap();
    let name = folder.path().join("old.sock");
    let Old::Gone(Some(kept)) = wait_out_the_old(&name, Duration::ZERO) else { panic!("the name was not taken") };
    let (give, take) = mpsc::channel();
    hear_the_old(kept, Arc::new(move |asks| drop(give.send(asks)))).unwrap();
    the_old_one_starts(&name, &["/Applications/Fuyu.app/Contents/MacOS/fuyu"]).unwrap();
    assert_eq!(take.recv_timeout(SOON).unwrap(), Asks::default());
    the_old_one_starts(&name, &["fuyu", "fuyu://action/install/a/b", "a.fuyu"]).unwrap();
    let asks = take.recv_timeout(SOON).unwrap();
    assert_eq!((asks.links, asks.files), (vec!["fuyu://action/install/a/b".to_owned()], vec!["/somewhere/a.fuyu".to_owned()]));
    drop(UnixStream::connect(&name).unwrap());
    the_old_one_starts(&name, &["fuyu", "--autostart"]).unwrap();
    take.recv_timeout(Duration::from_millis(300)).unwrap_err();
}

#[test]
fn an_old_fuyu_that_stays_open_is_waited_for_and_never_called() {
    let folder = tempfile::tempdir().unwrap();
    let name = folder.path().join("old.sock");
    let theirs = UnixListener::bind(&name).unwrap();
    theirs.set_nonblocking(true).unwrap();
    let begun = Instant::now();
    assert!(matches!(wait_out_the_old(&name, Duration::from_millis(200)), Old::StillOpen));
    assert!(begun.elapsed() >= Duration::from_millis(200));
    assert_eq!(theirs.accept().err().map(|error| error.kind()), Some(ErrorKind::WouldBlock));
}

#[test]
fn an_old_fuyu_that_is_leaving_is_waited_for() {
    let folder = tempfile::tempdir().unwrap();
    let name = folder.path().join("old.sock");
    let theirs = UnixListener::bind(&name).unwrap();
    let leaves = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(theirs);
    });
    assert!(matches!(wait_out_the_old(&name, SOON), Old::Gone(Some(_))));
    leaves.join().unwrap();
}

#[test]
fn what_a_crash_left_behind_is_nobody() {
    let folder = tempfile::tempdir().unwrap();
    let name = folder.path().join("old.sock");
    drop(UnixListener::bind(&name).unwrap());
    assert!(name.exists());
    let Old::Gone(Some(kept)) = wait_out_the_old(&name, Duration::ZERO) else { panic!("the name was not taken") };
    drop(kept);
    assert!(!name.exists());
}

#[test]
fn what_is_not_a_socket_of_this_user_is_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a file");
    fs::write(&file, "kept").unwrap();
    assert!(matches!(wait_out_the_old(&file, SOON), Old::Gone(None)));
    assert_eq!(fs::read_to_string(&file).unwrap(), "kept");
    let name = folder.path().join("old.sock");
    let theirs = UnixListener::bind(&name).unwrap();
    let another = unsafe { libc::geteuid() }.wrapping_add(1);
    assert_eq!(claim_for(&name, another).err().map(|error| error.kind()), Some(ErrorKind::PermissionDenied));
    drop(theirs);
    assert_eq!(claim_for(&name, another).err().map(|error| error.kind()), Some(ErrorKind::PermissionDenied));
    assert!(name.exists());
}

#[test]
fn an_oversized_message_from_the_old_door_is_refused_not_truncated() {
    let folder = tempfile::tempdir().unwrap();
    let name = folder.path().join("old.sock");
    let Old::Gone(Some(kept)) = wait_out_the_old(&name, Duration::ZERO) else { panic!("the name was not taken") };
    let (give, take) = mpsc::channel();
    hear_the_old(kept, Arc::new(move |asks| drop(give.send(asks)))).unwrap();
    let huge = "a".repeat(super::super::LONGEST as usize + 64);
    the_old_one_starts(&name, &["fuyu", "fuyu://action/install/a/b", &huge]).unwrap();
    assert!(take.recv_timeout(Duration::from_millis(300)).is_err());
    the_old_one_starts(&name, &["fuyu", "fuyu://ok"]).unwrap();
    assert_eq!(take.recv_timeout(SOON).unwrap().links, ["fuyu://ok"]);
}

#[test]
fn a_silent_old_caller_does_not_block_the_next_one() {
    let folder = tempfile::tempdir().unwrap();
    let name = folder.path().join("old.sock");
    let Old::Gone(Some(kept)) = wait_out_the_old(&name, Duration::ZERO) else { panic!("the name was not taken") };
    let (give, take) = mpsc::channel();
    hear_the_old(kept, Arc::new(move |asks| drop(give.send(asks)))).unwrap();
    let stalled = UnixStream::connect(&name).unwrap();
    let begun = Instant::now();
    the_old_one_starts(&name, &["fuyu", "fuyu://fast"]).unwrap();
    assert_eq!(take.recv_timeout(Duration::from_secs(2)).unwrap().links, ["fuyu://fast"]);
    assert!(begun.elapsed() < Duration::from_secs(2));
    drop(stalled);
}
