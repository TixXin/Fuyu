use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    task::Poll,
};

use app_system_base::{
    contract::Failure,
    flow::{Heard, begin},
    trace::{Trace, silent},
};
use fuyu_system_integration::notify::{MAX_TEXT, Notices, Rule};
use serde_json::{Value, from_value, json};

use super::{super::known::LOOKS_BETWEEN_READS, *};

#[derive(Clone)]
struct Toast {
    key: Option<Key>,
    sender: Option<Sender>,
    texts: Vec<String>,
}

#[derive(Default)]
struct State {
    access: Access,
    toasts: Vec<Toast>,
    broken: bool,
}

#[derive(Default)]
struct Reads {
    looks: AtomicUsize,
    senders: AtomicUsize,
    texts: AtomicUsize,
}

#[derive(Default)]
struct FakeCenter {
    state: Mutex<State>,
    reads: Reads,
}

struct Seen<'a>(&'a Toast, &'a Reads);

impl Shown for Seen<'_> {
    fn key(&self) -> Option<Key> {
        self.0.key
    }

    fn sender(&self) -> Option<Sender> {
        self.1.senders.fetch_add(1, Ordering::SeqCst);
        self.0.sender.clone()
    }

    fn texts(&self) -> Vec<String> {
        self.1.texts.fetch_add(1, Ordering::SeqCst);
        self.0.texts.clone()
    }
}

impl FakeCenter {
    fn holding(toasts: Vec<Toast>) -> Arc<Self> {
        let fake = Arc::new(Self::default());
        fake.state().access = Access::Allowed;
        fake.state().toasts = toasts;
        fake
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn counts(&self) -> (usize, usize) {
        let read = |count: &AtomicUsize| count.load(Ordering::SeqCst);
        (read(&self.reads.senders), read(&self.reads.texts))
    }

    fn looks(&self) -> usize {
        self.reads.looks.load(Ordering::SeqCst)
    }
}

impl Center for FakeCenter {
    fn access(&self) -> Result<Access> {
        Ok(self.state().access)
    }

    fn ask(&self) -> Result<Access> {
        unreachable!("nobody is asked here")
    }

