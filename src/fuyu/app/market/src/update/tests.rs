use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use semver::Version;

use super::*;
use crate::backup::{Backups, Reason, Trouble};

const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDIyREEwNDQwMzcwNjEzNTMKUldSVEV3WTNRQVRhSXFKYUtsVHNLRTFBaGVtZnBsa3hBLzdrTFh6bnBnVHk5ZDFtdm1ENERNUkgK";
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSVEV3WTNRQVRhSW5DdWptODRIWTB1NXlrcytVYmZTbUtzY2tGSzdaaUY1aklDNnhNcXFFZjgxd3NRbm1mTnVPSWtQLzIyV3kzaGRtVnpYSmk0bzh3QjdBcUEyclJEc3dBPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MjU1Nzg2CWZpbGU6cGtnXzEuMi4wLmV4ZQl2ZXJzaW9uOjEuMi4wCjdJckhhOVNnSWxhY2FydTlycm03V3ZFcGlHVUxjRld0Y2VqTzFtcEE1c2pnMG9aVGVDUXRIR1pob0FJc2Z3UFdZcnBHQ2lnZjRrY0s0dEVPMEtlWkN3PT0K";
const PACKAGE: &[u8] = b"new program 1.2.0\n";
const PLATFORMS: [&str; 2] = ["windows-x86_64-nsis", "windows-x86_64"];
const URL: &str = "https://github.com/TixXin/fuyu/releases/download/v1.2.0/pkg_1.2.0.exe";

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn list(version: &str, url: &str) -> String {
    serde_json::json!({ "version": version, "notes": "n", "platforms": { "windows-x86_64": { "signature": SIGNATURE, "url": url } } })
        .to_string()
}

fn offer() -> Offer {
    Offer {
        version: version("1.2.0"),
        notes: String::new(),
        published_at: None,
        changelog: Changelog::default(),
        url: URL.into(),
        signature: SIGNATURE.into(),
        companions: Default::default(),
    }
}

#[derive(Default)]
struct Web {
    lists: HashMap<&'static str, String>,
    bytes: Vec<u8>,
    drops: RefCell<Vec<usize>>,
    dead: Vec<&'static str>,
    asked: RefCell<Vec<(String, u64)>>,
}

impl Web {
    fn holding(bytes: &[u8]) -> Self {
        Self { bytes: bytes.to_vec(), ..Self::default() }
    }
}

impl Fetch for Web {
    fn text(&self, url: &str) -> Result<String, String> {
        self.lists.get(url).cloned().ok_or_else(|| "no answer".into())
    }

    fn file(&self, url: &str, into: &Path, from: u64, _: u64) -> Result<(), String> {
        self.asked.borrow_mut().push((url.into(), from));
        if self.dead.iter().any(|dead| url.starts_with(dead)) {
            return Err("cannot connect".into());
        }
        let mut held = std::fs::read(into).unwrap_or_default();
        held.truncate(from as usize);
        let rest = self.bytes.get(from as usize..).unwrap_or_default();
        let cut = self.drops.borrow_mut().pop();
        held.extend_from_slice(&rest[..cut.unwrap_or(rest.len()).min(rest.len())]);
        std::fs::write(into, held).unwrap();
        cut.map_or(Ok(()), |_| Err("the connection broke".into()))
    }
}

#[test]
fn only_a_complete_https_or_local_package_is_offered() {
    let good = manifest::offer(&list("v1.2.0", URL), &PLATFORMS).unwrap();
    assert_eq!((good.version.clone(), good.file_name()), (version("1.2.0"), Some("pkg_1.2.0.exe")));
    assert!(manifest::offer(&list("1.2.0", "http://127.0.0.1:8000/pkg.exe"), &PLATFORMS).is_ok());
    for url in ["http://example.com/pkg.exe", "http://127.0.0.1@example.com/pkg.exe", "https://example.com/", "file:///c/pkg.exe"] {
        assert!(manifest::offer(&list("1.2.0", url), &PLATFORMS).is_err(), "{url}");
    }
    assert!(manifest::offer(&list("soon", URL), &PLATFORMS).is_err());
    assert!(manifest::offer(&list("1.2.0", URL), &["darwin-aarch64"]).is_err());
}

