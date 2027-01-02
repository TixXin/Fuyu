use std::{
    fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, Ordering},
    },
};

use fuyu_system_base::{
    Bytes, Caller,
    blob::{Blob, Id, MAX_BORROWERS, MAX_LEND_SECONDS, MAX_READ, Read as Range, Save},
};

use super::{quota::LEAST, *};
use crate::{Code, clock::Clock, oneshot::wait, path::to_slash, test_dir::TestDir, trace::Trace};

fn blobs(dir: &TestDir) -> (Blobs, Arc<Mutex<Vec<String>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&seen);
    let data = dir.join("data");
    let places = Places::new(
        Arc::new(move |plugin: &str| data.join(plugin)),
        Arc::new(move |trace: Trace| heard.lock().unwrap().push(trace.detail)),
    );
    (Blobs::new(dir.join("spill"), places), seen)
}

fn spilled(dir: &TestDir) -> usize {
    fs::read_dir(dir.join("spill")).map_or(0, Iterator::count)
}

fn large() -> Vec<u8> {
    (0..SPILL + 100).map(|at| (at % 251) as u8).collect()
}

#[test]
fn a_range_is_read_and_sized_by_its_own_plugin_only() {
    let dir = TestDir::new("blob-read");
    let (blobs, _) = blobs(&dir);
    let id = blobs.put("a", b"0123456789".to_vec()).unwrap();
    assert_eq!(blobs.size("a", id).unwrap(), 10);
    assert_eq!(blobs.read("a", id, 2, Some(3)).unwrap(), b"234");
    assert_eq!(blobs.read("a", id, 8, Some(100)).unwrap(), b"89");
    assert_eq!(blobs.read("a", id, 0, None).unwrap(), b"0123456789");
    assert_eq!(blobs.read("a", id, 99, None).unwrap(), b"");
    assert_eq!(*blobs.bytes("a", id).unwrap(), b"0123456789");
    for who in ["b", ""] {
        assert_eq!(blobs.size(who, id).unwrap_err().code, Code::NotFound);
        assert_eq!(
            blobs.read(who, id, 0, None).unwrap_err().code,
            Code::NotFound
        );
        assert_eq!(blobs.bytes(who, id).unwrap_err().code, Code::NotFound);
        assert_eq!(blobs.save(who, id, "x").unwrap_err().code, Code::NotFound);
        assert!(!blobs.remove(who, id));
    }
    assert_eq!(spilled(&dir), 0);
    assert!(blobs.remove("a", id));
    assert!(!blobs.remove("a", id));
    assert_eq!(blobs.size("a", id).unwrap_err().code, Code::NotFound);
}

#[test]
fn large_data_goes_to_a_temporary_file_that_leaves_with_the_blob() {
    let dir = TestDir::new("blob-spill");
    fs::create_dir_all(dir.join("spill")).unwrap();
    fs::write(dir.join("spill/1-1.blob"), b"left behind").unwrap();
    let (blobs, _) = blobs(&dir);
    assert_eq!(spilled(&dir), 0);

    let bytes = large();
    let size = bytes.len() as u64;
    let first = blobs.put("a", bytes.clone()).unwrap();
    let second = blobs.put_from("a", &mut bytes.as_slice()).unwrap();
    let other = blobs.put_from("b", &mut &b"small"[..]).unwrap();
    let theirs = blobs.put("b", bytes.clone()).unwrap();
    assert_eq!(spilled(&dir), 3);
    for id in [first, second] {
        assert_eq!(blobs.size("a", id).unwrap(), size);
        assert_eq!(
            blobs.read("a", id, size - 4, None).unwrap(),
            bytes[bytes.len() - 4..]
        );
        assert_eq!(*blobs.bytes("a", id).unwrap(), bytes);
        assert_eq!(
            blobs.read("a", id, 0, None).unwrap_err().code,
            Code::Invalid
        );
        assert_eq!(
            blobs.read("a", id, 0, Some(MAX_READ)).unwrap().len() as u64,
            MAX_READ
        );
    }
    assert!(blobs.remove("a", first));
    assert_eq!(spilled(&dir), 2);
    blobs.release("a");
    assert_eq!(spilled(&dir), 1);
    assert_eq!(blobs.size("a", second).unwrap_err().code, Code::NotFound);
    assert_eq!(blobs.size("b", other).unwrap(), 5);
    assert_eq!(blobs.size("b", theirs).unwrap(), size);
    drop(blobs);
    assert_eq!(spilled(&dir), 0);
}

