use std::{
    process::Command,
    sync::mpsc,
    time::Duration,
};

use super::*;

fn plugged(protocol: &str, internal: Option<bool>, removable: bool) -> Facts {
    Facts {
        protocol: protocol.to_owned(),
        internal,
        removable,
        ..Facts::default()
    }
}

#[test]
fn drives_people_plug_in_are_told_from_the_rest() {
    for external in [
        plugged("USB", Some(false), true),
        plugged("USB", Some(false), false),
        plugged("PCI-Express", Some(false), false),
        plugged("Secure Digital", Some(true), true),
        plugged("Thunderbolt", None, false),
        plugged("", None, true),
    ] {
        assert!(external.is_external(), "{external:?}");
    }
    for other in [
        plugged("Apple Fabric", Some(true), false),
        plugged("Disk Image", Some(false), true),
        plugged("Virtual Interface", Some(false), true),
        plugged("SATA", None, false),
        Facts { network: true, ..plugged("", Some(false), true) },
    ] {
        assert!(!other.is_external(), "{other:?}");
    }
}

#[test]
fn only_what_the_finder_shows_counts() {
    let hidden = libc::MNT_DONTBROWSE as u32;
    assert!(is_shown(Path::new("/Volumes/备份 盘"), 0));
    for (path, flags) in [
        ("/", 0),
        ("/Volumes", 0),
        ("/Volumes/USB", hidden),
        ("/Volumes/.timemachine", 0),
        ("/Volumes/USB/inside", 0),
        ("/System/Volumes/Data", 0),
    ] {
        assert!(!is_shown(Path::new(path), flags), "{path}");
    }
}

#[test]
fn the_disk_of_the_system_is_known_and_is_not_external() {
    let session = session().unwrap();
    let all = mounted().unwrap();
    let data = all.iter().find(|mount| root(mount) == Path::new("/System/Volumes/Data"));
    let data = data.or_else(|| all.iter().find(|mount| root(mount) == Path::new("/"))).unwrap();
    let facts = disk_facts(&session, data).unwrap();
    assert_eq!(facts.internal, Some(true), "{facts:?}");
    assert_eq!((facts.uuid.len(), facts.is_external()), (36, false));
    assert!(!facts.name.is_empty() && !facts.file_system.is_empty());
    let external = System.external().unwrap();
    assert!(external.iter().all(|volume| volume.root.starts_with("/Volumes/")));
}

#[test]
fn watching_can_be_started_and_stopped_again_and_again() {
    for _ in 0..50 {
        drop(System.watch(Box::new(|| {})).unwrap());
    }
}

fn hdiutil(args: &[&str]) {
    let done = Command::new("/usr/bin/hdiutil").args(args).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}

#[test]
#[ignore = "makes and mounts a small disk image in a temporary folder"]
fn a_disk_that_comes_and_goes_is_told_and_a_disk_image_is_not_a_drive() {
    let folder = std::env::temp_dir().join(format!("fuyu-disk-{}", std::process::id()));
    let (image, mount) = (folder.join("one.dmg"), folder.join("mounted"));
    std::fs::create_dir_all(&mount).unwrap();
    let (image, place) = (image.to_str().unwrap(), mount.to_str().unwrap());
    hdiutil(&["create", "-size", "8m", "-fs", "ExFAT", "-volname", "ONE", image]);

    let (tell, told) = mpsc::channel();
    let every = Watch::start(|_| true, Box::new(move || tell.send(()).unwrap_or_default())).unwrap();
    let (tell_drive, told_drive) = mpsc::channel();
    let drives = System.watch(Box::new(move || tell_drive.send(()).unwrap_or_default())).unwrap();
    assert!(told.recv_timeout(Duration::from_secs(1)).is_err());

    hdiutil(&["attach", "-nobrowse", "-mountpoint", place, image]);
    told.recv_timeout(Duration::from_secs(5)).unwrap();
    let session = session().unwrap();
    let real = std::fs::canonicalize(&mount).unwrap();
    let all = mounted().unwrap();
    let found = all.iter().find(|one| root(one) == real).unwrap();
    let facts = disk_facts(&session, found).unwrap();
    assert_eq!((facts.name.as_str(), facts.file_system.as_str()), ("ONE", "exFAT"));
    assert!(!facts.is_external());
    let volume = volume(&real, found, facts).unwrap();
    assert!(volume.total_bytes.unwrap() > volume.free_bytes.unwrap());

    while told.recv_timeout(Duration::from_millis(500)).is_ok() {}
    hdiutil(&["detach", place]);
    told.recv_timeout(Duration::from_secs(5)).unwrap();
    every.stop();
    drop(drives);
    assert!(told_drive.try_recv().is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}
