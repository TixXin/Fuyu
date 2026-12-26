use std::path::Path;

use app_market::update::{Channel, Endpoints};

use super::*;

const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDIyREEwNDQwMzcwNjEzNTMKUldSVEV3WTNRQVRhSXFKYUtsVHNLRTFBaGVtZnBsa3hBLzdrTFh6bnBnVHk5ZDFtdm1ENERNUkgK";
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSVEV3WTNRQVRhSW5DdWptODRIWTB1NXlrcytVYmZTbUtzY2tGSzdaaUY1aklDNnhNcXFFZjgxd3NRbm1mTnVPSWtQLzIyV3kzaGRtVnpYSmk0bzh3QjdBcUEyclJEc3dBPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MjU1Nzg2CWZpbGU6cGtnXzEuMi4wLmV4ZQl2ZXJzaW9uOjEuMi4wCjdJckhhOVNnSWxhY2FydTlycm03V3ZFcGlHVUxjRld0Y2VqTzFtcEE1c2pnMG9aVGVDUXRIR1pob0FJc2Z3UFdZcnBHQ2lnZjRrY0s0dEVPMEtlWkN3PT0K";
const PACKAGE: &[u8] = b"new program 1.2.0\n";

struct Web;

impl Fetch for Web {
    fn text(&self, _: &str) -> Result<String, String> {
        let package = serde_json::json!({ "signature": SIGNATURE, "url": "http://127.0.0.1/pkg_1.2.0.exe" });
        Ok(serde_json::json!({ "version": "1.2.0", "platforms": { PLATFORMS[1]: package } }).to_string())
    }

    fn file(&self, _: &str, into: &Path, _: u64, _: u64) -> Result<(), String> {
        std::fs::write(into, PACKAGE).map_err(|error| error.to_string())
    }
}

#[derive(Default)]
struct Seen {
    offline: bool,
    confirmed: Mutex<usize>,
    said: Mutex<Vec<Said>>,
    handed: Mutex<Vec<Plan>>,
    browsed: Mutex<Vec<String>>,
}

impl Outside for Arc<Seen> {
    fn confirmed(&self) {
        *self.confirmed.lock().unwrap() += 1;
    }

    fn fetch(&self) -> Option<Box<dyn Fetch>> {
        (!self.offline).then(|| Box::new(Web) as Box<dyn Fetch>)
    }

    fn say(&self, said: Said) {
        if said != Said::Moved {
            self.said.lock().unwrap().push(said);
        }
    }

    fn hand_over(&self, plan: &Plan) -> io::Result<()> {
        self.handed.lock().unwrap().push(plan.clone());
        Ok(())
    }

    fn browse(&self, address: &str) -> io::Result<()> {
        self.browsed.lock().unwrap().push(address.into());
        Ok(())
    }
}

fn desk(folder: &Path, portable: bool, seen: &Arc<Seen>) -> Desk<Arc<Seen>> {
    std::fs::create_dir_all(folder.join("app")).unwrap();
    std::fs::write(folder.join("app").join("fuyu.exe"), "old").unwrap();
    let setup = Setup {
        endpoints: Endpoints { stable: vec!["list".into()], beta: Vec::new(), mirrors: Vec::new() },
        key: KEY.into(),
        channel: Channel::Stable,
        portable,
        install: folder.join("app"),
        program: "fuyu.exe".into(),
        work: folder.join("work"),
        first: Duration::ZERO,
        settled: Duration::ZERO,
    };
    Desk { setup, outside: Arc::clone(seen), shown: Arc::default(), failures: 0 }
}

fn said(seen: &Seen) -> Vec<Said> {
    std::mem::take(&mut seen.said.lock().unwrap())
}

#[test]
fn the_crash_guard_is_restored_only_after_the_update_is_confirmed() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let desk = desk(folder.path(), false, &seen);
    let plan = Plan {
        from: "0.0.1".into(),
        to: VERSION.into(),
        install: desk.setup.install.clone(),
        program: desk.setup.program.clone(),
        installer: folder.path().join("package"),
        work: desk.setup.work.clone(),
        waits_for: 1,
        made_ms: 0,
        format: DATA_FORMAT,
        give_up: false,
    };
    keep_previous(&plan).unwrap();
    let healthy = plan.work.join(app_market::update::HEALTHY);
    std::fs::create_dir(&healthy).unwrap();
    desk.settle();
    assert_eq!(*seen.confirmed.lock().unwrap(), 0);
    std::fs::remove_dir(&healthy).unwrap();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&healthy).unwrap(), VERSION);
    assert_eq!(*seen.confirmed.lock().unwrap(), 1);
}