#[test]
fn saving_replaces_a_file_and_notes_what_is_outside_the_data_folder() {
    let dir = TestDir::new("blob-save");
    let (blobs, seen) = blobs(&dir);
    let id = blobs.put("a", b"picture".to_vec()).unwrap();

    let own = blobs.save("a", id, "shot.png").unwrap();
    assert!(own.ends_with("data/a/shot.png"), "{own}");
    assert_eq!(fs::read(dir.join("data/a/shot.png")).unwrap(), b"picture");
    assert!(seen.lock().unwrap().is_empty());

    let outside = dir.join("out.png");
    fs::write(&outside, b"old").unwrap();
    let saved = blobs.save("a", id, &to_slash(&outside)).unwrap();
    assert_eq!(fs::read(&outside).unwrap(), b"picture");
    assert_eq!(*seen.lock().unwrap(), [format!("write {saved}")]);

    let big = blobs.put("a", large()).unwrap();
    blobs.save("a", big, "big.bin").unwrap();
    assert_eq!(fs::read(dir.join("data/a/big.bin")).unwrap(), large());

    let lost = blobs.save("a", id, "no/such/folder.png").unwrap_err();
    assert_eq!(lost.code, Code::NotFound, "{lost}");
    assert!(blobs.save("a", id, "").is_err());
}

#[cfg(windows)]
#[test]
fn saving_never_writes_through_a_link() {
    let dir = TestDir::new("blob-link");
    let (blobs, _) = blobs(&dir);
    let id = blobs.put("a", b"x".to_vec()).unwrap();
    blobs.save("a", id, "made").unwrap();
    fs::create_dir_all(dir.join("elsewhere")).unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([
            dir.join("data").join("a").join("door"),
            dir.join("elsewhere"),
        ])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    assert_eq!(blobs.save("a", id, "door").unwrap_err().code, Code::Invalid);
}

#[test]
fn plugins_call_it_through_the_contract() {
    let dir = TestDir::new("blob-service");
    let (blobs, _) = blobs(&dir);
    let id = blobs.put("a", b"hello".to_vec()).unwrap();
    let service = BlobService(blobs);
    let me = || Caller::of(&Arc::from("a"));
    let range = Range::new(id).with_offset(1).with_length(Some(3));
    assert_eq!(
        wait(service.read(me(), range.clone())),
        Ok(Bytes(b"ell".to_vec()))
    );
    assert_eq!(wait(service.size(me(), Id::new(id))), Ok(5));
    let save = Save::new(id, "kept".into());
    assert!(
        wait(service.save(me(), save.clone()))
            .unwrap()
            .path
            .ends_with("data/a/kept")
    );
    let stranger = Caller::of(&Arc::from("b"));
    let refused = wait(service.read(stranger.clone(), range)).unwrap_err();
    assert_eq!(refused.code, "not-found");
    assert_eq!(
        wait(service.save(stranger.clone(), save)).unwrap_err().code,
        "not-found"
    );
    assert_eq!(wait(service.release(stranger, Id::new(id))), Ok(false));
    assert_eq!(wait(service.release(me(), Id::new(id))), Ok(true));
    assert_eq!(
        wait(service.size(me(), Id::new(id))).unwrap_err().code,
        "not-found"
    );
}

