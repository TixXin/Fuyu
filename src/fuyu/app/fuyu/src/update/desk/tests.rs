use std::path::Path;

use app_market::update::{Channel, Endpoints};
use futures::{StreamExt, executor::block_on};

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
    cannot_hand_over: bool,
    blocked: Mutex<Option<String>>,
    offline: bool,
    confirmed: Mutex<usize>,
    said: Mutex<Vec<Said>>,
    handed: Mutex<Vec<Plan>>,
    browsed: Mutex<Vec<String>>,
}

impl Outside for Arc<Seen> {
    fn ready(&self) -> bool {
        true
    }

    fn confirmed(&self) {
        *self.confirmed.lock().unwrap() += 1;
    }

    fn prepare(&self, _: &Offer, _: &Plan) -> Result<Option<crate::update::guard::Held>, String> {
        match self.blocked.lock().unwrap().clone() {
            Some(reason) => Err(reason),
            None => Ok(None),
        }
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
        if self.cannot_hand_over {
            return Err(io::Error::other("no helper"));
        }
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

fn pending_update(setup: &Setup, installer: PathBuf) -> Plan {
    let plan = Plan {
        from: "0.0.1".into(),
        to: VERSION.into(),
        install: setup.install.clone(),
        program: setup.program.clone(),
        installer,
        work: setup.work.clone(),
        waits_for: 1,
        made_ms: 0,
        format: DATA_FORMAT,
        give_up: false,
    };
    keep_previous(&plan).unwrap();
    plan
}

#[test]
fn elapsed_time_without_a_working_engine_and_ui_never_confirms_an_update() {
    let folder = tempfile::tempdir().unwrap();
    let setup = desk(folder.path(), false, &Arc::new(Seen::default())).setup;
    let plan = pending_update(&setup, folder.path().join("setup.exe"));
    for (engine_ready, ui_ready) in [(false, true), (true, false), (true, true)] {
        let (ready, started) = mpsc::channel();
        if engine_ready {
            ready.send(()).unwrap();
        }
        drop(ready);
        let (events, mut inbox) = futures::channel::mpsc::unbounded();
        let sandbox = crate::sandbox(crate::revival::Mood::Usual, true).unwrap();
        let outside = crate::update::InApp { engine: Default::default(), started, events, sandbox };
        let desk = Desk { setup: setup.clone(), outside, shown: Arc::default(), failures: 0 };
        let finished = std::thread::spawn(move || desk.settle());
        match block_on(inbox.next()) {
            Some(crate::app::Event::UpdateProbe(reply)) if engine_ready => {
                if ui_ready {
                    reply.send(()).unwrap();
                }
            }
            None if !engine_ready => {}
            _ => panic!("the UI should only be asked after the engine starts"),
        }
        let confirmed = engine_ready && ui_ready;
        assert_eq!(finished.join().unwrap(), confirmed);
        assert_eq!(plan.work.join(app_market::update::HEALTHY).is_file(), confirmed);
        assert_eq!(app_market::update::pending(&plan.work).is_none(), confirmed);
    }
}

#[test]
fn queued_checks_cannot_install_or_browse_and_a_stale_version_is_ignored() {
    for portable in [false, true] {
        let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
        let mut desk = desk(folder.path(), portable, &seen);
        let (asks, asked) = mpsc::channel();
        let updates = Updates { asks, shown: Arc::clone(&desk.shown), work: desk.setup.work.clone() };
        updates.pick(None);
        updates.pick(None);
        for _ in 0..2 {
            assert_eq!(desk.picked(asked.try_recv().unwrap()), None);
        }
        assert_eq!(updates.waiting().as_deref(), Some("1.2.0"));
        updates.pick(None);
        updates.pick(Some("1.1.0".into()));
        assert!(asked.try_recv().is_err());
        updates.pick(Some("1.2.0".into()));
        let queued = asked.try_recv().unwrap();
        if portable {
            desk.set(State::Portable("1.3.0".into()));
        } else {
            let State::Ready(mut offer, file) = desk.state() else { panic!("not downloaded") };
            offer.version = Version::new(1, 3, 0);
            desk.set(State::Ready(offer, file));
        }
        assert_eq!(desk.picked(queued), None);
        assert_eq!(updates.waiting().as_deref(), Some("1.3.0"));
        assert!(seen.handed.lock().unwrap().is_empty());
        assert!(seen.browsed.lock().unwrap().is_empty());
        assert!(!updates.work.join("pending.json").exists());
    }
}

#[test]
fn the_crash_guard_is_restored_only_after_the_update_is_confirmed() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let desk = desk(folder.path(), false, &seen);
    let plan = pending_update(&desk.setup, folder.path().join("package"));
    let healthy = plan.work.join(app_market::update::HEALTHY);
    std::fs::create_dir(&healthy).unwrap();
    assert!(!desk.settle());
    assert_eq!(*seen.confirmed.lock().unwrap(), 0);
    std::fs::remove_dir(&healthy).unwrap();
    assert!(desk.settle());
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
    let (asks, asked) = mpsc::channel();
    let updates = Updates { asks, shown: Arc::clone(&desk.shown), work: desk.setup.work.clone() };
    updates.pick(Some("1.2.0".into()));
    updates.pick(Some("1.2.0".into()));
    for _ in 0..2 {
        assert_eq!(desk.picked(asked.try_recv().unwrap()), None);
    }
    assert_eq!(updates.news().stage, Stage::Installing("1.2.0".into()));
    assert_eq!(updates.waiting(), None);
    assert_eq!(seen.handed.lock().unwrap().len(), 1);
    assert_eq!(said(&seen), [Said::Leaving]);
    let plan = seen.handed.lock().unwrap()[0].clone();
    assert_eq!((plan.to.as_str(), plan.program.as_str(), plan.waits_for), ("1.2.0", "fuyu.exe", std::process::id()));
    assert!(plan.work.join("previous").join("fuyu.exe").is_file() && plan.work.join("pending.json").is_file());
}

#[test]
fn a_failed_handoff_leaves_the_verified_version_available_to_try_again() {
    let folder = tempfile::tempdir().unwrap();
    let seen = Arc::new(Seen { cannot_hand_over: true, ..Seen::default() });
    let mut desk = desk(folder.path(), false, &seen);
    desk.look(false);
    let downloaded = desk.state();
    assert_eq!(desk.picked(Ask::Install("1.2.0".into())), None);
    assert_eq!(desk.state(), downloaded);
    assert!(!desk.setup.work.join("pending.json").exists());
    assert_eq!(said(&seen), [Said::Ready("1.2.0".into()), Said::NotStarted]);
}

#[test]
fn a_package_changed_after_it_was_downloaded_is_not_run() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let mut desk = desk(folder.path(), false, &seen);
    desk.look(false);
    let State::Ready(_, installer) = desk.state() else { panic!("not downloaded") };
    std::fs::write(installer, "something else").unwrap();
    said(&seen);
    assert_eq!(desk.picked(Ask::Install("1.2.0".into())), None);
    assert_eq!((said(&seen), desk.state()), (vec![Said::NotStarted], State::Idle));
    assert!(seen.handed.lock().unwrap().is_empty());
}