#[test]
fn a_new_version_is_downloaded_told_once_and_handed_over_when_picked() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let mut desk = desk(folder.path(), false, &seen);
    assert_eq!(desk.look(false), EVERY);
    assert_eq!(said(&seen), [Said::Ready("1.2.0".into())]);
    desk.look(false);
    assert_eq!(said(&seen), []);
    desk.picked();
    assert_eq!(said(&seen), [Said::Leaving]);
    let plan = seen.handed.lock().unwrap()[0].clone();
    assert_eq!((plan.to.as_str(), plan.program.as_str(), plan.waits_for), ("1.2.0", "fuyu.exe", std::process::id()));
    assert!(plan.work.join("previous").join("fuyu.exe").is_file() && plan.work.join("pending.json").is_file());
}

#[test]
fn a_package_changed_after_it_was_downloaded_is_not_run() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let mut desk = desk(folder.path(), false, &seen);
    desk.look(false);
    let State::Ready(_, installer) = desk.state() else { panic!("not downloaded") };
    std::fs::write(installer, "something else").unwrap();
    said(&seen);
    desk.picked();
    assert_eq!((said(&seen), desk.state()), (vec![Said::NotStarted], State::Idle));
    assert!(seen.handed.lock().unwrap().is_empty());
}

#[test]
fn a_portable_copy_is_only_told_where_to_get_it() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let mut desk = desk(folder.path(), true, &seen);
    desk.look(false);
    desk.picked();
    assert_eq!(said(&seen), [Said::Portable("1.2.0".into())]);
    assert_eq!(*seen.browsed.lock().unwrap(), ["https://github.com/TixXin/fuyu/releases/tag/v1.2.0"]);
    assert!(!folder.path().join("work").join("download").exists());
}

#[test]
fn a_version_that_did_not_work_is_not_fetched_again_by_itself() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let mut desk = desk(folder.path(), false, &seen);
    std::fs::create_dir_all(folder.path().join("work")).unwrap();
    std::fs::write(folder.path().join("work").join("failed.json"), r#"{"version":"1.2.0","told":true}"#).unwrap();
    desk.look(false);
    assert_eq!((said(&seen), desk.state()), (Vec::new(), State::Idle));
    desk.picked();
    assert_eq!(said(&seen), [Said::Ready("1.2.0".into())]);
    let State::Ready(_, installer) = desk.state() else { panic!("not downloaded") };
    std::fs::write(&installer, "not read again").unwrap();
    desk.look(false);
    assert!(matches!(desk.state(), State::Ready(..)), "what was picked by hand stays");
    assert_eq!(std::fs::read_to_string(installer).unwrap(), "not read again");
}

#[test]
fn trouble_is_only_told_when_asked_and_tried_again_later_and_later() {
    let folder = tempfile::tempdir().unwrap();
    let seen = Arc::new(Seen { offline: true, ..Seen::default() });
    let mut desk = desk(folder.path(), false, &seen);
    assert_eq!([desk.look(false), desk.look(false), desk.look(false), desk.look(false)], [AGAIN[0], AGAIN[1], AGAIN[2], EVERY]);
    assert_eq!(said(&seen), []);
    desk.picked();
    assert_eq!(said(&seen), [Said::NotChecked]);
}

#[test]
fn the_settings_page_is_told_how_the_last_look_ended() {
    let folder = tempfile::tempdir().unwrap();
    let seen = Arc::new(Seen { offline: true, ..Seen::default() });
    let mut offline = desk(folder.path(), false, &seen);
    offline.look(false);
    assert_eq!(lock(&offline.shown).last, Last::NotChecked("the network is not up".into()));
    let mut online = desk(folder.path(), false, &Arc::new(Seen::default()));
    online.look(false);
    assert_eq!(lock(&online.shown).last, Last::Never);
    online.setup.endpoints.stable.clear();
    online.turn_to(Channel::Beta);
    assert_eq!(online.state(), State::Idle);
    assert!(matches!(lock(&online.shown).last, Last::NotChecked(_)));
}

#[test]
fn a_channel_that_is_picked_is_kept_and_only_a_newer_version_counts_as_undone() {
    let folder = tempfile::tempdir().unwrap();
    let (asks, asked) = mpsc::channel();
    let updates = Updates { asks, shown: Arc::default(), work: folder.path().join("work") };
    updates.take_betas(true).unwrap();
    assert!(updates.news().beta && matches!(asked.try_recv(), Ok(Ask::Channel(Channel::Beta))));
    assert_eq!(std::fs::read_to_string(updates.work.join(CHOSEN)).unwrap(), "beta");
    let failed = |version: &str| {
        let text = format!(r#"{{"version":"{version}","told":true,"installed":true}}"#);
        std::fs::write(updates.work.join("failed.json"), text).unwrap();
        updates.news().undone
    };
    assert_eq!(failed("999.0.0"), Some(Undone { version: "999.0.0".into(), installed: true }));
    assert_eq!(failed("0.0.1"), None);
}