fn bounded(dir: &TestDir, owner: u64, all: u64) -> Blobs {
    let (blobs, _) = blobs(dir);
    let places = blobs.inner.places.clone();
    let limits = Limits {
        owner,
        all,
        ..Limits::default()
    };
    Blobs::build(dir.join("spill"), places, limits)
}

#[test]
fn a_plugin_and_all_of_them_together_hold_only_so_much() {
    let dir = TestDir::new("blob-quota");
    let blobs = bounded(&dir, 3 * LEAST, 5 * LEAST);
    let put = |owner: &str| blobs.put(owner, b"x".to_vec());
    let mine = [put("a").unwrap(), put("a").unwrap(), put("a").unwrap()];
    assert_eq!(put("a").unwrap_err().code, Code::Busy);
    put("b").unwrap();
    put("b").unwrap();
    for owner in ["b", ""] {
        assert_eq!(put(owner).unwrap_err().code, Code::Busy, "{owner:?}");
    }

    assert!(blobs.remove("a", mine[0]));
    assert!(!blobs.remove("a", mine[0]));
    put("").unwrap();
    assert_eq!(put("a").unwrap_err().code, Code::Busy);

    blobs.release("a");
    blobs.release("b");
    for _ in 0..4 {
        put("").unwrap();
    }
    assert_eq!(put("").unwrap_err().code, Code::Busy);
    assert_eq!(put("a").unwrap_err().code, Code::Busy);
    blobs.release("");
    put("a").unwrap();
}

struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("cut off"))
    }
}

#[test]
fn data_that_does_not_fit_or_breaks_off_leaves_nothing_behind() {
    let dir = TestDir::new("blob-quota-spill");
    let bytes = large();
    let exact = bytes.len() as u64;
    let blobs = bounded(&dir, exact, exact);
    let over = [&bytes[..], b"more"].concat();
    let refused = blobs.put("a", over.clone()).unwrap_err();
    assert_eq!(refused.code, Code::Busy);
    let refused = blobs.put_from("a", &mut over.as_slice()).unwrap_err();
    assert_eq!(refused.code, Code::Busy);
    let mut broken = bytes[..SPILL + 1].chain(Broken);
    let failed = blobs.put_from("a", &mut broken).unwrap_err();
    assert_eq!(failed.code, Code::Failed);
    assert_eq!(spilled(&dir), 0);

    let id = blobs.put_from("a", &mut bytes.as_slice()).unwrap();
    assert_eq!(blobs.size("a", id).unwrap(), exact);
    assert_eq!(blobs.put("b", Vec::new()).unwrap_err().code, Code::Busy);
    assert!(blobs.remove("a", id));
    blobs.put("b", bytes).unwrap();
}

#[test]
fn memory_holds_only_so_much_and_the_rest_goes_to_files() {
    let dir = TestDir::new("blob-memory");
    let places = blobs(&dir).0.inner.places.clone();
    let limits = Limits {
        memory: 10,
        ..Limits::default()
    };
    let blobs = Blobs::build(dir.join("spill"), places, limits);
    let first = blobs.put("a", b"first.".to_vec()).unwrap();
    assert_eq!(spilled(&dir), 0);
    let second = blobs.put("b", b"second".to_vec()).unwrap();
    assert_eq!(spilled(&dir), 1);
    blobs.put_from("a", &mut &b"four"[..]).unwrap();
    assert_eq!(spilled(&dir), 1);
    blobs.put_from("a", &mut &b"x"[..]).unwrap();
    assert_eq!(spilled(&dir), 2);
    assert_eq!(*blobs.bytes("b", second).unwrap(), b"second");
    assert_eq!(blobs.read("b", second, 3, Some(2)).unwrap(), b"on");

    assert!(blobs.remove("a", first));
    blobs.put("a", b"again.".to_vec()).unwrap();
    assert_eq!(spilled(&dir), 2);
    assert!(blobs.remove("b", second));
    assert_eq!(spilled(&dir), 1);

    blobs.release("a");
    assert_eq!(spilled(&dir), 0);
    blobs.put("a", b"ten bytes!".to_vec()).unwrap();
    assert_eq!(spilled(&dir), 0);
}

