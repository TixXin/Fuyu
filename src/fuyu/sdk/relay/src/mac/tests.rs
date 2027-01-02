use std::os::unix::process::parent_id;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use serde_json::json;

use super::*;
use crate::client::{Client, Outcome};
use crate::frame;
use crate::message::{ReplyHead, Request, VERSION, new_id};

const SOON: Duration = Duration::from_secs(5);
const ALLOW: &[u8] = br#"{"behavior":"allow"}"#;

struct Home {
    root: PathBuf,
    home: PathBuf,
}

impl Home {
    fn new() -> Self {
        Self::inside(&["home"])
    }

    fn inside(folders: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!("fuyu-relay-{}", &new_id().unwrap()[..8]));
        let home = folders.iter().fold(root.clone(), |path, folder| path.join(folder));
        fs::create_dir_all(&home).unwrap();
        Self { root, home }
    }

    fn endpoint(&self) -> Endpoint {
        Endpoint::new(&self.home)
    }

    fn recorded(&self) -> Endpoint {
        let endpoint = self.endpoint();
        endpoint.record_program(&std::env::current_exe().unwrap()).unwrap();
        endpoint
    }

    fn names(&self, record: &serde_json::Value) {
        fs::write(self.home.join("relay.json"), record.to_string()).unwrap();
    }

    fn place(&self) -> (PathBuf, PathBuf) {
        socket_places(&fs::canonicalize(&self.home).unwrap(), current_uid()).remove(0)
    }

    fn listen_in(&self, folder: &Path) -> Listener {
        Listener::bind_at(&fs::canonicalize(&self.home).unwrap(), folder, &folder.join("s"), current_uid()).unwrap()
    }

    fn ask(&self) -> Outcome {
        let client = Client { endpoint: self.endpoint(), wait: Duration::from_millis(900), reconnect: Duration::from_millis(400) };
        client.send(&approval())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let places = fs::canonicalize(&self.home).map_or_else(|_| Vec::new(), |home| socket_places(&home, current_uid()));
        fs::remove_dir_all(&self.root).ok();
        for (_, socket) in places {
            fs::remove_file(&socket).ok();
            fs::remove_file(lock_path(&socket)).ok();
        }
    }
}

fn approval() -> Request {
    Request {
        version: VERSION,
        id: new_id().unwrap(),
        channel: "approval".to_owned(),
        args: vec!["claudeCode".to_owned()],
        wait: true,
        body: b"{}".to_vec(),
        ..Request::default()
    }
}

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o777
}

fn soon(happens: impl Fn() -> bool) -> bool {
    let until = Instant::now() + SOON;
    while !happens() {
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

fn reply(id: &str, answered: bool, body: &[u8]) -> Vec<u8> {
    let head = serde_json::to_vec(&ReplyHead { id: id.to_owned(), answered }).unwrap();
    let mut whole = Vec::new();
    frame::write(&mut whole, &head, body).unwrap();
    whole
}

fn say(stream: &mut Stream, bytes: &[u8]) {
    stream.write_all(bytes).ok();
}

fn serve(mut listener: Listener, answer: impl Fn(&mut Stream, &Request) + Send + 'static) -> Arc<AtomicUsize> {
    let heard = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&heard);
    thread::spawn(move || {
        while let Ok(mut stream) = listener.accept() {
            if let Ok(request) = stream.within(SOON, frame::read_request) {
                counted.fetch_add(1, Ordering::SeqCst);
                answer(&mut stream, &request);
            }
        }
    });
    heard
}

fn allows(stream: &mut Stream, request: &Request) {
    say(stream, &reply(&request.id, true, ALLOW));
    stream.wait_for_ack(SOON);
}

#[test]
fn a_whole_allow_for_this_request_is_the_only_thing_that_allows() {
    let home = Home::new();
    let heard = serve(Listener::bind(&home.recorded()).unwrap(), allows);
    assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()));
    assert_eq!(heard.load(Ordering::SeqCst), 1);
}

