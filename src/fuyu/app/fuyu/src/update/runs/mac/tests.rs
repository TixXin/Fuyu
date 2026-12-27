use std::{fs, os::unix::fs::PermissionsExt};

use app_market::update::{CLOSED, Outcome, failed_version, finish, keep_previous, pending};

use super::*;

const PROGRAM: &str = "Contents/MacOS/fuyu";
const NAME: &str = "com.tixxin.fuyu-next.pretend";

fn app(at: &Path, name: &str, version: &str, does: &str) {
    let inside = at.join("Contents");
    fs::create_dir_all(inside.join("MacOS")).unwrap();
    fs::create_dir_all(inside.join("Frameworks/One.framework/Versions/A")).unwrap();
    std::os::unix::fs::symlink("A", inside.join("Frameworks/One.framework/Versions/Current")).unwrap();
    let facts = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict>\
         <key>CFBundleIdentifier</key><string>{name}</string><key>CFBundleExecutable</key><string>fuyu</string>\
         <key>CFBundlePackageType</key><string>APPL</string><key>CFBundleShortVersionString</key><string>{version}</string>\
         <key>LSBackgroundOnly</key><true/></dict></plist>"
    );
    fs::write(at.join(FACTS), facts).unwrap();
    fs::write(at.join(PROGRAM), format!("#!/bin/sh\n{does}\n")).unwrap();
    fs::set_permissions(at.join(PROGRAM), fs::Permissions::from_mode(0o755)).unwrap();
}

fn packed(folder: &Path, make: impl Fn(&Path)) -> PathBuf {
    let from = folder.join("made");
    fs::create_dir_all(&from).unwrap();
    make(&from);
    let package = folder.join("Fuyu_1.2.0_aarch64.app.tar.gz");
    let done = Command::new(TAR).arg("-czf").arg(&package).arg("-C").arg(&from).arg(".").status().unwrap();
    assert!(done.success());
    package
}

fn plan(folder: &Path, installer: PathBuf) -> Plan {
    let install = folder.join("Apps").join("我的 Fuyu.app");
    app(&install, NAME, "1.1.0", "touch \"$(dirname \"$0\")/../../../../work/reopened\"");
    let plan = Plan {
        from: "1.1.0".into(),
        to: "1.2.0".into(),
        install,
        program: PROGRAM.into(),
        installer,
        work: folder.join("work"),
        waits_for: 1,
        made_ms: 0,
        format: 1,
        give_up: false,
    };
    keep_previous(&plan).unwrap();
    plan
}

fn version(app: &Path) -> String {
    ask(PLIST, &[Path::new("-c"), Path::new("Print :CFBundleShortVersionString"), &app.join(FACTS)]).unwrap()
}

fn is_whole(app: &Path) -> bool {
    let link = fs::read_link(app.join("Contents/Frameworks/One.framework/Versions/Current"));
    let mode = fs::metadata(app.join(PROGRAM)).unwrap().permissions().mode();
    link.is_ok_and(|link| link == Path::new("A")) && mode & 0o111 == 0o111
}

fn only_the_app_is_left(plan: &Plan) -> bool {
    fs::read_dir(plan.install.parent().unwrap()).unwrap().count() == 1
}

#[test]
fn the_new_app_takes_the_place_of_the_old_one_and_the_old_one_comes_back_whole() {
    let folder = tempfile::tempdir().unwrap();
    let plan = plan(folder.path(), packed(folder.path(), |into| app(&into.join("Fuyu.app"), NAME, "1.2.0", "exit 0")));
    assert!(Here.install(&plan).unwrap());
    assert_eq!(version(&plan.install), "1.2.0");
    assert!(is_whole(&plan.install) && only_the_app_is_left(&plan));
    assert!(!plan.work.join(UNPACKED).exists());
    Here.restore(&plan).unwrap();
    assert_eq!(version(&plan.install), "1.1.0");
    assert!(is_whole(&plan.install) && only_the_app_is_left(&plan));
    clear(&plan.install).unwrap();
    Here.restore(&plan).unwrap();
    assert_eq!(version(&plan.install), "1.1.0");
}