#[test]
fn a_portable_copy_is_only_told_where_to_get_it() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let mut desk = desk(folder.path(), true, &seen);
    desk.look(false);
    assert_eq!(desk.picked(Ask::Browse("1.2.0".into())), None);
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
    assert_eq!(desk.picked(Ask::Check), None);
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
    assert_eq!(desk.picked(Ask::Check), None);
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

#[test]
fn a_deferred_update_is_rechecked_and_reuses_the_verified_download() {
    let (folder, seen) = (tempfile::tempdir().unwrap(), Arc::new(Seen::default()));
    let mut desk = desk(folder.path(), false, &seen);
    desk.look(false);
    let before = desk.state();
    for reason in ["one package is missing", "busy", "disk full"] {
        *seen.blocked.lock().unwrap() = Some(reason.to_owned());
        desk.picked(Ask::Install("1.2.0".into()));
        assert_eq!(desk.state(), before);
        assert_eq!(lock(&desk.shown).last, Last::NotStarted(reason.into()));
        assert!(seen.handed.lock().unwrap().is_empty());
        assert!(!desk.setup.work.join("pending.json").exists());
    }
    *seen.blocked.lock().unwrap() = None;
    desk.picked(Ask::Install("1.2.0".into()));
    assert_eq!(seen.handed.lock().unwrap().len(), 1);
}
