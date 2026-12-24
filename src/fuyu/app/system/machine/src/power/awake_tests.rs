use std::sync::{Mutex, PoisonError};

use app_system_base::{
    Error,
    flow::{Heard, begin},
};

use super::*;

#[derive(Clone, Default)]
struct Fake {
    holds: Arc<Mutex<Vec<(u32, bool, String)>>>,
    refuses: bool,
}

impl Fake {
    fn holds(&self) -> Vec<(bool, String)> {
        let holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.iter().map(|hold| (hold.1, hold.2.clone())).collect()
    }
}

impl Wakefulness for Fake {
    fn keep(&self, display: bool, reason: &str) -> Result<Subscription> {
        if self.refuses {
            return Err(Error::failed("not now"));
        }
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        let id = holds.last().map_or(0, |hold| hold.0 + 1);
        holds.push((id, display, reason.to_owned()));
        let all = Arc::clone(&self.holds);
        Ok(Subscription::new(move || {
            let mut holds = all.lock().unwrap_or_else(PoisonError::into_inner);
            holds.retain(|hold| hold.0 != id);
        }))
    }
}

fn wish(display: bool, reason: &str) -> KeepAwake {
    KeepAwake {
        display,
        reason: reason.to_owned(),
    }
}

fn plugin(name: &str) -> Caller {
    Caller::of(&Arc::from(name))
}

fn start(awakes: &Awakes, caller: &Caller, wish: KeepAwake) -> (Flow, Awake) {
    let heard = Heard::default();
    let mut flow = awakes.watch(caller, wish, heard.out());
    assert!(begin(&mut flow).is_pending());
    let mut told = heard.take();
    assert_eq!(told.len(), 1);
    let awake = serde_json::from_value(told.remove(0)).expect("an answer");
    (flow, awake)
}

#[test]
fn the_computer_stays_awake_exactly_as_long_as_the_stream() {
    let fake = Fake::default();
    let awakes = Awakes::new(Arc::new(fake.clone()));
    let unstarted = awakes.watch(
        &plugin("@a/one"),
        wish(false, "work"),
        Heard::default().out(),
    );
    assert!(fake.holds().is_empty());
    drop(unstarted);
    let (flow, awake) = start(&awakes, &plugin("@a/one"), wish(false, "work"));
    assert!(awake.held && awake.since_ms > 0 && awake.problem.is_none());
    assert_eq!(fake.holds(), [(false, "Fuyu @a/one work".to_owned())]);
    drop(flow);
    assert!(fake.holds().is_empty());
}

#[test]
fn one_plugin_letting_go_leaves_the_other_and_two_of_one_end_separately() {
    let fake = Fake::default();
    let awakes = Awakes::new(Arc::new(fake.clone()));
    let (one, _) = start(&awakes, &plugin("@a/one"), wish(false, "work"));
    let (other, _) = start(&awakes, &plugin("@a/two"), wish(false, "work"));
    let (second, _) = start(&awakes, &plugin("@a/two"), wish(true, "film"));
    assert_eq!(fake.holds().len(), 3);
    drop(one);
    drop(other);
    assert_eq!(fake.holds(), [(true, "Fuyu @a/two film".to_owned())]);
    drop(second);
    assert!(fake.holds().is_empty());
}

#[test]
fn a_refusal_is_told_and_holds_nothing() {
    let fake = Fake {
        refuses: true,
        ..Fake::default()
    };
    let awakes = Awakes::new(Arc::new(fake.clone()));
    let (_flow, awake) = start(&awakes, &plugin("@a/one"), wish(false, "work"));
    assert!(!awake.held);
    assert_eq!(awake.problem.as_deref(), Some("not now"));
    assert!(fake.holds().is_empty());
}

#[test]
fn the_reason_names_the_plugin_and_stays_short() {
    assert_eq!(described("", ""), "Fuyu");
    assert_eq!(described("@a/one", "a\0b\n"), "Fuyu @a/one ab");
    assert_eq!(
        described("@a/one", &"x".repeat(500)).chars().count(),
        REASON_CHARS
    );
}