#[test]
fn the_newest_of_both_places_is_taken_and_nothing_older_or_equal() {
    let mut web = Web::default();
    web.lists.insert("site", list("1.2.0", URL));
    web.lists.insert("hub", list("1.3.0", URL));
    web.lists.insert("beta", list("1.4.0-beta.1", URL));
    let both = Endpoints { stable: vec!["site".into(), "hub".into()], beta: vec!["beta".into()], mirrors: Vec::new() };
    let offered = |channel, current: &str, endpoints: &Endpoints| {
        check(&web, endpoints, channel, &version(current), &PLATFORMS).map(|offer| offer.map(|offer| offer.version.to_string()))
    };
    assert_eq!(offered(Channel::Stable, "1.0.0", &both), Ok(Some("1.3.0".into())));
    assert_eq!(offered(Channel::Stable, "1.3.0", &both), Ok(None));
    assert_eq!(offered(Channel::Stable, "2.0.0", &both), Ok(None));
    assert_eq!(offered(Channel::Beta, "1.3.0", &both), Ok(Some("1.4.0-beta.1".into())));
    let no_beta = Endpoints { beta: vec!["gone".into()], ..both.clone() };
    assert_eq!(offered(Channel::Beta, "1.0.0", &no_beta), Ok(Some("1.3.0".into())));
    let one = Endpoints { stable: vec!["gone".into(), "site".into()], ..both.clone() };
    assert_eq!(offered(Channel::Stable, "1.0.0", &one), Ok(Some("1.2.0".into())));
    assert!(offered(Channel::Stable, "1.3.0", &one).is_err());
    assert!(check_again(&web, &one, Channel::Stable, &version("1.0.0"), &PLATFORMS, Some(&version("1.3.0"))).is_err());
    assert!(offered(Channel::Beta, "1.3.0", &no_beta).is_err());
    let beta_on_stable = Endpoints { stable: vec!["beta".into()], ..both };
    assert_eq!(offered(Channel::Stable, "1.0.0", &beta_on_stable), Ok(None));
    assert!(check(&web, &Endpoints::default(), Channel::Stable, &version("1.0.0"), &PLATFORMS).is_err());
}

#[test]
fn a_download_that_broke_goes_on_where_it_stopped() {
    let folder = tempfile::tempdir().unwrap();
    let web = Web { drops: RefCell::new(vec![7]), ..Web::holding(PACKAGE) };
    assert!(download(&web, &offer(), &[], KEY, folder.path()).is_err());
    let done = download(&web, &offer(), &[], KEY, folder.path()).unwrap();
    assert_eq!(std::fs::read(&done).unwrap(), PACKAGE);
    assert_eq!(web.asked.borrow().iter().map(|(_, from)| *from).collect::<Vec<_>>(), [0, 7]);
    assert_eq!(download(&web, &offer(), &[], KEY, folder.path()), Ok(done));
    assert_eq!(web.asked.borrow().len(), 2);
}

#[test]
fn a_complete_part_is_promoted_without_contacting_the_server() {
    let folder = tempfile::tempdir().unwrap();
    let done = download(&Web::holding(PACKAGE), &offer(), &[], KEY, folder.path()).unwrap();
    let part = done.with_file_name("part");
    std::fs::rename(&done, &part).unwrap();
    let offline = Web { dead: vec![URL], ..Web::default() };
    assert_eq!(download(&offline, &offer(), &[], KEY, folder.path()), Ok(done.clone()));
    assert!(offline.asked.borrow().is_empty());
    assert!(!part.exists());
    assert_eq!(std::fs::read(done).unwrap(), PACKAGE);
}

#[test]
fn a_part_that_does_not_fit_is_taken_again_from_the_start() {
    let folder = tempfile::tempdir().unwrap();
    let broken = Web { drops: RefCell::new(vec![7]), ..Web::holding(b"something else entirely") };
    assert!(download(&broken, &offer(), &[], KEY, folder.path()).is_err());
    let web = Web::holding(PACKAGE);
    let done = download(&web, &offer(), &[], KEY, folder.path()).unwrap();
    assert_eq!(std::fs::read(done).unwrap(), PACKAGE);
    assert_eq!(web.asked.borrow().iter().map(|(_, from)| *from).collect::<Vec<_>>(), [7, 0]);
}

#[test]
fn a_changed_package_or_a_signature_for_another_version_is_refused_and_not_kept() {
    let folder = tempfile::tempdir().unwrap();
    let web = Web::holding(b"new program 1.2.0!");
    assert!(download(&web, &offer(), &[], KEY, folder.path()).is_err());
    let here = folder.path().join("1.2.0");
    assert!(!here.join("pkg_1.2.0.exe").exists() && !here.join("part").exists());
    let web = Web::holding(PACKAGE);
    let other = Offer { version: version("1.3.0"), ..offer() };
    assert!(download(&web, &other, &[], KEY, folder.path()).unwrap_err().contains("signed for 1.2.0"));
    assert!(web.asked.borrow().is_empty());
    let changed = folder.path().join("changed");
    std::fs::write(&changed, b"new program 1.2.0?").unwrap();
    assert!(verify(&changed, SIGNATURE, KEY, "1.2.0").is_err());
    std::fs::write(&changed, PACKAGE).unwrap();
    assert!(verify(&changed, SIGNATURE, KEY, "1.2.0").is_ok());
    assert!(verify(&changed, SIGNATURE, KEY, "1.2.1").is_err());
}

