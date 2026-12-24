use std::{
    fs,
    sync::{Arc, Mutex},
};

use fuyu_system_base::{
    Bytes, Caller,
    blob::{Blob, Id, MAX_READ, Read as Range, Save},
};

use super::*;
use crate::{Code, oneshot::wait, path::to_slash, test_dir::TestDir, trace::Trace};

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
    let range = Range {
        id,
        offset: 1,
        length: Some(3),
    };
    assert_eq!(
        wait(service.read(me(), range.clone())),
        Ok(Bytes(b"ell".to_vec()))
    );
    assert_eq!(wait(service.size(me(), Id { id })), Ok(5));
    let save = Save {
        id,
        path: "kept".into(),
    };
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
    assert_eq!(wait(service.release(stranger, Id { id })), Ok(false));
    assert_eq!(wait(service.release(me(), Id { id })), Ok(true));
    assert_eq!(
        wait(service.size(me(), Id { id })).unwrap_err().code,
        "not-found"
    );
}