    fn look(&self, see: &mut dyn FnMut(&dyn Shown)) -> Result<()> {
        self.reads.looks.fetch_add(1, Ordering::SeqCst);
        let (toasts, broken) = {
            let state = self.state();
            (state.toasts.clone(), state.broken)
        };
        if broken {
            return Err(Error::failed("the service is off"));
        }
        for toast in &toasts {
            see(&Seen(toast, &self.reads));
        }
        Ok(())
    }
}

fn sender(id: &str, name: &str) -> Sender {
    Sender {
        id: id.into(),
        name: name.into(),
    }
}

fn toast(id: u32, at_ms: i64, app: &str, text: &str) -> Toast {
    Toast {
        key: Some(Key { id, at_ms }),
        sender: Some(sender(app, app)),
        texts: vec![text.into()],
    }
}

fn from(app: &str) -> Vec<Rule> {
    vec![Rule::Id(app.into())]
}

fn heard(value: Value) -> Notices {
    from_value(value).unwrap()
}

fn last(heard_by: &Heard) -> Notices {
    let mut all = heard_by.take();
    assert_eq!(all.len(), 1, "{all:?}");
    heard(all.remove(0))
}

fn first(heard_by: &Heard) -> Notices {
    let told = Mutex::new(Vec::new());
    until(|| {
        let mut told = told.lock().unwrap();
        told.extend(heard_by.take());
        !told.is_empty()
    });
    let mut told = told.into_inner().unwrap();
    assert_eq!(told.len(), 1, "{told:?}");
    heard(told.remove(0))
}

fn ids(notices: &Notices) -> Vec<u32> {
    notices.notices.iter().map(|notice| notice.id).collect()
}

#[test]
fn each_watcher_gets_all_there_is_of_its_own_programs_oldest_first() {
    let fake = FakeCenter::holding(vec![
        toast(3, 300, "Chat", "newest"),
        toast(2, 200, "Mail", "a letter"),
        toast(1, 100, "chat", "oldest"),
    ]);
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let (chat, both) = (Heard::default(), Heard::default());
    let _chat = others.watch(from("CHAT"), chat.out());
    assert_eq!(ids(&first(&chat)), [1, 3]);
    let _both = others.watch([from("chat"), from("mail")].concat(), both.out());
    let told = first(&both);
    assert_eq!((told.access, ids(&told)), (Access::Allowed, vec![1, 2, 3]));
    assert_eq!(told.notices[1].texts, ["a letter"]);
    assert_eq!(told.notices[1].sender, sender("Mail", "Mail"));
    assert!(chat.take().is_empty(), "nothing changed for the first");
}

#[test]
fn the_texts_of_a_program_nobody_named_are_never_read() {
    let fake = FakeCenter::holding(vec![
        toast(1, 100, "Bank", "a code"),
        toast(2, 200, "Chat", "hello"),
    ]);
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let chat = Heard::default();
    let _chat = others.watch(from("Chat"), chat.out());
    assert_eq!(ids(&first(&chat)), [2]);
    assert_eq!(fake.counts(), (2, 1));
    let named = others.senders().unwrap();
    assert_eq!(named, [sender("Chat", "Chat"), sender("Bank", "Bank")]);
}

#[test]
fn it_is_sent_again_only_when_it_changed() {
    let fake = FakeCenter::holding(vec![toast(1, 100, "Chat", "one")]);
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let chat = Heard::default();
    let _chat = others.watch(from("Chat"), chat.out());
    assert_eq!(ids(&first(&chat)), [1]);
    others.look();
    assert!(chat.take().is_empty());
    fake.state().toasts[0].texts = vec!["changed in place".into()];
    for _ in 1..LOOKS_BETWEEN_READS {
        others.look();
    }
    assert_eq!(last(&chat).notices[0].texts, ["changed in place"]);
    fake.state().toasts.clear();
    others.look();
    assert_eq!(ids(&last(&chat)), [0; 0]);
}

#[test]
fn the_texts_of_a_known_notification_are_read_again_only_now_and_then() {
    let fake = FakeCenter::holding(vec![toast(1, 100, "Chat", "one")]);
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let chat = Heard::default();
    let _chat = others.watch(from("Chat"), chat.out());
    assert_eq!(ids(&first(&chat)), [1]);
    for _ in 1..LOOKS_BETWEEN_READS {
        others.look();
    }
    assert_eq!(fake.counts(), (1, 1));
    fake.state().toasts.push(toast(2, 200, "Chat", "two"));
    others.look();
    assert_eq!(last(&chat).notices[1].texts, ["two"]);
    assert_eq!(fake.counts(), (2, 3));
    let mut late = toast(3, 300, "Chat", "");
    late.texts.clear();
    fake.state().toasts.push(late);
    others.look();
    assert!(last(&chat).notices[2].texts.is_empty());
    fake.state().toasts[2].texts = vec!["three".into()];
    others.look();
    assert_eq!(last(&chat).notices[2].texts, ["three"]);
}

#[test]
fn a_number_used_again_is_another_notification() {
    let fake = FakeCenter::holding(vec![toast(7, 100, "Chat", "one")]);
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let chat = Heard::default();
    let _chat = others.watch(from("Chat"), chat.out());
    assert_eq!(ids(&first(&chat)), [7]);
    others.look();
    assert_eq!((fake.counts().0, others.cached()), (1, 1));
    fake.state().toasts = vec![toast(7, 200, "Mail", "two")];
    others.look();
    assert_eq!(ids(&last(&chat)), [0; 0]);
    assert_eq!((fake.counts().0, others.cached()), (2, 1));
}

#[test]
fn a_change_of_the_permission_is_told_without_starting_over() {
    let fake = FakeCenter::holding(vec![toast(1, 100, "Chat", "one")]);
    fake.state().access = Access::Undecided;
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let chat = Heard::default();
    let _chat = others.watch(from("Chat"), chat.out());
    let told = first(&chat);
    assert_eq!((told.access, ids(&told)), (Access::Undecided, vec![]));
    assert_eq!(fake.looks(), 0);
    fake.state().access = Access::Allowed;
    others.look();
    assert_eq!(ids(&last(&chat)), [1]);
    fake.state().access = Access::Denied;
    others.look();
    let told = last(&chat);
    assert_eq!((told.access, ids(&told)), (Access::Denied, vec![]));
    assert_eq!((fake.looks(), others.cached()), (1, 0));
}

#[test]
fn a_look_that_fails_changes_nothing_but_a_new_watcher_is_told() {
    let fake = FakeCenter::holding(vec![toast(1, 100, "Chat", "one")]);
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let (early, late) = (Heard::default(), Heard::default());
    let _early = others.watch(from("Chat"), early.out());
    assert_eq!(ids(&first(&early)), [1]);
    fake.state().broken = true;
    let _late = others.watch(from("Chat"), late.out());
    assert_eq!(first(&late).access, Access::Unsupported);
    assert!(early.take().is_empty());
    fake.state().broken = false;
    others.look();
    assert_eq!(ids(&last(&late)), [1]);
    assert!(early.take().is_empty());
}

#[test]
fn long_texts_are_cut_between_characters_and_odd_ones_are_left_out() {
    let nameless = Toast {
        sender: None,
        ..toast(2, 200, "", "x")
    };
    let timeless = Toast {
        key: None,
        ..toast(3, 300, "Chat", "x")
    };
    let long = toast(1, 100, "Chat", &"字".repeat(MAX_TEXT));
    let fake = FakeCenter::holding(vec![nameless, timeless, long]);
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let chat = Heard::default();
    let _chat = others.watch(from("Chat"), chat.out());
    let told = first(&chat);
    assert_eq!(ids(&told), [1]);
    assert_eq!(told.notices[0].texts[0], "字".repeat(MAX_TEXT / 3));
}

#[test]
fn windows_is_asked_only_while_someone_watches() {
    let fake = FakeCenter::holding(vec![toast(1, 100, "Chat", "one")]);
    let others = Others::new(fake.clone(), OFTEN);
    assert!(!others.is_polling());
    let (one, two) = (Heard::default(), Heard::default());
    let first_watch = others.watch(from("Chat"), one.out());
    let second_watch = others.watch(from("Mail"), two.out());
    until(|| fake.looks() > 5);
    drop(first_watch);
    let before = fake.looks();
    until(|| fake.looks() > before + 2);
    drop(second_watch);
    until(|| !others.is_polling());
    let after = fake.looks();
    std::thread::sleep(OFTEN * 6);
    assert_eq!((fake.looks(), others.cached()), (after, 0));
}

#[test]
fn the_programs_seen_lately_are_kept_newest_first_up_to_a_hundred() {
    let many = (0..130).map(|n| toast(n, i64::from(n), &format!("app-{n}"), ""));
    let fake = FakeCenter::holding(many.collect());
    let others = Others::new(fake.clone(), NEVER_AGAIN);
    let seen = others.senders().unwrap();
    assert_eq!((seen.len(), seen[0].id.as_str()), (100, "app-129"));
    assert_eq!((fake.counts().1, others.cached()), (0, 0));
    let mut nameless = toast(500, 500, "APP-60", "");
    nameless.sender = Some(sender("APP-60", ""));
    fake.state().toasts = vec![nameless];
    let seen = others.senders().unwrap();
    assert_eq!((seen.len(), &seen[0]), (100, &sender("APP-60", "app-60")));
    fake.state().access = Access::Denied;
    assert_eq!(others.senders().unwrap().len(), 100);
}

#[test]
fn too_many_rules_are_refused_and_a_system_without_it_says_so() {
    let nowhere = Notifications::new(None, None, silent());
    let heard_by = Heard::default();
    let wanted = Wanted {
        from: vec![Rule::Id("Chat".into()); MAX_RULES + 1],
    };
    let mut refused = nowhere.watch_others("@a/b", wanted, heard_by.out());
    let Poll::Ready(Err(failure)) = begin(&mut refused) else {
        panic!("not refused");
    };
    assert!(failure.is(Failure::BAD_PARAMS));
    let mut quiet = nowhere.watch_others("@a/b", Wanted::default(), heard_by.out());
    assert!(begin(&mut quiet).is_pending());
    let nothing = json!({"access": "unsupported", "notices": []});
    assert_eq!(heard_by.take(), [nothing]);
    assert_eq!(nowhere.senders(), Ok(vec![]));
}

#[test]
fn who_starts_to_read_whose_notifications_is_noted_once_without_their_texts() {
    let fake = FakeCenter::holding(vec![toast(1, 100, "Chat", "a secret")]);
    let traces = Arc::new(Mutex::new(Vec::<Trace>::new()));
    let kept = Arc::clone(&traces);
    let tracer: Tracer = Arc::new(move |trace| kept.lock().unwrap().push(trace));
    let notifications = Notifications::new(Some(fake.clone()), None, tracer);
    let mut rules = vec![
        Rule::Id("Chat".into()),
        Rule::IdStart("Mail.".into()),
        Rule::IdPart("bank".into()),
    ];
    let heard_by = Heard::default();
    let wanted = Wanted {
        from: rules.clone(),
    };
    let mut flow = notifications.watch_others("@a/b", wanted, heard_by.out());
    assert!(traces.lock().unwrap().is_empty(), "nothing is read yet");
    assert!(begin(&mut flow).is_pending());
    assert_eq!(ids(&first(&heard_by)), [1]);
    notifications.others.as_ref().unwrap().look();
    let expected = Trace {
        plugin: "@a/b".into(),
        what: What::Notifications,
        detail: "Chat, Mail.*, *bank*".into(),
    };
    assert_eq!(*traces.lock().unwrap(), [expected]);
    rules.resize(NAMES_NOTED + 5, Rule::Name("x".into()));
    assert!(noted(&rules).ends_with("x, x +5"));
}