#[test]
fn an_older_package_may_leave_its_version_out_but_not_name_another() {
    let folder = tempfile::tempdir().unwrap();
    let package = folder.path().join("package");
    std::fs::write(&package, PACKAGE).unwrap();
    assert!(verify_older(&package, SIGNATURE, KEY, "1.2.0").is_ok());
    assert!(verify_older(&package, SIGNATURE, KEY, "1.2.1").unwrap_err().contains("signed for 1.2.0"));

    let key = STANDARD.encode("untrusted comment: key\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3");
    let unnamed = STANDARD.encode(
        "untrusted comment: signature\n\
         RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\n\
         trusted comment: timestamp:1556193335\tfile:test\n\
         y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==",
    );
    let unhashed = STANDARD.encode(
        "untrusted comment: signature\n\
         RWQf6LRCGA9i59SLOFxz6NxvASXDJeRtuZykwQepbDEGt87ig1BNpWaVWuNrm73YiIiJbq71Wi+dP9eKL8OC351vwIasSSbXxwA=\n\
         trusted comment: timestamp:1555779966\tfile:test\n\
         QtKMXWyYcwdpZAlPF7tE2ENJkRd1ujvKjlj1m9RtHTBnZPa5WKU5uWRs5GoP5M/VqE81QFuMKI5k/SfNQUaOAA==",
    );
    std::fs::write(&package, "test").unwrap();
    assert!(verify_older(&package, &unnamed, &key, "1.2.0").is_ok());
    assert!(verify(&package, &unnamed, &key, "1.2.0").is_err());
    assert!(verify_older(&package, &unhashed, &key, "1.2.0").is_err());
    std::fs::write(&package, "Test").unwrap();
    assert!(verify_older(&package, &unnamed, &key, "1.2.0").is_err());
}

struct Pages(Web);

impl Fetch for Pages {
    fn text(&self, url: &str) -> Result<String, String> {
        self.0.text(url)
    }

    fn file(&self, url: &str, into: &Path, from: u64, most: u64) -> Result<(), String> {
        if url.starts_with("https://page.test/") {
            std::fs::write(into, "<html>busy</html>").unwrap();
            return Ok(());
        }
        self.0.file(url, into, from, most)
    }
}

#[test]
fn a_mirror_that_answers_with_a_page_is_passed_over() {
    let folder = tempfile::tempdir().unwrap();
    let web = Pages(Web { dead: vec!["https://github.com/"], ..Web::holding(PACKAGE) });
    let mirrors = ["https://page.test/".into(), "https://mirror.test/".into()];
    let package = download(&web, &offer(), &mirrors, KEY, folder.path()).unwrap();
    assert_eq!(std::fs::read(package).unwrap(), PACKAGE);
}

#[test]
fn a_mirror_is_tried_when_github_cannot_be_reached() {
    let folder = tempfile::tempdir().unwrap();
    let web = Web { dead: vec!["https://github.com/"], ..Web::holding(PACKAGE) };
    assert!(download(&web, &offer(), &["https://mirror.test/".into()], KEY, folder.path()).is_ok());
    assert_eq!(web.asked.borrow()[1].0, format!("https://mirror.test/{URL}"));
}

struct Machine {
    install: PathBuf,
    installs: bool,
    seen: Seen,
    quits: bool,
    quits_late: bool,
    waited: Cell<u32>,
    started: RefCell<Vec<PathBuf>>,
}

struct Started(Seen);

impl Start for Started {
    fn seen(&mut self, _: &Path, _: Duration) -> Seen {
        self.0
    }
}

impl Runs for Machine {
    fn gone(&self, _: u32, _: Duration) -> bool {
        self.waited.set(self.waited.get() + 1);
        self.quits || self.quits_late && self.waited.get() > 1
    }

    fn install(&self, _: &Plan) -> io::Result<bool> {
        std::fs::write(self.install.join("fuyu.exe"), "new").unwrap();
        std::fs::write(self.install.join("bundled").join("a"), "new").unwrap();
        Ok(self.installs)
    }

    fn start(&self, program: &Path) -> io::Result<Box<dyn Start>> {
        self.started.borrow_mut().push(program.to_owned());
        Ok(Box::new(Started(self.seen)))
    }

    fn pause(&self, _: Duration) {}
}

fn updating(installs: bool, seen: Seen) -> (tempfile::TempDir, Plan, Machine) {
    let folder = tempfile::tempdir().unwrap();
    let install = folder.path().join("Fuyu");
    std::fs::create_dir_all(install.join("bundled")).unwrap();
    std::fs::write(install.join("fuyu.exe"), "old").unwrap();
    std::fs::write(install.join("bundled").join("a"), "old").unwrap();
    let plan = Plan {
        from: "1.1.0".into(),
        to: "1.2.0".into(),
        install: install.clone(),
        program: "fuyu.exe".into(),
        installer: folder.path().join("setup.exe"),
        work: folder.path().join("update"),
        waits_for: 1,
        made_ms: 0,
        format: 1,
        give_up: false,
    };
    keep_previous(&plan).unwrap();
    let machine = Machine { install, installs, seen, quits: true, quits_late: false, waited: Cell::default(), started: RefCell::default() };
    (folder, plan, machine)
}

fn held(plan: &Plan) -> [String; 2] {
    let read = |path: PathBuf| std::fs::read_to_string(path).unwrap();
    [read(plan.install.join("fuyu.exe")), read(plan.install.join("bundled").join("a"))]
}

