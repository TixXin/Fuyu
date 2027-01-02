use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Code, Error, Result,
    contract::Out,
    flow::{Flow, Heard, begin},
    poll::Poller,
};
use fuyu_system_desktop::permission::{
    ACCESSIBILITY, AUTOMATION, KEYCHAIN, MICROPHONE, NAMES, NOTIFICATIONS, PASTEBOARD,
    SCREEN_RECORDING, State,
};
use serde_json::{Value, json};

use super::{Grants, Pace, Permissions, WATCHED};

const MUSIC: &str = "com.apple.Music";

type Told = BTreeMap<(String, Option<String>), Option<State>>;

#[derive(Default)]
struct Scripted {
    told: Mutex<Told>,
    looks: AtomicUsize,
    targets: Mutex<Vec<Option<String>>>,
    opened: Mutex<Vec<String>>,
    refuses: AtomicBool,
}

impl Scripted {
    fn tell(&self, name: &str, target: Option<&str>, state: Option<State>) {
        let key = (name.to_owned(), target.map(str::to_owned));
        self.told.lock().unwrap().insert(key, state);
    }

    fn looks(&self) -> usize {
        self.looks.load(Ordering::SeqCst)
    }

    fn opened(&self) -> Vec<String> {
        self.opened.lock().unwrap().clone()
    }
}

impl Grants for Scripted {
    fn look(&self, name: &str, target: Option<&str>) -> Option<State> {
        self.looks.fetch_add(1, Ordering::SeqCst);
        self.targets.lock().unwrap().push(target.map(str::to_owned));
        let key = (name.to_owned(), target.map(str::to_owned));
        let told = self.told.lock().unwrap();
        told.get(&key).copied().unwrap_or(Some(State::Granted))
    }

    fn page(&self, name: &str) -> Option<&'static str> {
        let known = NAMES.into_iter().find(|known| *known == name)?;
        (known != KEYCHAIN).then_some(known)
    }

    fn open(&self, page: &str) -> Result<()> {
        if self.refuses.load(Ordering::SeqCst) {
            return Err(Error::failed("no"));
        }
        self.opened.lock().unwrap().push(page.to_owned());
        Ok(())
    }
}

fn pace(soon_ms: u64, usual_ms: u64, after_opening_ms: u64, once_in_ms: u64) -> Pace {
    Pace {
        soon: Duration::from_millis(soon_ms),
        usual: Duration::from_millis(usual_ms),
        after_opening: Duration::from_millis(after_opening_ms),
        once_in: Duration::from_millis(once_in_ms),
    }
}

fn made(pace: Pace) -> (Arc<Scripted>, Poller, Arc<Permissions>) {
    let scripted = Arc::new(Scripted::default());
    let poller = Poller::default();
    let permissions = Permissions::paced(scripted.clone(), poller.clone(), pace);
    (scripted, poller, Arc::new(permissions))
}

fn listen(permissions: &Arc<Permissions>) -> (Heard, Flow) {
    let heard = Heard::default();
    let out: Out<_> = heard.out();
    let mut flow = permissions.watch(out);
    assert!(begin(&mut flow).is_pending());
    (heard, flow)
}

fn wait_until(mut check: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if check() {
            return true;
        }
        thread::sleep(Duration::from_millis(2));
    }
    false
}

fn hears(heard: &Heard, expected: Value) {
    let mut all = Vec::new();
    assert!(
        wait_until(|| {
            all.extend(heard.take());
            !all.is_empty()
        }),
        "nothing was told"
    );
    assert_eq!(all, [expected]);
}

#[test]
fn a_state_is_only_looked_at_and_only_automation_has_a_target() {
    let (scripted, _, permissions) = made(Pace::default());
    scripted.tell(SCREEN_RECORDING, None, Some(State::Missing));
    scripted.tell(AUTOMATION, Some(MUSIC), Some(State::Missing));
    let state = |name, target| permissions.state(name, target);
    assert_eq!(state(SCREEN_RECORDING, Some("x")), Ok(State::Missing));
    assert_eq!(
        state(AUTOMATION, Some(" com.apple.Music ")),
        Ok(State::Missing)
    );
    assert_eq!(state(AUTOMATION, Some("  ")), Ok(State::Granted));
    assert_eq!(
        *scripted.targets.lock().unwrap(),
        [None, Some(MUSIC.to_owned()), None]
    );
    assert!(scripted.opened().is_empty());
    let code = |name, target| state(name, target).map_err(|error| error.code);
    assert_eq!(code("camera", None), Err(Code::Invalid));
    let long = "a".repeat(2_000);
    assert_eq!(code(AUTOMATION, Some(&long)), Err(Code::Invalid));
}

