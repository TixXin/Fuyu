use std::fs;

use super::*;

const NOW: u64 = 10_000_000;

fn lock(computer: &str, at: u64) -> io::Result<Option<Vec<u8>>> {
    let lock = Lock {
        computer: computer.into(),
        pid: 1,
        at,
    };
    Ok(Some(serde_json::to_vec(&lock).unwrap()))
}

#[test]
fn the_first_place_that_can_be_used_wins() {
    let root = tempfile::tempdir().unwrap();
    let place = |name: &str| root.path().join(name);
    let (data, exe, usual) = (place("app-data"), place("exe"), place("usual"));
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&exe).unwrap();
    let asked = place("asked").to_string_lossy().into_owned();
    let mut search = Search {
        asked: Some(&asked),
        beside: Some(&exe),
        usual: Some(&usual),
        app_data: &data,
    };
    let found = |search: &Search| {
        let home = search.find();
        (home.path, home.source)
    };
    assert_eq!(found(&search), (place("asked"), Source::Asked));
    for not_a_place in ["", "  ", "relative"] {
        search.asked = Some(not_a_place);
        assert_eq!(found(&search), (usual.clone(), Source::Usual));
    }
    let pointer = serde_json::json!({ "home": place("pointed") });
    fs::write(data.join(POINTER), format!("\u{feff}{pointer}")).unwrap();
    assert_eq!(found(&search), (place("pointed"), Source::Pointed));
    fs::write(exe.join(PORTABLE), "").unwrap();
    assert_eq!(found(&search), (exe.join("data"), Source::Portable));
    assert_eq!(fs::read_dir(exe.join("data")).unwrap().count(), 0);
    fs::remove_dir(exe.join("data")).unwrap();
    fs::write(exe.join("data"), "a file").unwrap();
    let home = search.find();
    assert_eq!(
        (home.source, home.blocked),
        (Source::Pointed, Some(exe.join("data")))
    );
    fs::write(data.join(POINTER), r#"{ "home": "relative" }"#).unwrap();
    search.usual = None;
    assert_eq!(found(&search), (data.clone(), Source::AppData));
}

#[test]
fn only_a_fresh_lock_of_another_computer_is_in_the_way() {
    let by = |computer: &str| Taken::By {
        computer: computer.into(),
    };
    let stale = STALE.as_millis() as u64;
    assert_eq!(judge(Ok(None), "DESK", NOW), Taken::Free);
    assert_eq!(judge(lock("desk", NOW), "DESK", NOW), Taken::Free);
    assert_eq!(judge(lock("LAP", NOW - 1000), "DESK", NOW), by("LAP"));
    assert_eq!(judge(lock("LAP", NOW - stale), "DESK", NOW), Taken::Free);
}

#[test]
fn a_clock_that_runs_ahead_and_a_damaged_lock_are_not_trusted() {
    let unclear = |computer: Option<&str>| Taken::Unclear {
        computer: computer.map(Into::into),
    };
    assert_eq!(
        judge(lock("LAP", NOW + 1), "DESK", NOW),
        unclear(Some("LAP"))
    );
    assert_eq!(judge(Ok(Some(b"{".to_vec())), "DESK", NOW), unclear(None));
    assert_eq!(
        judge(Err(io::Error::other("busy")), "DESK", NOW),
        unclear(None)
    );
}

#[test]
fn a_lock_nobody_touches_is_free_after_a_while() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(LOCK);
    let (whole, look) = (Duration::from_millis(200), Duration::from_millis(10));
    fs::write(&path, "x").unwrap();
    assert!(watch(&path, whole, look));
    let writes = path.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        fs::write(writes, "y").unwrap();
    });
    assert!(!watch(&path, Duration::from_secs(20), look));
    writer.join().unwrap();
    fs::remove_file(&path).unwrap();
    assert!(watch(&path, Duration::from_secs(20), look));
    fs::create_dir(&path).unwrap();
    assert!(!watch(&path, whole, look));
}

#[test]
fn a_lock_goes_with_its_owner_but_never_takes_another_one_along() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(LOCK);
    let held = hold(home.path(), "DESK").unwrap();
    assert!(matches!(taken(home.path(), "LAP"), Taken::By { computer } if computer == "DESK"));
    assert_eq!(taken(home.path(), "desk"), Taken::Free);
    drop(held);
    assert!(!path.exists());
    let held = hold(home.path(), "DESK").unwrap();
    fs::write(&path, lock("LAP", 1).unwrap().unwrap()).unwrap();
    drop(held);
    assert!(path.exists());
}