#[test]
fn whatever_goes_wrong_the_request_goes_back_to_the_agent() {
    type Wrong = fn(&mut Stream, &Request);
    let wrongs: [(&str, Wrong); 7] = [
        ("it hangs up without a word", |_, _| {}),
        ("nobody answered, whatever the rest says", |stream, request| say(stream, &reply(&request.id, false, ALLOW))),
        ("the answer is for another request", |stream, _| say(stream, &reply("another", true, ALLOW))),
        ("the answer is not a reply", |stream, _| {
            let mut whole = Vec::new();
            frame::write(&mut whole, b"allow", ALLOW).unwrap();
            say(stream, &whole);
        }),
        ("the allow breaks off", |stream, request| {
            let whole = reply(&request.id, true, ALLOW);
            say(stream, &whole[..whole.len() - 1]);
        }),
        ("the answer is said to be endless", |stream, request| {
            say(stream, &[0xff; 8]);
            say(stream, &reply(&request.id, true, ALLOW));
        }),
        ("nothing comes in time", |stream, request| {
            thread::sleep(Duration::from_millis(1_300));
            say(stream, &reply(&request.id, true, ALLOW));
        }),
    ];
    let runs: Vec<_> = wrongs
        .into_iter()
        .map(|(wrong, does)| {
            thread::spawn(move || {
                let home = Home::new();
                let heard = serve(Listener::bind(&home.recorded()).unwrap(), does);
                (wrong, home.ask(), heard.load(Ordering::SeqCst))
            })
        })
        .collect();
    for run in runs {
        let (wrong, outcome, heard) = run.join().unwrap();
        assert_eq!(outcome, Outcome::HandBack, "{wrong}");
        assert!(heard > 0, "{wrong}");
    }
}

#[test]
fn half_an_allow_that_never_ends_is_no_allow() {
    let home = Home::new();
    let (keep, kept) = mpsc::channel::<()>();
    let kept = std::sync::Mutex::new(kept);
    serve(Listener::bind(&home.recorded()).unwrap(), move |stream, request| {
        let whole = reply(&request.id, true, ALLOW);
        say(stream, &whole[..whole.len() - 1]);
        kept.lock().unwrap().recv().ok();
    });
    let begun = Instant::now();
    assert_eq!(home.ask(), Outcome::HandBack);
    assert!(begun.elapsed() < Duration::from_secs(20));
    drop(keep);
}

#[test]
fn an_app_that_dies_hands_back_and_one_that_returns_can_still_answer() {
    let dies = |home: &Home| {
        let mut listener = Listener::bind(&home.recorded()).unwrap();
        thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            stream.within(SOON, frame::read_request).unwrap();
        })
    };
    let home = Home::new();
    let died = dies(&home);
    assert_eq!(home.ask(), Outcome::HandBack);
    died.join().unwrap();

    let home = Home::new();
    let (died, endpoint) = (dies(&home), home.endpoint());
    let returned = thread::spawn(move || {
        died.join().unwrap();
        serve(Listener::bind(&endpoint).unwrap(), allows)
    });
    assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()));
    assert_eq!(returned.join().unwrap().load(Ordering::SeqCst), 1);
}

#[test]
fn without_an_app_it_ends_at_once() {
    let home = Home::new();
    let begun = Instant::now();
    assert_eq!(home.ask(), Outcome::NotListening);
    drop(Listener::bind(&home.recorded()).unwrap());
    assert_eq!(home.ask(), Outcome::NotListening);
    let gone = Client::new(Endpoint::new(home.root.join("missing")));
    assert_eq!(gone.send(&approval()), Outcome::NotListening);
    assert!(begun.elapsed() < Duration::from_millis(500), "{:?}", begun.elapsed());
}

#[test]
fn a_socket_left_behind_by_a_crash_is_nobody_and_is_taken_over() {
    let home = Home::new();
    let (folder, socket) = home.place();
    prepare_private_dir(&folder, current_uid()).unwrap();
    drop(UnixListener::bind(&socket).unwrap());
    home.recorded();
    assert!(socket.exists());
    assert_eq!(home.ask(), Outcome::NotListening);
    serve(Listener::bind(&home.endpoint()).unwrap(), allows);
    assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()));
}