#[test]
fn the_same_page_is_opened_only_once_in_a_while() {
    let (scripted, _, permissions) = made(pace(5, 5, 5, 200));
    let open = |name| permissions.open_settings(name).map_err(|error| error.code);
    assert_eq!(open(ACCESSIBILITY), Ok(()));
    assert_eq!(open(ACCESSIBILITY), Ok(()));
    assert_eq!(open(SCREEN_RECORDING), Ok(()));
    assert_eq!(scripted.opened(), [ACCESSIBILITY, SCREEN_RECORDING]);
    thread::sleep(Duration::from_millis(250));
    assert_eq!(open(ACCESSIBILITY), Ok(()));
    assert_eq!(scripted.opened().len(), 3);
    assert_eq!(open(KEYCHAIN), Err(Code::Unsupported));
    assert_eq!(open("camera"), Err(Code::Invalid));
    scripted.refuses.store(true, Ordering::SeqCst);
    assert_eq!(open(NOTIFICATIONS), Err(Code::Failed));
    scripted.refuses.store(false, Ordering::SeqCst);
    assert_eq!(open(NOTIFICATIONS), Ok(()));
    assert_eq!(scripted.opened().last().unwrap(), NOTIFICATIONS);
}

#[test]
fn nothing_is_looked_at_again_while_nobody_listens() {
    let (scripted, poller, permissions) = made(pace(1, 1, 1, 1));
    scripted.tell(ACCESSIBILITY, None, Some(State::Missing));
    assert_eq!(permissions.state(ACCESSIBILITY, None), Ok(State::Missing));
    assert_eq!(permissions.open_settings(ACCESSIBILITY), Ok(()));
    thread::sleep(Duration::from_millis(30));
    assert_eq!(scripted.looks(), 1);
    assert!(!poller.is_running());
}

#[test]
fn a_change_is_told_and_the_looking_stops_when_nothing_is_missing() {
    let (scripted, poller, permissions) = made(pace(2, 2, 2, 2));
    scripted.tell(ACCESSIBILITY, None, Some(State::Missing));
    let (heard, _flow) = listen(&permissions);
    assert!(wait_until(|| scripted.looks() > 9));
    assert!(heard.take().is_empty());
    scripted.tell(ACCESSIBILITY, None, Some(State::Granted));
    hears(&heard, json!({"name": "accessibility", "state": "granted"}));
    assert!(wait_until(|| !poller.is_running()));
}

#[test]
fn with_nothing_missing_it_looks_once_and_stops() {
    let (scripted, poller, permissions) = made(pace(1, 1, 1, 1));
    let (heard, _flow) = listen(&permissions);
    assert!(wait_until(|| !poller.is_running()));
    assert_eq!(scripted.looks(), WATCHED.len());
    assert!(heard.take().is_empty());
}

#[test]
fn the_looking_stops_when_the_last_listener_leaves() {
    let (scripted, poller, permissions) = made(pace(2, 2, 2, 2));
    scripted.tell(ACCESSIBILITY, None, Some(State::Missing));
    let (_, first) = listen(&permissions);
    let (_, second) = listen(&permissions);
    drop(first);
    let before = scripted.looks();
    assert!(wait_until(|| scripted.looks() > before + 6));
    drop(second);
    assert!(wait_until(|| !poller.is_running()));
}