#[test]
fn an_install_that_fails_or_a_new_version_that_dies_goes_back_to_the_old_one() {
    for (installs, seen, starts) in [(false, Seen::Healthy, 1), (true, Seen::Gone, 2)] {
        let (_folder, plan, machine) = updating(installs, seen);
        let outcome = finish(&plan, &machine);
        let back = [Outcome::NotInstalled { restored: true }, Outcome::DidNotStart { restored: true }];
        assert!(back.contains(&outcome), "{outcome:?}");
        assert_eq!(held(&plan), ["old", "old"]);
        assert_eq!(machine.started.borrow().len(), starts);
        assert_eq!(failed_version(&plan.work).as_deref(), Some("1.2.0"));
        assert!(!plan.work.join(PENDING).exists());
        assert_eq!(news_of_failure(&plan.work), Some(Setback { version: "1.2.0".into(), kept: None, short: None, stuck: false }));
        assert_eq!(news_of_failure(&plan.work), None);
    }
}

#[test]
fn a_second_helper_cannot_replace_files_or_replay_a_finished_plan() {
    let (_folder, plan, machine) = updating(true, Seen::Healthy);
    let watching = std::fs::File::create(plan.work.join("watching.lock")).unwrap();
    watching.lock().unwrap();
    assert!(keep_previous(&plan).is_err());
    assert!(cancel_handoff(&plan).is_err());
    assert_eq!(finish(&plan, &machine), Outcome::Skipped);
    assert_eq!(held(&plan), ["old", "old"]);
    assert_eq!(pending(&plan.work).as_ref(), Some(&plan));
    assert_eq!(machine.waited.get(), 0);
    drop(watching);
    assert!(keep_previous(&plan).is_err());
    assert_eq!(finish(&plan, &machine), Outcome::Updated);
    assert_eq!(finish(&plan, &machine), Outcome::Skipped);
    assert_eq!(machine.started.borrow().len(), 1);
}

#[test]
fn a_new_version_that_says_it_is_well_stays_and_one_that_is_slow_is_left_running() {
    let (_folder, plan, machine) = updating(true, Seen::Healthy);
    assert_eq!(finish(&plan, &machine), Outcome::Updated);
    assert_eq!(held(&plan), ["new", "new"]);
    assert!(failed_version(&plan.work).is_none() && !plan.work.join(PENDING).exists());
    let (_folder, plan, machine) = updating(true, Seen::Still);
    assert_eq!(finish(&plan, &machine), Outcome::NotConfirmed);
    assert_eq!(held(&plan), ["new", "new"]);
    assert!(plan.work.join(PENDING).exists());
}

#[test]
fn nothing_is_installed_while_the_old_one_runs_or_without_a_copy_of_it() {
    let (folder, plan, machine) = updating(true, Seen::Healthy);
    assert_eq!(finish(&plan, &Machine { quits: false, ..machine }), Outcome::StillRunning);
    assert_eq!(held(&plan), ["old", "old"]);
    let inside = Plan { work: plan.install.join("update"), ..plan.clone() };
    assert!(keep_previous(&inside).is_err());
    let empty = Plan { work: folder.path().join("never"), ..plan };
    assert!(restore(&empty).is_err());
}

fn put(at: PathBuf, text: &str) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn read(at: PathBuf) -> Option<String> {
    std::fs::read_to_string(at).ok()
}

#[cfg(not(target_os = "macos"))]
struct Adds<'a>(&'a Machine);

#[cfg(not(target_os = "macos"))]
impl Runs for Adds<'_> {
    fn gone(&self, process: u32, wait: Duration) -> bool {
        self.0.gone(process, wait)
    }

    fn install(&self, plan: &Plan) -> io::Result<bool> {
        put(plan.install.join("bundled").join("more").join("b"), "added");
        put(plan.install.join(INSTALLED), "bundled/a\nbundled/more/b\n");
        self.0.install(plan)
    }

    fn start(&self, program: &Path) -> io::Result<Box<dyn Start>> {
        self.0.start(program)
    }

    fn pause(&self, _: Duration) {}
}

#[cfg(not(target_os = "macos"))]
#[test]
fn going_back_touches_only_what_was_installed() {
    let (_folder, plan, machine) = updating(true, Seen::Gone);
    let theirs = [
        plan.install.join("notes.txt"),
        plan.install.join("photos").join("one.jpg"),
        plan.install.join("bundled").join("mine"),
    ];
    for file in &theirs {
        put(file.clone(), "theirs");
    }
    put(plan.install.join(INSTALLED), "bundled/a\n../escaped\n");
    cancel_handoff(&plan).unwrap();
    keep_previous(&plan).unwrap();
    let kept = plan.work.join(PREVIOUS);
    assert!(!kept.join("notes.txt").exists() && !kept.join("photos").exists() && !kept.join("bundled").join("mine").exists());
    assert_eq!(finish(&plan, &Adds(&machine)), Outcome::DidNotStart { restored: true });
    assert_eq!(held(&plan), ["old", "old"]);
    assert!(!plan.install.join("bundled").join("more").exists(), "what the new version added goes");
    for file in theirs {
        assert_eq!(read(file.clone()).as_deref(), Some("theirs"), "{file:?}");
    }
}

#[test]
fn an_old_version_that_is_slow_to_close_is_opened_again() {
    let (_folder, plan, machine) = updating(true, Seen::Healthy);
    let machine = Machine { quits: false, quits_late: true, ..machine };
    assert_eq!(finish(&plan, &machine), Outcome::StillRunning);
    assert_eq!(held(&plan), ["old", "old"]);
    assert_eq!(machine.started.borrow().len(), 1);
}