#[test]
fn a_program_the_app_did_not_name_gets_nothing_and_answers_nothing() {
    let home = Home::new();
    let heard = serve(Listener::bind(&home.recorded()).unwrap(), allows);
    home.names(&json!({ "program": "/bin/ls" }));
    assert_eq!(home.ask(), Outcome::Stranger);
    fs::remove_file(home.home.join("relay.json")).unwrap();
    assert_eq!(home.ask(), Outcome::Stranger);
    fs::write(home.home.join("relay.json"), "nonsense").unwrap();
    assert_eq!(home.ask(), Outcome::Stranger);
    assert_eq!(heard.load(Ordering::SeqCst), 0);
    home.recorded();
    assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()));
}

#[test]
fn a_place_somebody_else_could_have_made_is_not_trusted() {
    let home = Home::new();
    let heard = serve(Listener::bind(&home.recorded()).unwrap(), allows);
    let (folder, socket) = home.place();
    for open in [0o755, 0o701, 0o770] {
        fs::set_permissions(&folder, Permissions::from_mode(open)).unwrap();
        assert_eq!(home.ask(), Outcome::Stranger, "{open:o}");
    }
    fs::set_permissions(&folder, Permissions::from_mode(0o700)).unwrap();
    let aside = folder.join("aside");
    fs::rename(&socket, &aside).unwrap();
    std::os::unix::fs::symlink(&aside, &socket).unwrap();
    assert_eq!(home.ask(), Outcome::Stranger);
    fs::remove_file(&socket).unwrap();
    fs::write(&socket, "a file").unwrap();
    assert_eq!(home.ask(), Outcome::Stranger);
    assert_eq!(heard.load(Ordering::SeqCst), 0);
    assert!(Listener::bind(&home.endpoint()).is_err());
    assert_eq!(fs::read(&socket).unwrap(), b"a file");
}

#[test]
fn only_the_same_user_running_the_named_program_is_trusted() {
    let me = current_uid();
    let named = |path: &Path| App { process: None, program: Some(path.to_owned()) };
    let program = || named(&std::env::current_exe().unwrap());
    let (other, gone) = (|| named(Path::new("/bin/ls")), || named(Path::new("/nowhere/fuyu")));
    assert!(trusted_peer(&program(), Some(me), me, &program()));
    assert!(!trusted_peer(&program(), Some(me + 1), me, &program()));
    assert!(!trusted_peer(&program(), Some(0), me, &program()));
    assert!(!trusted_peer(&program(), None, me, &program()));
    assert!(!trusted_peer(&program(), Some(me), me, &other()));
    assert!(!trusted_peer(&program(), Some(me), me, &App::default()));
    assert!(!trusted_peer(&App::default(), Some(me), me, &program()));
    assert!(!trusted_peer(&App::default(), Some(me), me, &App::default()));
    assert!(!trusted_peer(&gone(), Some(me), me, &gone()));
    let with = |process, app: App| App { process: Some(process), ..app };
    assert!(trusted_peer(&with((7, 9), gone()), Some(me), me, &with((7, 9), other())));
    assert!(!trusted_peer(&with((7, 9), gone()), Some(me + 1), me, &with((7, 9), other())));
    assert!(!trusted_peer(&with((7, 9), gone()), None, me, &with((7, 9), other())));
    for process in [(7, 8), (6, 9)] {
        assert!(!trusted_peer(&with((7, 9), gone()), Some(me), me, &with(process, other())), "{process:?}");
    }
    assert!(!trusted_peer(&with((7, 9), gone()), Some(me), me, &other()));
    assert!(!trusted_peer(&gone(), Some(me), me, &with((7, 9), other())));
}