#[test]
fn it_looks_often_for_a_while_after_the_settings_were_opened() {
    let (scripted, _, permissions) = made(pace(2, 3_600_000, 400, 1));
    scripted.tell(SCREEN_RECORDING, None, Some(State::Missing));
    let (heard, _flow) = listen(&permissions);
    assert!(wait_until(|| scripted.looks() == WATCHED.len()));
    thread::sleep(Duration::from_millis(30));
    assert_eq!(scripted.looks(), WATCHED.len());
    assert_eq!(permissions.open_settings(SCREEN_RECORDING), Ok(()));
    assert!(wait_until(|| scripted.looks() > WATCHED.len() * 3));
    thread::sleep(Duration::from_millis(600));
    let settled = scripted.looks();
    thread::sleep(Duration::from_millis(30));
    assert_eq!(scripted.looks(), settled);
    assert!(heard.take().is_empty());
}

#[test]
fn what_is_found_missing_while_somebody_listens_is_watched() {
    let (scripted, poller, permissions) = made(pace(2, 2, 2, 2));
    let (heard, _flow) = listen(&permissions);
    assert!(wait_until(|| !poller.is_running()));
    scripted.tell(AUTOMATION, Some(MUSIC), Some(State::Missing));
    assert_eq!(
        permissions.state(AUTOMATION, Some(MUSIC)),
        Ok(State::Missing)
    );
    assert!(poller.is_running());
    scripted.tell(AUTOMATION, Some(MUSIC), Some(State::Granted));
    hears(
        &heard,
        json!({"name": "automation", "target": MUSIC, "state": "granted"}),
    );
    assert!(wait_until(|| !poller.is_running()));
    scripted.tell(ACCESSIBILITY, None, Some(State::Missing));
    assert_eq!(permissions.state(ACCESSIBILITY, None), Ok(State::Missing));
    hears(&heard, json!({"name": "accessibility", "state": "missing"}));
    assert!(poller.is_running());
}

#[test]
fn a_look_that_could_not_be_made_changes_nothing() {
    let (scripted, _, permissions) = made(pace(2, 2, 2, 2));
    scripted.tell(ACCESSIBILITY, None, Some(State::Missing));
    let (heard, _flow) = listen(&permissions);
    assert!(wait_until(|| scripted.looks() > WATCHED.len()));
    scripted.tell(ACCESSIBILITY, None, None);
    assert_eq!(permissions.state(ACCESSIBILITY, None), Ok(State::Missing));
    let before = scripted.looks();
    assert!(wait_until(|| scripted.looks() > before + WATCHED.len() * 2));
    assert!(heard.take().is_empty());
}

#[test]
fn what_cannot_be_looked_at_just_now_stands_as_it_was_last_seen() {
    let (scripted, _, permissions) = made(pace(2, 2, 2, 2));
    scripted.tell(PASTEBOARD, None, None);
    assert_eq!(permissions.state(PASTEBOARD, None), Ok(State::Unknown));
    for state in [State::NotNeeded, State::Missing] {
        scripted.tell(PASTEBOARD, None, Some(state));
        assert_eq!(permissions.state(PASTEBOARD, None), Ok(state));
        scripted.tell(PASTEBOARD, None, None);
        assert_eq!(permissions.state(PASTEBOARD, None), Ok(state));
    }
}

#[test]
fn notification_access_is_queried_without_opening_settings() {
    let grants = Arc::new(Scripted::default());
    let permissions = Arc::new(
        Permissions::new(grants.clone(), Poller::default())
            .with_notifications(|| Some(State::Missing)),
    );
    assert_eq!(permissions.state(NOTIFICATIONS, None), Ok(State::Missing));
    assert_eq!(grants.looks(), 0);
    assert!(grants.opened().is_empty());
}

#[test]
fn microphone_is_known_watched_and_can_open_its_settings_page() {
    let (scripted, poller, permissions) = made(pace(2, 2, 2, 2));
    scripted.tell(MICROPHONE, None, Some(State::Missing));
    assert_eq!(permissions.state(MICROPHONE, None), Ok(State::Missing));
    assert_eq!(permissions.open_settings(MICROPHONE), Ok(()));
    assert_eq!(scripted.opened(), [MICROPHONE]);
    let (heard, _flow) = listen(&permissions);
    assert!(wait_until(|| scripted.looks() > WATCHED.len() * 2));
    scripted.tell(MICROPHONE, None, Some(State::Granted));
    hears(&heard, json!({"name": "microphone", "state": "granted"}));
    assert!(wait_until(|| !poller.is_running()));
}