#[test]
fn a_new_version_that_never_confirms_is_given_up_after_two_starts() {
    let (_folder, plan, _machine) = updating(true, Seen::Still);
    let start = |version: &str| resume(&plan.work, version, &plan.install, 1, 7);
    assert!(waits_to_be_confirmed(&plan.work, "1.2.0"));
    assert_eq!(resume(&plan.work, "1.2.0", Path::new("elsewhere"), 1, 7), Resume::Open);
    assert_eq!([start("1.2.0"), start("1.2.0")], [Resume::Open, Resume::Open]);
    let Resume::HandBack(told) = start("1.2.0") else { panic!("the third start goes back") };
    assert_eq!((told.give_up, told.waits_for), (true, 7));
    let machine = Machine { install: plan.install.clone(), installs: true, seen: Seen::Healthy, quits: true, quits_late: false, waited: Cell::default(), started: RefCell::default() };
    assert_eq!(finish(&told, &machine), Outcome::DidNotStart { restored: true });
    assert!(!plan.work.join(PENDING).exists());
}

#[test]
fn a_confirmed_version_is_no_longer_on_trial() {
    let (_folder, plan, _machine) = updating(true, Seen::Still);
    confirm(&plan.work, "1.2.0").unwrap();
    assert!(!waits_to_be_confirmed(&plan.work, "1.2.0") && !plan.work.join(PENDING).exists());
    assert_eq!(resume(&plan.work, "1.2.0", &plan.install, 1, 7), Resume::Open);
}

#[test]
fn an_update_cut_off_before_the_end_is_put_right_at_the_next_start() {
    let (_folder, plan, _machine) = updating(true, Seen::Still);
    put(plan.install.join("bundled").join("a"), "half");
    assert_eq!(resume(&plan.work, "1.1.0", &plan.install, 1, 7), Resume::Open);
    let left_alone = cfg!(target_os = "macos");
    assert_eq!(held(&plan), ["old", if left_alone { "half" } else { "old" }], "on a Mac the whole app trades places at once");
    assert!(!plan.work.join(PENDING).exists() && failed_version(&plan.work).is_none());
}

#[test]
fn a_blocked_rollback_stops_before_data_and_retries_before_the_next_launch() {
    let (folder, plan, machine) = updating(true, Seen::Gone);
    let note = changed_data(folder.path(), &plan);
    let previous = plan.work.join(PREVIOUS);
    put(previous.join("z"), "old");
    let blocked = plan.install.join("z");
    std::fs::create_dir(&blocked).unwrap();
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: false });
    assert_eq!(machine.started.borrow().len(), 1);
    assert_eq!(read(plan.install.join("fuyu.exe")).as_deref(), Some("new"));
    assert_eq!(read(previous.join("fuyu.exe")).as_deref(), Some("old"));
    assert!(!folder.path().join("backups/wanted.json").exists());
    assert_eq!(copies_of_newer_data(&plan), 0);
    assert!(pending(&plan.work).unwrap().give_up);
    confirm(&plan.work, &plan.to).unwrap();
    assert!(!plan.work.join(HEALTHY).exists());
    std::fs::remove_dir(blocked).unwrap();
    let Resume::HandBack(retry) = resume(&plan.work, &plan.to, &plan.install, 2, 7) else { panic!("the rollback was lost") };
    assert_eq!(finish(&retry, &machine), Outcome::DidNotStart { restored: true });
    assert_eq!(held(&plan), ["old", "old"]);
    assert_eq!(machine.started.borrow().len(), 2);
    assert!(!plan.work.join(PENDING).exists());
    Backups::new(folder.path(), &|_| Ok(u64::MAX)).before_opening(&plan.from).unwrap();
    assert_eq!(read(note).as_deref(), Some("before"));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn an_interrupted_update_cannot_open_the_old_version_with_missing_files() {
    let (folder, plan, _machine) = updating(true, Seen::Still);
    changed_data(folder.path(), &plan);
    let program = plan.work.join(PREVIOUS).join(&plan.program);
    std::fs::remove_file(&program).unwrap();
    assert_eq!(resume(&plan.work, &plan.from, &plan.install, 1, 7), Resume::Stop);
    assert_eq!(pending(&plan.work).as_ref(), Some(&plan));
    assert!(!folder.path().join("backups/wanted.json").exists());
    put(program, "old");
    assert_eq!(resume(&plan.work, &plan.from, &plan.install, 1, 7), Resume::Open);
    assert!(folder.path().join("backups/wanted.json").is_file());
}