#[test]
fn the_app_is_known_again_after_it_was_moved_while_it_runs() {
    let home = Home::new();
    let heard = serve(Listener::bind(&home.endpoint()).unwrap(), allows);
    let moved = home.root.join("Downloads").join("Fuyu.app").join("fuyu");
    home.endpoint().record_program(&moved).unwrap();
    assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()));
    let (pid, started) = running(std::process::id()).unwrap();
    assert_eq!(home.endpoint().process(), Some((pid, started)));
    for record in [
        json!({ "program": moved, "pid": pid, "started": started + 1 }),
        json!({ "program": moved, "pid": parent_id(), "started": started }),
        json!({ "program": moved, "pid": pid }),
        json!({ "program": moved, "started": started }),
        json!({ "program": moved, "pid": pid.to_string(), "started": started.to_string() }),
        json!({ "program": moved }),
    ] {
        home.names(&record);
        assert_eq!(home.ask(), Outcome::Stranger, "{record}");
    }
    assert_eq!(heard.load(Ordering::SeqCst), 1);
}

#[test]
fn both_ends_see_who_the_other_one_is() {
    let home = Home::new();
    let mut listener = Listener::bind(&home.recorded()).unwrap();
    let Connect::Open(caller) = connect(&home.endpoint()) else { panic!("not open") };
    let server = listener.accept().unwrap();
    for fd in [caller.inner.as_raw_fd(), server.inner.as_raw_fd()] {
        assert_eq!(peer_uid(fd), Some(current_uid()));
        assert_eq!(peer_pid(fd), Some(std::process::id()));
    }
    assert_eq!((peer_uid(-1), peer_pid(-1)), (None, None));
}

#[test]
fn only_the_user_can_reach_it_and_a_second_app_cannot_take_it() {
    let home = Home::new();
    let endpoint = home.recorded();
    let (folder, socket) = home.place();
    fs::create_dir_all(&folder).unwrap();
    fs::set_permissions(&folder, Permissions::from_mode(0o755)).unwrap();
    let first = Listener::bind(&endpoint).unwrap();
    assert_eq!((mode(&folder), mode(&socket), mode(&lock_path(&socket))), (0o700, 0o600, 0o600));
    let second = Listener::bind(&endpoint).err().unwrap();
    assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
    assert!(socket.exists());
    drop(first);
    assert!(!socket.exists());
    drop(Listener::bind(&endpoint).unwrap());
}

#[test]
fn a_lingering_lock_let_go_shortly_after_does_not_fail_bind() {
    let home = Home::new();
    let (folder, socket) = home.place();
    prepare_private_dir(&folder, current_uid()).unwrap();
    let lock = lock_path(&socket);
    let first = acquire_lock(&lock, current_uid()).unwrap();
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        drop(first);
    });
    let second = acquire_lock(&lock, current_uid()).unwrap();
    release.join().unwrap();
    let busy = acquire_lock(&lock, current_uid()).err().unwrap();
    assert_eq!(busy.kind(), io::ErrorKind::AddrInUse);
    drop(second);
}

#[test]
fn a_long_home_with_an_odd_name_still_meets() {
    let odd = ["o'hare \u{ff06} \"co\" $HOME", "一个名字很长很长很长很长的文件夹", "\u{6d6e}\u{5c7f} \u{1f3dd}"];
    for folders in [&odd[..1], &odd[..]] {
        let home = Home::inside(folders);
        let (_, socket) = home.place();
        assert!(socket.as_os_str().as_bytes().len() <= SUN_PATH_LIMIT);
        serve(Listener::bind(&home.recorded()).unwrap(), allows);
        assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()), "{folders:?}");
    }
    let long = PathBuf::from(format!("/{}", "a".repeat(200)));
    let deep = PathBuf::from(format!("/{}", "t".repeat(90)));
    let last = |home: &Path| socket_places_with(home, 501, Some(&deep));
    let places = last(&long);
    assert_eq!((places.len(), places[0].0.as_path()), (1, Path::new("/private/tmp/fuyu-r-501")));
    assert!(places[0].1.as_os_str().as_bytes().len() <= SUN_PATH_LIMIT);
    assert_ne!(places, last(&long.join("b")));
}