#[test]
fn what_is_not_this_app_is_not_installed_and_the_old_one_is_not_touched() {
    let wrong: [fn(&Path); 5] = [
        |into| app(&into.join("Other.app"), "com.example.other", "1.2.0", "exit 0"),
        |into| {
            app(&into.join("Fuyu.app"), NAME, "1.2.0", "exit 0");
            fs::remove_file(into.join("Fuyu.app").join(PROGRAM)).unwrap();
        },
        |into| ["A.app", "B.app"].iter().for_each(|name| app(&into.join(name), NAME, "1.2.0", "exit 0")),
        |into| {
            app(&into.join("Fuyu.app"), NAME, "1.2.0", "exit 0");
            fs::write(into.join("run-me"), "").unwrap();
        },
        |into| fs::write(into.join("Fuyu.app"), "a file").unwrap(),
    ];
    for make in wrong {
        let folder = tempfile::tempdir().unwrap();
        let plan = plan(folder.path(), packed(folder.path(), make));
        assert!(Here.install(&plan).is_err());
        assert_eq!(version(&plan.install), "1.1.0");
        assert!(only_the_app_is_left(&plan));
        assert!(Here.restore(&plan).is_ok());
    }
    let folder = tempfile::tempdir().unwrap();
    let broken = folder.path().join("broken.tar.gz");
    fs::write(&broken, "not a package").unwrap();
    assert!(Here.install(&plan(folder.path(), broken)).is_err());
}

#[test]
fn it_waits_for_the_old_program_and_knows_where_it_may_not_write() {
    let mut old = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    assert!(!Here.gone(old.id(), Duration::from_millis(300)));
    old.kill().unwrap();
    old.wait().unwrap();
    assert!(Here.gone(old.id(), Duration::from_secs(5)));
    let folder = tempfile::tempdir().unwrap();
    let app = folder.path().join("Fuyu.app");
    fs::create_dir(&app).unwrap();
    assert!(!must_be_replaced_by_hand(&app));
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o555)).unwrap();
    assert!(must_be_replaced_by_hand(&app));
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(must_be_replaced_by_hand(Path::new("/System/Applications/Calculator.app")));
}

#[test]
fn when_the_one_who_waits_is_ended_nothing_is_said_about_the_app() {
    let folder = tempfile::tempdir().unwrap();
    let seen = |does: &str| {
        let open = Command::new("/bin/sh").args(["-c", does]).spawn().unwrap();
        Started { open, was_seen: false }.seen(&folder.path().join("healthy"), Duration::from_secs(10))
    };
    assert_eq!(seen("kill -9 $$"), Seen::Still);
    assert_eq!(seen("exit 0"), Seen::Gone);
    fs::write(folder.path().join(CLOSED), "").unwrap();
    assert_eq!(seen("exit 0"), Seen::Still);
}

#[test]
#[ignore = "opens pretend apps without windows through the system"]
fn a_new_version_that_dies_is_taken_back_and_one_that_closes_by_itself_or_is_well_stays() {
    let work = "$(dirname \"$0\")/../../../../work";
    for (does, outcome) in [
        ("exit 3".to_owned(), Outcome::DidNotStart { restored: true }),
        ("kill -9 $$".to_owned(), Outcome::DidNotStart { restored: true }),
        (format!("[ \"$1\" = --watched ] && touch \"{work}/closed\"; exit 0"), Outcome::NotConfirmed),
        (format!("touch \"{work}/healthy\"; sleep 5"), Outcome::Updated),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let mut old = Command::new("/usr/bin/true").spawn().unwrap();
        old.wait().unwrap();
        let mut plan = plan(folder.path(), packed(folder.path(), |into| app(&into.join("Fuyu.app"), NAME, "1.2.0", &does)));
        plan.waits_for = old.id();
        fs::write(plan.work.join(PENDING), serde_json::to_vec(&plan).unwrap()).unwrap();
        assert_eq!(finish(&plan, &Here), outcome, "{does}");
        assert_eq!(pending(&plan.work).is_some(), outcome == Outcome::NotConfirmed);
        if !matches!(outcome, Outcome::DidNotStart { .. }) {
            assert_eq!(version(&plan.install), "1.2.0");
            assert_eq!(failed_version(&plan.work), None);
            plan.give_up = true;
            fs::write(plan.work.join(PENDING), serde_json::to_vec(&plan).unwrap()).unwrap();
            assert_eq!(finish(&plan, &Here), Outcome::DidNotStart { restored: true });
        }
        assert_eq!(version(&plan.install), "1.1.0");
        assert_eq!(failed_version(&plan.work).as_deref(), Some("1.2.0"));
        std::thread::sleep(Duration::from_secs(2));
        assert!(plan.work.join("reopened").exists(), "the old one is opened again");
    }
}
