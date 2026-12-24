use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, MutexGuard, PoisonError},
    task::Poll,
};

use app_system_base::{
    contract::Failure,
    flow::{Heard, begin},
    trace::silent,
};
use serde_json::{Value, json};

use super::*;

#[derive(Default)]
struct State {
    access: Access,
    paths: HashMap<String, String>,
    running: HashSet<String>,
    icons: Option<Vec<Icon>>,
    looks: usize,
    lookups: usize,
}

#[derive(Default)]
struct FakeDock(Mutex<State>);

impl FakeDock {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with(apps: &[(&str, Label)]) -> Arc<Self> {
        let fake = Arc::new(Self::default());
        fake.state().access = Access::Allowed;
        for (app, _) in apps {
            fake.state().paths.insert((*app).into(), path(app));
            fake.state().running.insert((*app).into());
        }
        fake.show(apps);
        fake
    }

    fn show(&self, apps: &[(&str, Label)]) {
        let icons = apps.iter().map(|(app, label)| Icon {
            path: format!("{}/", path(app)),
            label: label.clone(),
        });
        self.state().icons = Some(icons.collect());
    }
}

impl Dock for FakeDock {
    fn access(&self) -> Access {
        self.state().access
    }

    fn ask(&self) -> Result<Access> {
        unreachable!("nobody is asked here")
    }

    fn path(&self, app: &str) -> Option<String> {
        let mut state = self.state();
        state.lookups += 1;
        state.paths.get(app).cloned()
    }

    fn is_running(&self, app: &str) -> bool {
        self.state().running.contains(app)
    }

    fn icons(&self, wanted: &dyn Fn(&str) -> bool) -> Option<Vec<Icon>> {
        let mut state = self.state();
        state.looks += 1;
        let icons = state.icons.clone()?;
        Some(
            icons
                .into_iter()
                .filter(|icon| wanted(&icon.path))
                .collect(),
        )
    }
}

fn path(app: &str) -> String {
    format!("/Applications/{app}.app")
}

fn text(text: &str) -> Label {
    Label::Text(text.into())
}

fn told(badges: Value) -> Value {
    json!({"access": "allowed", "badges": badges})
}

fn badge(app: &str, running: bool, text: &str) -> Value {
    json!({"app": app, "running": running, "text": text})
}

fn first(heard_by: &Heard) -> Value {
    let all = Mutex::new(Vec::new());
    until(|| {
        let mut all = all.lock().unwrap();
        all.extend(heard_by.take());
        !all.is_empty()
    });
    all.into_inner().unwrap().remove(0)
}

fn watched(fake: &Arc<FakeDock>, apps: &[&str]) -> (Arc<DockWatch>, Heard, Subscription) {
    let watch = DockWatch::new(fake.clone(), NEVER_AGAIN);
    let heard_by = Heard::default();
    let apps = apps.iter().map(|app| (*app).to_owned()).collect();
    let held = watch.watch(apps, heard_by.out());
    (watch, heard_by, held)
}

#[test]
fn the_marks_of_the_named_programs_are_told_and_sent_again_when_they_change() {
    let fake = FakeDock::with(&[
        ("chat", text("5")),
        ("mail", Label::Bare),
        ("bank", text("1")),
    ]);
    let (watch, heard_by, _held) = watched(&fake, &["chat", "mail", "chat", "gone", ""]);
    let both = json!([badge("chat", true, "5"), badge("mail", true, "")]);
    assert_eq!(first(&heard_by), told(both));
    watch.look();
    assert!(heard_by.take().is_empty());
    fake.show(&[("chat", text("6"))]);
    watch.look();
    let both = json!([badge("chat", true, "6"), badge("mail", true, "")]);
    assert_eq!(heard_by.take(), [told(both)]);
}

#[test]
fn a_dock_that_cannot_be_read_changes_nothing() {
    let fake = FakeDock::with(&[("chat", text("5"))]);
    let (watch, heard_by, _held) = watched(&fake, &["chat"]);
    first(&heard_by);
    fake.state().icons = None;
    watch.look();
    fake.show(&[]);
    watch.look();
    fake.show(&[("chat", Label::Unreadable)]);
    watch.look();
    fake.show(&[("chat", text("5"))]);
    watch.look();
    assert!(heard_by.take().is_empty());
}