struct Set(Arc<AtomicI64>);

impl Clock for Set {
    fn wall_ms(&self) -> i64 {
        0
    }

    fn steady_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }
}

fn timed(dir: &TestDir) -> (Blobs, Arc<Mutex<Vec<String>>>, Arc<AtomicI64>) {
    let (mut blobs, seen) = blobs(dir);
    let time = Arc::new(AtomicI64::new(1000));
    Arc::get_mut(&mut blobs.inner).unwrap().clock = Box::new(Set(Arc::clone(&time)));
    (blobs, seen, time)
}

#[test]
fn a_lent_blob_is_looked_at_and_copied_but_stays_the_owners() {
    let dir = TestDir::new("blob-lend");
    let (blobs, seen, time) = timed(&dir);
    let id = blobs.put("a", b"picture".to_vec()).unwrap();
    assert_eq!(blobs.size("b", id).unwrap_err().code, Code::NotFound);
    blobs.lend("a", id, "b", 10).unwrap();
    assert_eq!(*seen.lock().unwrap(), ["blob lent to b"]);

    assert_eq!(blobs.size("b", id).unwrap(), 7);
    assert_eq!(blobs.read("b", id, 1, Some(3)).unwrap(), b"ict");
    assert_eq!(blobs.copy("b", id, 7).unwrap(), b"picture");
    assert_eq!(blobs.copy("b", id, 6).unwrap_err().code, Code::Invalid);
    for who in ["c", ""] {
        assert_eq!(blobs.size(who, id).unwrap_err().code, Code::NotFound);
        assert_eq!(blobs.copy(who, id, 7).unwrap_err().code, Code::NotFound);
    }
    assert_eq!(blobs.bytes("b", id).unwrap_err().code, Code::NotFound);
    assert!(blobs.reader("b", id).is_err());
    assert_eq!(blobs.save("b", id, "x").unwrap_err().code, Code::NotFound);
    assert!(!blobs.remove("b", id));
    assert_eq!(blobs.lend("b", id, "c", 10).unwrap_err().code, Code::NotFound);
    blobs.release("b");
    assert_eq!(blobs.size("a", id).unwrap(), 7);

    time.store(10_999, Ordering::SeqCst);
    assert_eq!(blobs.size("b", id).unwrap(), 7);
    time.store(11_000, Ordering::SeqCst);
    assert_eq!(blobs.size("b", id).unwrap_err().code, Code::NotFound);
    assert_eq!(seen.lock().unwrap().len(), 1);

    blobs.lend("a", id, "b", 10).unwrap();
    assert!(blobs.remove("a", id));
    assert_eq!(blobs.size("b", id).unwrap_err().code, Code::NotFound);
    assert!(blobs.lock().lent.is_empty());
}

#[test]
fn a_loan_has_a_limited_length_and_a_blob_limited_borrowers() {
    let dir = TestDir::new("blob-lend-limits");
    let (blobs, _, time) = timed(&dir);
    let id = blobs.put("a", large()).unwrap();
    for (to, seconds) in [("", 1), ("a", 1), ("b", 0), ("b", MAX_LEND_SECONDS + 1)] {
        let refused = blobs.lend("a", id, to, seconds).unwrap_err();
        assert_eq!(refused.code, Code::Invalid, "{to:?} {seconds}");
    }
    for at in 0..MAX_BORROWERS {
        blobs.lend("a", id, &format!("p{at}"), 5).unwrap();
    }
    assert_eq!(blobs.lend("a", id, "more", 5).unwrap_err().code, Code::Busy);
    blobs.lend("a", id, "p0", MAX_LEND_SECONDS).unwrap();
    assert_eq!(blobs.copy("p1", id, u64::MAX).unwrap(), large());
    time.store(6000, Ordering::SeqCst);
    blobs.lend("a", id, "more", 5).unwrap();
    assert_eq!(blobs.size("p1", id).unwrap_err().code, Code::NotFound);
    assert!(blobs.size("p0", id).is_ok());
    blobs.release("a");
    assert_eq!(spilled(&dir), 0);
    assert!(blobs.lock().lent.is_empty());
}