#[test]
fn data_goes_back_only_when_its_form_changed() {
    for (form, goes_back) in [(1, false), (2, true)] {
        let (folder, plan, machine) = updating(true, Seen::Gone);
        let note = folder.path().join("engine").join("settings.json");
        put(note.clone(), "before");
        let backups = Backups::new(folder.path(), &|_| Ok(u64::MAX));
        backups.make("1.2.0", Reason::Update, None).unwrap();
        put(note.clone(), "after");
        put(plan.work.join("format"), &form.to_string());
        assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
        let opening = backups.before_opening("1.1.0").unwrap();
        if let Some(result) = &opening.restored {
            record_restore(&plan.work, result);
        }
        let aside = news_of_failure(&plan.work).unwrap().kept;
        assert_eq!(aside.is_some(), goes_back);
        assert_eq!(aside.and_then(|aside| read(aside.join("engine").join("settings.json"))), goes_back.then(|| "after".into()));
        assert_eq!(read(note).as_deref(), Some(if goes_back { "before" } else { "after" }));
    }
}

#[test]
fn a_version_that_changes_the_data_does_not_run_without_a_backup() {
    let full = |_: &Path| Ok(0);
    let (folder, plan, machine) = updating(true, Seen::Gone);
    let note = folder.path().join("engine").join("settings.json");
    put(note.clone(), "before");
    assert!(safe_to_change(&plan.work, "1.2.0", 1, &full).is_ok(), "the form is the same");
    assert!(matches!(safe_to_change(&plan.work, "1.2.0", 2, &full), Err(Trouble::NoRoom { .. })));
    put(plan.work.join("format"), "2");
    let watching = std::fs::File::create(plan.work.join("watching.lock")).unwrap();
    watching.lock().unwrap();
    assert_eq!(turn_back(&plan.work, 5, 7), TurnBack::Watched);
    drop(watching);
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
    assert_eq!(held(&plan), ["old", "old"]);
    assert_eq!(read(note).as_deref(), Some("before"));
    assert_eq!(machine.started.borrow().len(), 2);
    assert_eq!(news_of_failure(&plan.work), Some(Setback { version: "1.2.0".into(), kept: None, short: Some(5), stuck: false }));
}

#[test]
fn a_version_nobody_watches_hands_itself_back_when_it_cannot_back_up() {
    let (folder, plan, _machine) = updating(true, Seen::Still);
    put(folder.path().join("engine").join("settings.json"), "before");
    let TurnBack::HandBack(told) = turn_back(&plan.work, 1, 7) else { panic!("nobody is watching") };
    assert_eq!((told.give_up, told.waits_for), (true, 7));
}

#[test]
fn a_version_that_cannot_even_hand_itself_back_knows_that_nobody_will_speak_for_it() {
    let (_folder, plan, _machine) = updating(true, Seen::Still);
    std::fs::remove_file(plan.work.join(PENDING)).unwrap();
    assert_eq!(turn_back(&plan.work, 1, 7), TurnBack::Alone);
}

#[cfg(windows)]
#[test]
fn a_disk_that_takes_no_note_leaves_the_new_version_alone_too() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_folder, plan, _machine) = updating(true, Seen::Still);
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(plan.work.join(PENDING)).unwrap();
    assert_eq!(turn_back(&plan.work, 1, 7), TurnBack::Alone);
    drop(held);
}

fn copies_of_newer_data(plan: &Plan) -> usize {
    let names = std::fs::read_dir(&plan.work).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name.contains("data")).count()
}

#[cfg(windows)]
#[test]
fn a_copy_of_the_newer_data_that_stops_halfway_does_not_stay() {
    use std::os::windows::fs::OpenOptionsExt;
    let (folder, plan, machine) = updating(true, Seen::Gone);
    let note = changed_data(folder.path(), &plan);
    put(note.with_file_name("timers.json"), "held");
    put(plan.work.join("half-copied-data").join("old"), "from a copy that was cut off");
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(note.with_file_name("timers.json")).unwrap();
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
    assert!(news_of_failure(&plan.work).unwrap().stuck);
    assert_eq!(copies_of_newer_data(&plan), 0);
    assert_eq!(read(note).as_deref(), Some("after"));
    drop(held);
}

#[test]
fn a_listed_backup_with_missing_or_changed_content_cannot_allow_a_format_change() {
    let (folder, plan, _machine) = updating(true, Seen::Still);
    put(folder.path().join("engine/settings.json"), "before");
    let backups = Backups::new(folder.path(), &|_| Ok(u64::MAX));
    backups.make(&plan.to, Reason::Update, None).unwrap();
    let sum = crate::backup::files::sum_of(b"before");
    let content = folder.path().join("backups/contents").join(&sum[..2]).join(&sum);
    std::fs::remove_file(&content).unwrap();
    let safe = || safe_to_change(&plan.work, &plan.to, 2, &|_| Ok(0));
    assert_eq!(backups.list().len(), 1);
    assert!(matches!(safe(), Err(Trouble::Damaged(_))));
    std::fs::write(content, "broken").unwrap();
    assert!(matches!(safe(), Err(Trouble::Damaged(_))));
}

#[test]
fn a_backup_that_is_there_or_can_be_made_lets_the_new_form_in() {
    let roomy = |_: &Path| Ok(u64::MAX);
    let (folder, plan, _machine) = updating(true, Seen::Still);
    put(folder.path().join("engine").join("settings.json"), "before");
    assert!(safe_to_change(&plan.work, "1.2.0", 2, &roomy).is_ok());
    assert!(safe_to_change(&plan.work, "1.2.0", 2, &|_| Ok(0)).is_ok(), "it was made already");
}