#[test]
fn nothing_is_told_before_the_dock_was_read_once() {
    let fake = FakeDock::with(&[]);
    fake.state().paths.insert("chat".into(), path("chat"));
    fake.state().running.insert("chat".into());
    fake.state().icons = None;
    let (watch, heard_by, _held) = watched(&fake, &["chat"]);
    until(|| fake.state().looks > 0);
    watch.look();
    assert!(heard_by.take().is_empty());
    fake.show(&[("chat", text("2"))]);
    watch.look();
    assert_eq!(heard_by.take(), [told(json!([badge("chat", true, "2")]))]);
}

#[test]
fn a_mark_is_gone_only_when_it_is_missing_twice() {
    let fake = FakeDock::with(&[("chat", text("5"))]);
    let (watch, heard_by, _held) = watched(&fake, &["chat"]);
    first(&heard_by);
    fake.show(&[("chat", Label::Bare)]);
    watch.look();
    fake.show(&[("chat", text("5"))]);
    watch.look();
    fake.show(&[("chat", Label::Bare)]);
    watch.look();
    assert!(heard_by.take().is_empty());
    watch.look();
    assert_eq!(heard_by.take(), [told(json!([badge("chat", true, "")]))]);
}

#[test]
fn a_program_that_quit_has_no_mark_and_leaves_with_its_icon() {
    let fake = FakeDock::with(&[("chat", text("5"))]);
    let (watch, heard_by, _held) = watched(&fake, &["chat"]);
    first(&heard_by);
    fake.state().running.clear();
    watch.look();
    let quit = told(json!([badge("chat", false, "")]));
    assert_eq!(heard_by.take(), [quit]);
    fake.show(&[]);
    watch.look();
    assert_eq!(heard_by.take(), [told(json!([]))]);
}

#[test]
fn the_mark_on_any_icon_of_the_program_counts() {
    let twice = [("chat", Label::Bare), ("chat", text("4"))];
    let fake = FakeDock::with(&twice);
    let (_watch, heard_by, _held) = watched(&fake, &["chat"]);
    assert_eq!(first(&heard_by), told(json!([badge("chat", true, "4")])));
}

#[test]
fn losing_the_permission_is_told_and_getting_it_back_starts_afresh() {
    let fake = FakeDock::with(&[("chat", text("5"))]);
    fake.state().access = Access::Denied;
    let (watch, heard_by, _held) = watched(&fake, &["chat"]);
    let denied = json!({"access": "denied", "badges": []});
    assert_eq!(first(&heard_by), denied);
    assert_eq!(fake.state().looks, 0);
    fake.state().access = Access::Allowed;
    watch.look();
    assert_eq!(heard_by.take(), [told(json!([badge("chat", true, "5")]))]);
    fake.state().access = Access::Denied;
    watch.look();
    assert_eq!(heard_by.take(), [denied]);
}

#[test]
fn where_a_program_is_gets_looked_up_only_now_and_then() {
    let fake = FakeDock::with(&[("chat", text("5"))]);
    let (watch, heard_by, _held) = watched(&fake, &["chat"]);
    first(&heard_by);
    for _ in 0..9 {
        watch.look();
    }
    assert_eq!(fake.state().lookups, 1);
    watch.look();
    assert_eq!(fake.state().lookups, 2);
}

#[test]
fn the_dock_is_read_only_while_someone_watches() {
    let fake = FakeDock::with(&[("chat", text("5"))]);
    let watch = DockWatch::new(fake.clone(), OFTEN);
    let heard_by = Heard::default();
    let one = watch.watch(vec!["chat".into()], heard_by.out());
    let two = watch.watch(vec!["mail".into()], heard_by.out());
    until(|| fake.state().looks > 5);
    drop(one);
    assert!(watch.is_polling());
    drop(two);
    until(|| !watch.is_polling());
}

#[test]
fn a_system_without_a_dock_says_so_and_too_many_programs_are_refused() {
    let nowhere = Notifications::new(None, None, silent());
    let heard_by = Heard::default();
    let mut quiet = nowhere.watch_badges(Icons::default(), heard_by.out());
    assert!(begin(&mut quiet).is_pending());
    let nothing = json!({"access": "unsupported", "badges": []});
    assert_eq!(heard_by.take(), [nothing]);
    let icons = Icons {
        apps: vec!["chat".into(); MAX_RULES + 1],
    };
    let mut refused = nowhere.watch_badges(icons, heard_by.out());
    let Poll::Ready(Err(failure)) = begin(&mut refused) else {
        panic!("not refused");
    };
    assert!(failure.is(Failure::BAD_PARAMS));
}