#[test]
fn a_command_loan_ends_on_drop_without_cancelling_other_loans() {
    let dir = TestDir::new("blob-command");
    let (blobs, _, _) = timed(&dir);
    let id = blobs.put("owner", vec![7]).unwrap();
    let first = blobs.lend_for_command("owner", id, "reader").unwrap();
    let other = blobs.lend_for_command("owner", id, "reader").unwrap();
    drop(first);
    assert_eq!(blobs.copy("reader", id, 1).unwrap(), [7]);
    drop(other);
    assert!(blobs.size("reader", id).is_err());
    blobs.lend("owner", id, "reader", 60).unwrap();
    drop(blobs.lend_for_command("owner", id, "reader").unwrap());
    assert_eq!(blobs.copy("reader", id, 1).unwrap(), [7]);
    assert!(blobs.lend_for_command("reader", id, "third").is_err());
}

#[test]
fn memory_reads_succeed_even_when_all_disk_slots_are_busy() {
    use std::{sync::mpsc, time::Duration};

    let dir = TestDir::new("blob-memory-no-busy");
    let (blobs, _) = blobs(&dir);
    let mem_id = blobs.put("b", b"icon-bytes".to_vec()).unwrap();
    let spilled_id = blobs.put("b", large()).unwrap();
    let budget = Duration::from_secs(10);
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let mut held = Vec::new();
    for owner in ["a", "a", "a", "a", "c", "c", "c", "c"] {
        let started = started_tx.clone();
        let release = Arc::clone(&release_rx);
        held.push(blobs.inner.calls.run(owner, budget, move |_| {
            started.send(()).unwrap();
            let _ = release.lock().unwrap().recv();
            Ok(())
        }));
    }
    for _ in 0..8 {
        started_rx.recv_timeout(budget).unwrap();
    }
    let service = BlobService(blobs);
    let b = Caller::of(&Arc::from("b"));
    assert_eq!(
        wait(service.read(b.clone(), Range::new(mem_id))),
        Ok(Bytes(b"icon-bytes".to_vec()))
    );
    assert_eq!(
        wait(service.read(b, Range::new(spilled_id).with_length(Some(4))))
            .unwrap_err()
            .code,
        "busy"
    );
    for _ in 0..8 {
        let _ = release_tx.send(());
    }
    for job in held {
        wait(job).unwrap();
    }
}

#[test]
fn adopted_file_moves_into_spilled_blob_and_respects_quota() {
    let dir = TestDir::new("blob-adopt");
    let payload = b"fragmented-mp4-video-bytes";
    let exact = payload.len() as u64;
    let blobs = bounded(&dir, LEAST, LEAST);
    let source = dir.join("recording.mp4");
    fs::write(&source, payload).unwrap();

    let (id, size) = blobs.adopt("a", &source).unwrap();
    assert_eq!(size, exact);
    assert!(!source.exists());
    assert_eq!(spilled(&dir), 1);
    assert_eq!(blobs.size("a", id).unwrap(), exact);
    assert_eq!(blobs.read("a", id, 0, None).unwrap(), payload);

    let extra = dir.join("extra.mp4");
    fs::write(&extra, b"more").unwrap();
    assert_eq!(blobs.adopt("a", &extra).unwrap_err().code, Code::Busy);
    assert!(extra.exists());

    assert!(blobs.remove("a", id));
    assert_eq!(spilled(&dir), 0);
    let (id2, _) = blobs.adopt("a", &extra).unwrap();
    assert!(!extra.exists());
    blobs.release("a");
    assert_eq!(blobs.size("a", id2).unwrap_err().code, Code::NotFound);
    assert_eq!(spilled(&dir), 0);
}