#[test]
fn a_home_that_cannot_hold_a_socket_meets_in_the_temporary_folder() {
    let home = Home::new();
    let in_the_way = home.home.join("relay");
    fs::write(&in_the_way, "a file").unwrap();
    let listener = Listener::bind(&home.recorded()).unwrap();
    let elsewhere = listener.sock.clone();
    assert!(!elsewhere.starts_with(fs::canonicalize(&home.home).unwrap()));
    assert_eq!((mode(elsewhere.parent().unwrap()), mode(&elsewhere)), (0o700, 0o600));
    let second = Listener::bind(&home.endpoint()).err().unwrap();
    assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
    serve(listener, allows);
    assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()));
    home.names(&json!({ "program": "/bin/ls" }));
    assert_eq!(home.ask(), Outcome::Stranger);
    assert_eq!(fs::read(&in_the_way).unwrap(), b"a file");
}

#[test]
fn a_home_that_cannot_hold_a_socket_says_not_listening_when_closed() {
    let home = Home::new();
    fs::write(home.home.join("relay"), "a file").unwrap();
    assert_eq!(home.ask(), Outcome::NotListening);
    let listener = Listener::bind(&home.recorded()).unwrap();
    drop(listener);
    assert_eq!(home.ask(), Outcome::NotListening);

    let fat = Home::new();
    let folder = fat.home.join("relay");
    fs::create_dir_all(&folder).unwrap();
    fs::set_permissions(&folder, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(fat.ask(), Outcome::NotListening);
}

#[test]
fn a_question_outlives_a_restart_when_the_app_has_to_listen_elsewhere() {
    for what in ["a file", "a link"] {
        let home = Home::new();
        let in_the_way = home.home.join("relay");
        if what == "a file" {
            fs::write(in_the_way, what).unwrap();
        } else {
            std::os::unix::fs::symlink(&home.root, in_the_way).unwrap();
        }
        let mut first = Listener::bind(&home.recorded()).unwrap();
        assert!(!first.sock.starts_with(fs::canonicalize(&home.root).unwrap()), "{what}");
        let endpoint = home.endpoint();
        let returned = thread::spawn(move || {
            first.accept().unwrap().within(SOON, frame::read_request).unwrap();
            drop(first);
            thread::sleep(Duration::from_millis(500));
            serve(Listener::bind(&endpoint).unwrap(), allows)
        });
        let client = Client { endpoint: home.endpoint(), wait: SOON, reconnect: Duration::from_secs(3) };
        assert_eq!(client.send(&approval()), Outcome::Answer(ALLOW.to_vec()), "{what}");
        returned.join().unwrap();
    }
}

#[test]
fn a_second_start_that_fails_leaves_the_lock_of_the_first_alone() {
    let home = Home::new();
    let first = Listener::bind(&home.recorded()).unwrap();
    let lock = lock_path(&first.sock);
    fs::set_permissions(&lock, Permissions::from_mode(0o000)).unwrap();
    let second = Listener::bind(&home.endpoint());
    assert!(second.is_err() || second.is_ok_and(|second| second.sock != first.sock));
    assert!(lock.exists() && first.sock.exists());
    fs::set_permissions(&lock, Permissions::from_mode(0o600)).unwrap();
    assert_eq!(Listener::bind(&home.endpoint()).err().unwrap().kind(), io::ErrorKind::AddrInUse);
}

#[test]
fn a_place_that_did_not_work_is_left_as_it_was() {
    let home = Home::new();
    let (folder, _) = home.place();
    let (dir, sock) = (folder.join("x"), folder.join("x").join("s".repeat(200)));
    prepare_private_dir(&folder, current_uid()).unwrap();
    assert!(Listener::bind_at(&home.home, &dir, &sock, current_uid()).is_err());
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(home.ask(), Outcome::NotListening);
}

#[test]
fn what_arrived_before_the_other_side_left_is_still_read() {
    let (near, mut far) = UnixStream::pair().unwrap();
    far.write_all(b"ok").unwrap();
    drop(far);
    let mut stream = Stream::new(limited(near));
    assert!(stream.ready().unwrap() && !stream.closed());
    let mut word = [0; 2];
    stream.within(SOON, |stream| stream.read_exact(&mut word)).unwrap();
    assert_eq!(&word, b"ok");
    assert!(stream.closed() && stream.ready().is_err());
    assert!(!stream.wait_for_ack(SOON));
}

#[test]
fn a_silent_or_a_deaf_other_side_does_not_hold_it_for_ever() {
    let (near, mut far) = UnixStream::pair().unwrap();
    let mut stream = Stream::new(limited(near));
    assert!(!stream.ready().unwrap() && !stream.closed());
    far.write_all(b"o").unwrap();
    let begun = Instant::now();
    let mut word = [0; 2];
    let error = stream.within(Duration::from_millis(80), |stream| stream.read_exact(&mut word)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(begun.elapsed() < Duration::from_secs(2));
    assert!(stream.write_all(&vec![0; 8 * 1024 * 1024]).is_err());
    assert!(begun.elapsed() < WRITE_LIMIT * 3);
}

#[test]
fn many_hooks_at_once_all_get_their_own_answer() {
    let home = Home::new();
    serve(Listener::bind(&home.recorded()).unwrap(), |stream, request| {
        say(stream, &reply(&request.id, true, request.id.as_bytes()));
        stream.wait_for_ack(SOON);
    });
    let endpoint = home.endpoint();
    let asked: Vec<_> = (0..40)
        .map(|_| {
            let client = Client::new(endpoint.clone());
            thread::spawn(move || {
                let request = approval();
                (client.send(&request), request.id)
            })
        })
        .collect();
    for one in asked {
        let (outcome, id) = one.join().unwrap();
        assert_eq!(outcome, Outcome::Answer(id.into_bytes()));
    }
}

const LOCK_UN: c_int = 0x08;

unsafe extern "C" {
    fn listen(socket: c_int, backlog: c_int) -> c_int;
}

#[test]
fn more_hooks_than_fit_in_the_queue_all_get_their_own_answer() {
    let home = Home::new();
    let listener = Listener::bind(&home.recorded()).unwrap();
    assert_eq!(unsafe { listen(listener.inner.as_raw_fd(), 4) }, 0);
    let endpoint = home.endpoint();
    let asked: Vec<_> = (0..40)
        .map(|_| {
            let client = Client::new(endpoint.clone());
            thread::spawn(move || {
                let request = approval();
                (client.send(&request), request.id)
            })
        })
        .collect();
    thread::sleep(Duration::from_millis(200));
    serve(listener, |stream, request| {
        say(stream, &reply(&request.id, true, request.id.as_bytes()));
        stream.wait_for_ack(SOON);
    });
    for one in asked {
        let (outcome, id) = one.join().unwrap();
        assert_eq!(outcome, Outcome::Answer(id.into_bytes()));
    }
}

#[test]
fn a_hook_that_looks_for_the_app_is_never_in_its_way() {
    let home = Home::new();
    let socket = home.home.join("s");
    let until = Instant::now() + Duration::from_millis(400);
    let looking: Vec<_> = (0..4)
        .map(|_| {
            let socket = socket.clone();
            thread::spawn(move || {
                while Instant::now() < until {
                    listener_holds_lock(&socket);
                }
            })
        })
        .collect();
    let lock = File::create(lock_path(&socket)).unwrap();
    let (mut taken, mut refused) = (0, 0);
    while Instant::now() < until {
        if unsafe { flock(lock.as_raw_fd(), LOCK_EX | LOCK_NB) } == 0 {
            taken += 1;
            assert!(listener_holds_lock(&socket));
            assert_eq!(unsafe { flock(lock.as_raw_fd(), LOCK_UN) }, 0);
        } else {
            refused += 1;
        }
    }
    looking.into_iter().for_each(|one| one.join().unwrap());
    assert!(taken > 0 && refused == 0, "{taken} taken, {refused} refused");
    assert!(!listener_holds_lock(&socket));
}

#[test]
fn what_is_cleaned_away_outside_the_home_comes_back() {
    let home = Home::new();
    let folder = home.root.join("elsewhere");
    let (socket, lock) = (folder.join("s"), lock_path(&folder.join("s")));
    serve(home.listen_in(&folder), allows);
    let works = || UnixStream::connect(&socket).is_ok() && listener_holds_lock(&socket);
    assert!(works());
    let clean = |what: &str| match what {
        "the lock" => fs::remove_file(&lock),
        "the socket" => fs::remove_file(&socket),
        "both" => fs::remove_file(&lock).and_then(|()| fs::remove_file(&socket)),
        _ => fs::remove_dir_all(&folder),
    };
    for what in ["the lock", "the socket", "both", "the folder", "the lock"] {
        clean(what).unwrap();
        assert!(soon(works), "{what}");
        assert_eq!((mode(&folder), mode(&socket), mode(&lock)), (0o700, 0o600, 0o600), "{what}");
    }
}

#[test]
fn a_socket_that_is_removed_comes_back_but_a_home_can_still_be_deleted() {
    let home = Home::new();
    serve(Listener::bind(&home.recorded()).unwrap(), allows);
    let (folder, socket) = home.place();
    fs::remove_file(&socket).unwrap();
    assert_eq!(home.ask(), Outcome::Answer(ALLOW.to_vec()));
    fs::remove_dir_all(&folder).unwrap();
    thread::sleep(Duration::from_millis(400));
    assert!(!folder.exists());
    assert_eq!(home.ask(), Outcome::NotListening);
    fs::remove_dir_all(&home.home).unwrap();
    thread::sleep(Duration::from_millis(400));
    assert!(!home.home.exists());
}

#[test]
fn what_stood_in_the_way_for_a_moment_does_not_silence_the_app_for_good() {
    let home = Home::new();
    serve(Listener::bind(&home.recorded()).unwrap(), allows);
    let (folder, _) = home.place();
    fs::rename(&folder, home.root.join("aside")).unwrap();
    fs::write(&folder, "a file").unwrap();
    thread::sleep(Duration::from_millis(400));
    assert_eq!(home.ask(), Outcome::NotListening);
    fs::remove_file(&folder).unwrap();
    fs::create_dir(&folder).unwrap();
    assert!(soon(|| home.ask() == Outcome::Answer(ALLOW.to_vec())));
}

#[test]
fn a_report_for_the_app_of_another_account_is_not_left_in_its_home() {
    let home = Home::new();
    let (record, inbox) = (home.home.join("relay.json"), home.home.join("relay-inbox"));
    std::os::unix::fs::symlink("/etc/hosts", &record).unwrap();
    assert!(crate::store(&home.home, &approval()).is_err());
    assert!(!inbox.exists());
    fs::remove_file(&record).unwrap();
    home.recorded();
    crate::store(&home.home, &approval()).unwrap();
    assert_eq!(crate::drain(&home.home).len(), 1);
}

#[test]
fn a_program_of_the_system_is_seen_too_so_the_way_up_does_not_end_at_login() {
    let launchd = about(LAUNCHD).unwrap();
    assert_eq!((launchd.parent, launchd.name.as_str()), (0, "launchd"));
    let me = about(std::process::id()).unwrap();
    assert_eq!(me.parent, parent_id());
    assert!(me.started > launchd.started && launchd.started > 1_000_000_000_000_000);
    assert!(about(0).is_none() && about(u32::MAX).is_none() && about(999_999).is_none());
}

#[test]
fn the_programs_above_start_with_the_one_that_ran_it() {
    let above = ancestors();
    assert_eq!(above.first().map(|one| one.pid), Some(parent_id()));
    assert!(above.len() <= MAX_ANCESTORS && above.iter().all(|one| one.pid > LAUNCHD));
    assert!(above.iter().all(|one| !one.name.is_empty() && one.started.is_some_and(|started| started > 0)));
    let mut pids: Vec<u32> = above.iter().map(|one| one.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    assert_eq!(pids.len(), above.len());
}