fn changed_data(folder: &Path, plan: &Plan) -> PathBuf {
    let note = folder.join("engine").join("settings.json");
    put(note.clone(), "before");
    Backups::new(folder, &|_| Ok(u64::MAX)).make("1.2.0", Reason::Update, None).unwrap();
    put(note.clone(), "after");
    put(plan.work.join("format"), "2");
    note
}

#[test]
fn data_is_asked_back_once_even_when_the_update_stays_on_the_books() {
    let (folder, plan, _machine) = updating(true, Seen::Still);
    let note = changed_data(folder.path(), &plan);
    let pending = std::fs::read(plan.work.join(PENDING)).unwrap();
    assert_eq!(resume(&plan.work, "1.1.0", &plan.install, 1, 7), Resume::Open);
    let backups = Backups::new(folder.path(), &|_| Ok(u64::MAX));
    backups.before_opening("1.1.0").unwrap();
    assert_eq!(read(note.clone()).as_deref(), Some("before"));
    put(note.clone(), "what was done since");
    put(plan.work.join("format"), "2");
    std::fs::write(plan.work.join(PENDING), pending).unwrap();
    assert_eq!(resume(&plan.work, "1.1.0", &plan.install, 1, 7), Resume::Open);
    backups.before_opening("1.1.0").unwrap();
    assert_eq!(read(note).as_deref(), Some("what was done since"));
}

#[test]
fn a_restore_request_that_runs_out_of_space_is_not_announced_as_completed() {
    let (folder, plan, machine) = updating(true, Seen::Gone);
    let note = changed_data(folder.path(), &plan);
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
    let opening = Backups::new(folder.path(), &|_| Ok(0)).before_opening(&plan.from).unwrap();
    let result = opening.restored.unwrap();
    assert!(matches!(result, Err(Trouble::NoRoom { .. })));
    record_restore(&plan.work, &result);
    let setback = news_of_failure(&plan.work).unwrap();
    assert!(setback.stuck && setback.kept.is_none());
    assert_eq!(read(note).as_deref(), Some("after"));
}

#[test]
fn only_the_requested_backup_can_confirm_a_rollback() {
    let (folder, plan, machine) = updating(true, Seen::Gone);
    changed_data(folder.path(), &plan);
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
    record_restore(&plan.work, &Ok("another backup".into()));
    assert!(news_of_failure(&plan.work).unwrap().kept.is_none());
    put(plan.work.join("failed.json"), r#"{"version":"1.2.0","kept":"aside"}"#);
    assert!(news_of_failure(&plan.work).unwrap().kept.is_none());
}

#[test]
fn data_that_cannot_be_put_back_is_said() {
    let (folder, plan, machine) = updating(true, Seen::Gone);
    let note = changed_data(folder.path(), &plan);
    std::fs::create_dir_all(folder.path().join("backups").join("wanted.json")).unwrap();
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
    let setback = news_of_failure(&plan.work).unwrap();
    assert!(setback.stuck && setback.kept.is_none());
    assert_eq!(copies_of_newer_data(&plan), 1, "nobody can tell whether the restore still happens");
    assert_eq!(read(note).as_deref(), Some("after"));
}

#[test]
fn a_restore_that_was_called_off_needs_no_copy_of_the_newer_data() {
    let (folder, plan, machine) = updating(true, Seen::Gone);
    let note = changed_data(folder.path(), &plan);
    std::fs::create_dir_all(plan.work.join("put-back")).unwrap();
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
    assert!(news_of_failure(&plan.work).unwrap().stuck);
    assert!(!folder.path().join("backups").join("wanted.json").exists());
    assert_eq!(copies_of_newer_data(&plan), 0);
    assert_eq!(read(note).as_deref(), Some("after"));
}

#[cfg(windows)]
#[test]
fn a_file_that_is_held_keeps_the_program_in_place_until_the_last_step() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_folder, plan, _machine) = updating(true, Seen::Healthy);
    let (held_one, other) = (plan.install.join("bundled").join("a"), plan.install.join("fuyu.exe"));
    std::fs::write(&other, "new").unwrap();
    std::fs::write(&held_one, "new").unwrap();
    let open = std::fs::OpenOptions::new().read(true).share_mode(1).open(&held_one).unwrap();
    assert!(restore(&plan).is_err());
    assert_eq!(held(&plan), ["new", "new"]);
    drop(open);
    assert!(restore(&plan).is_ok());
    let unchanged = std::fs::OpenOptions::new().read(true).share_mode(1).open(&other).unwrap();
    assert!(restore(&plan).is_ok(), "what is the same already is left as it is");
    assert_eq!(held(&plan), ["old", "old"]);
    drop(unchanged);
}

#[test]
fn a_version_that_ended_is_judged_by_what_it_left_and_not_by_how_it_ended() {
    let folder = tempfile::tempdir().unwrap();
    let healthy = folder.path().join(HEALTHY);
    assert_eq!(Seen::once_ended(&healthy), Seen::Gone);
    std::fs::write(folder.path().join(CLOSED), "").unwrap();
    assert_eq!(Seen::once_ended(&healthy), Seen::Still);
    std::fs::write(&healthy, "").unwrap();
    assert_eq!(Seen::once_ended(&healthy), Seen::Healthy);
}

#[test]
fn the_final_checkpoint_restores_data_even_when_the_format_did_not_change() {
    let (folder, plan, machine) = updating(true, Seen::Gone);
    let note = folder.path().join("engine/settings.json");
    put(note.clone(), "before");
    put(plan.installer.clone(), "installer");
    assert!(matches!(preflight(&plan, &|_| Ok(0)), Err(Trouble::NoRoom { .. })));
    assert!(preflight(&plan, &|_| Ok(u64::MAX)).is_ok());
    checkpoint(&plan, &|_| Ok(u64::MAX)).unwrap();
    put(note.clone(), "trial");
    put(plan.work.join("format"), "1");
    let backups = Backups::new(folder.path(), &|_| Ok(u64::MAX));
    backups.make(&plan.to, Reason::Update, None).unwrap();
    assert_eq!(finish(&plan, &machine), Outcome::DidNotStart { restored: true });
    assert!(backups.before_opening(&plan.from).unwrap().restored.unwrap().is_ok());
    assert_eq!(read(note).as_deref(), Some("before"));
}

#[test]
fn a_pending_restore_precedes_an_update_and_a_cancelled_restore_allows_retry() {
    let (folder, plan, _) = updating(true, Seen::Gone);
    put(plan.installer.clone(), "installer");
    let space = |_: &Path| Ok(u64::MAX);
    let backups = Backups::new(folder.path(), &space);
    let name = backups.make(&plan.from, Reason::Asked, None).unwrap();
    backups.ask_restore(&name).unwrap();
    assert!(matches!(preflight(&plan, &space), Err(Trouble::Refused(_))));
    assert!(matches!(checkpoint(&plan, &space), Err(Trouble::Refused(_))));
    backups.cancel_restore().unwrap();
    assert!(preflight(&plan, &space).is_ok());
}

#[test]
fn an_update_list_can_require_companion_versions_without_changing_old_lists() {
    let mut doc: serde_json::Value = serde_json::from_str(&list("1.2.0", URL)).unwrap();
    assert!(manifest::offer(&doc.to_string(), &PLATFORMS).unwrap().companions.is_empty());
    doc["companions"] = serde_json::json!({"@example/one":"1.4.0"});
    assert_eq!(manifest::offer(&doc.to_string(), &PLATFORMS).unwrap().companions["@example/one"], version("1.4.0"));
    doc["companions"] = serde_json::json!({"@example/one":"bad"});
    assert!(manifest::offer(&doc.to_string(), &PLATFORMS).is_err());
}

#[test]
fn a_beta_user_receives_a_newer_stable_release_when_the_beta_list_stays_behind() {
    let mut web = Web::default();
    web.lists.insert("beta", list("1.2.0-beta.2", URL));
    web.lists.insert("stable", list("1.2.0", URL));
    let endpoints = Endpoints { stable: vec!["stable".into()], beta: vec!["beta".into()], mirrors: Vec::new() };
    let found = check(&web, &endpoints, Channel::Beta, &version("1.2.0-beta.2"), &PLATFORMS).unwrap();
    assert_eq!(found.map(|offer| offer.version), Some(version("1.2.0")));
}

#[test]
fn preflight_reserves_room_for_checkpoint_rollback_copy_and_restore_staging() {
    let (folder, plan, _) = updating(true, Seen::Gone);
    put(folder.path().join("engine/settings.json"), &"x".repeat(1024));
    put(plan.installer.clone(), "installer");
    let old_size = super::kept::bytes(&plan).unwrap();
    let installer = std::fs::metadata(&plan.installer).unwrap().len();
    let install = old_size.max(installer);
    let base = old_size + install + crate::backup::store::SPARE;
    assert!(matches!(preflight(&plan, &|_| Ok(base + 1024 * 2)), Err(Trouble::NoRoom { .. })));
    assert!(preflight(&plan, &|_| Ok(base + 1024 * 4)).is_ok());
    checkpoint(&plan, &|_| Ok(base + 1024 * 4)).unwrap();
    assert!(preflight(&plan, &|_| Ok(base + 1024 * 3)).is_ok());
}

#[test]
fn an_interrupted_install_with_a_checkpoint_does_not_roll_back_data_or_blacklist_the_version() {
    let (folder, plan, _) = updating(true, Seen::Still);
    let note = folder.path().join("engine/settings.json");
    put(note.clone(), "before");
    put(plan.installer.clone(), "installer");
    checkpoint(&plan, &|_| Ok(u64::MAX)).unwrap();
    put(note.clone(), "still-old-version");
    assert_eq!(resume(&plan.work, "1.1.0", &plan.install, 1, 7), Resume::Open);
    assert!(failed_version(&plan.work).is_none());
    assert_eq!(copies_of_newer_data(&plan), 0);
    assert!(!folder.path().join("backups/wanted.json").exists());
    assert!(!plan.work.join(CHECKPOINT).exists());
    assert_eq!(read(note).as_deref(), Some("still-old-version"));
}
