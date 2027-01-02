use std::collections::BTreeSet;

use fuyu_system_base::{Bytes, Failure};
use fuyu_system_relay::{LONGEST_BY_PHONE, NUMBERS_BELOW, Phone, Shown};

use super::*;

const REMOTE: &str = "@fuyu/phone";
const LIST: &str = "@fuyu/list";
const HOLDER: &str = "@a/b";
const KEY: u64 = 7;

#[derive(Default)]
struct Room {
    text: Mutex<Option<String>>,
    broken: AtomicBool,
}

struct Handle<T>(Arc<T>);

impl Kept for Handle<Room> {
    fn read(&self) -> Result<Option<String>, String> {
        if self.0.broken.load(Ordering::Relaxed) { Err("locked".to_owned()) } else { Ok(self.0.text.lock().unwrap().clone()) }
    }

    fn write(&self, text: &str) -> Result<(), String> {
        if self.0.broken.load(Ordering::Relaxed) {
            return Err("locked".to_owned());
        }
        *self.0.text.lock().unwrap() = Some(text.to_owned());
        Ok(())
    }
}

impl Shipped for Handle<Mutex<BTreeSet<&'static str>>> {
    fn is_shipped(&self, plugin: &str) -> bool {
        self.0.lock().unwrap().contains(plugin)
    }
}

type Bundle = Arc<Mutex<BTreeSet<&'static str>>>;

fn phones_of(room: &Arc<Room>, bundle: &Bundle) -> Phones {
    let roles = Roles { phone: REMOTE.to_owned(), list: LIST.to_owned() };
    Phones::new(roles, Box::new(Handle(room.clone())), Box::new(Handle(bundle.clone())))
}

pub fn nobody() -> Phones {
    phones_of(&Arc::default(), &Arc::default())
}

fn through(path: &[&str]) -> Caller {
    Caller::new().with_path(path.iter().map(|plugin| Arc::from(*plugin)).collect())
}

fn phone(seed: u8, name: &str) -> Phone {
    Phone::new().with_public(Bytes([vec![4], vec![seed; 64]].concat())).with_name(name.to_owned())
}

fn allows(number: u64) -> String {
    format!(r#"{{"t":"req","id":3,"m":"approvals.decide","p":{{"id":{number},"decision":"allow"}}}}"#)
}

fn body(command: &str) -> String {
    format!(r#"{{"session_id":"s","tool_name":"Bash","tool_input":{{"command":"{command}"}}}}"#)
}

struct Bench {
    home: Home,
    relay: Relay,
    heard: Arc<Recorder>,
    gate: Arc<Chosen>,
    phones: Phones,
    room: Arc<Room>,
    bundle: Bundle,
}

struct Waits {
    shown: Shown,
    number: u64,
    sent: thread::JoinHandle<Outcome>,
}

impl Bench {
    fn new() -> Self {
        let (home, room) = (Home::new(), Arc::<Room>::default());
        let bundle: Bundle = Arc::new(Mutex::new([REMOTE, LIST, HOLDER].into()));
        let phones = phones_of(&room, &bundle);
        let gate = Arc::new(Chosen::default());
        let (relay, heard) = home.open_for(Duration::from_secs(20), gate.clone(), phones.clone());
        listen(&relay, "claudeCode");
        phones.told(&through(&[REMOTE]), vec![phone(1, "One"), phone(2, "Two")]).unwrap();
        phones.let_allow(&public(1), true).unwrap();
        Self { home, relay, heard, gate, phones, room, bundle }
    }

    fn waits(&self, command: &str) -> Waits {
        let sent = send(&self.home.0, &request("approval", "claudeCode", true, &body(command)));
        let asked = asked(wait_for(&self.heard, "asked"));
        let shown = Shown::new(asked.id, asked.digest);
        let number = self.relay.number(&through(&[LIST, REMOTE]), shown.clone()).unwrap();
        Waits { shown, number, sent }
    }

    fn taps(&self, seed: u8, plain: &str) {
        self.phones.heard(REMOTE, KEY, &[vec![4; 65], phone(seed, "").public.0], plain.as_bytes());
    }

    fn passes(&self, shown: &Shown) -> Result<String, Failure> {
        self.relay.by_phone(&through(&[REMOTE, LIST]), shown)
    }

    fn gives(&self, shown: &Shown, reply: Reply) -> Result<(), Failure> {
        self.gives_through(&[LIST, HOLDER], shown, reply)
    }

    fn gives_through(&self, path: &[&str], shown: &Shown, reply: Reply) -> Result<(), Failure> {
        self.relay.respond(&through(path), Respond::new(shown.id.clone(), shown.digest.clone(), reply))
    }

    fn noted(&self) -> Vec<(String, Noted)> {
        std::mem::take(&mut *self.gate.noted.lock().unwrap())
    }
}

fn public(seed: u8) -> String {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.encode(phone(seed, "").public.0)
}

fn refused<T: std::fmt::Debug>(done: Result<T, Failure>) {
    assert_eq!(done.expect_err("should be refused").code, code::NOT_USER);
}

#[test]
fn a_tap_on_a_ticked_phone_allows_that_one_request_once_and_is_written_down() {
    let bench = Bench::new();
    let (waits, other) = (bench.waits("one"), bench.waits("two"));
    assert_ne!(waits.number, other.number);
    assert!(waits.number < NUMBERS_BELOW);
    bench.noted();
    bench.taps(1, &allows(waits.number));
    assert_eq!(bench.passes(&waits.shown).unwrap(), "One");
    refused(bench.gives(&other.shown, Reply::Allow));
    bench.gives(&waits.shown, Reply::Allow).unwrap();
    let Outcome::Answer(answer) = waits.sent.join().unwrap() else { panic!("no answer") };
    assert!(String::from_utf8(answer).unwrap().contains(r#""behavior":"allow""#));
    refused(bench.gives(&other.shown, Reply::Allow));
    assert!(!other.sent.is_finished());
    let noted = bench.noted();
    let allowed: Vec<&(String, Noted)> = noted.iter().filter(|(_, what)| matches!(what, Noted::PhoneAllowed { .. })).collect();
    let [(plugin, Noted::PhoneAllowed { channel, agent, phone })] = allowed[..] else { panic!("{noted:?}") };
    assert_eq!((plugin.as_str(), channel.as_str(), agent.as_str()), (REMOTE, "approval", "claudeCode"));
    let one = bench.phones.list().unwrap().remove(0);
    assert_eq!(*phone, format!("One ({})", one.fingerprint()));
}

#[test]
fn a_phone_without_a_tick_is_refused_and_named() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.noted();
    bench.taps(2, &allows(waits.number));
    refused(bench.passes(&waits.shown));
    let [(plugin, Noted::PhoneRefused { phone: Some(phone), .. })] = &bench.noted()[..] else { panic!("not noted") };
    assert!(plugin == REMOTE && phone.starts_with("Two ("));
    refused(bench.gives(&waits.shown, Reply::Allow));
    bench.taps(9, &allows(waits.number));
    refused(bench.passes(&waits.shown));
    refused(bench.gives(&waits.shown, Reply::Allow));
    assert!(!waits.sent.is_finished());
}

#[test]
fn without_a_tap_or_with_another_message_nothing_is_allowed() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    let number = waits.number;
    refused(bench.passes(&waits.shown));
    for plain in [
        allows(number + 1),
        allows(number).replace("allow\"", "deny\""),
        allows(number).replace("allow\"", "allowSession\""),
        allows(number).replace("allow\"", "answer\""),
        allows(number).replace("\"allow\"", "\"allow\",\"message\":\"x\""),
        allows(number).replace("\"allow\"", "\"allow\",\"answers\":{}"),
        allows(number).replace("\"allow\"", "\"allow\",\"decision\":\"allow\""),
        allows(number).replace("approvals.decide", "approvals.list"),
        allows(number).replace("\"req\"", "\"res\""),
        format!("{}{}", allows(number), " ".repeat(2000)),
        "[]".to_owned(),
    ] {
        bench.taps(1, &plain);
        refused(bench.passes(&waits.shown));
        refused(bench.gives(&waits.shown, Reply::Allow));
    }
    assert!(!waits.sent.is_finished());
}

#[test]
fn only_a_frame_of_the_phone_remote_counts_as_a_tap() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    let peers = [phone(1, "").public.0];
    bench.phones.heard("@x/y", KEY, &peers, allows(waits.number).as_bytes());
    bench.phones.heard(REMOTE, KEY, &[], allows(waits.number).as_bytes());
    refused(bench.passes(&waits.shown));
    assert!(!waits.sent.is_finished());
}

#[test]
fn a_tap_is_used_once_and_what_it_opened_too() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
    refused(bench.passes(&waits.shown));
    refused(bench.gives(&waits.shown, Reply::Answer("y".to_owned())));
    refused(bench.gives(&waits.shown, Reply::Allow));
    assert!(!waits.sent.is_finished());
}

#[test]
fn nothing_but_allowing_once_goes_through() {
    for reply in [Reply::Answer("{}".to_owned()), Reply::Answer("always".to_owned())] {
        let bench = Bench::new();
        let waits = bench.waits("one");
        bench.taps(1, &allows(waits.number));
        bench.passes(&waits.shown).unwrap();
        refused(bench.gives(&waits.shown, reply));
        assert!(!waits.sent.is_finished());
    }
}

#[test]
fn content_that_changed_is_not_allowed() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    let other = waits.shown.clone().with_digest("0".to_owned());
    bench.taps(1, &allows(waits.number));
    assert_eq!(bench.passes(&other).unwrap_err().code, code::UNKNOWN);
    bench.passes(&waits.shown).unwrap();
    refused(bench.gives(&other, Reply::Allow));
    assert!(!waits.sent.is_finished());
}

#[test]
fn a_tap_and_what_it_opened_grow_old() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.phones.age_by(Duration::from_secs(10));
    refused(bench.passes(&waits.shown));
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
    bench.phones.age_by(Duration::from_secs(10));
    refused(bench.gives(&waits.shown, Reply::Allow));
    assert!(!waits.sent.is_finished());
}

#[test]
fn whatever_ends_the_right_ends_it_at_once() {
    let endings: [fn(&Bench); 6] = [
        |bench| bench.phones.let_allow(&public(1), false).unwrap(),
        |bench| bench.phones.told(&through(&[REMOTE]), vec![phone(2, "Two")]).unwrap(),
        |bench| bench.phones.keys_dropped(REMOTE, &[KEY]),
        |bench| bench.phones.stopped(REMOTE),
        |bench| bench.phones.stopped(LIST),
        |bench| {
            bench.bundle.lock().unwrap().remove(REMOTE);
        },
    ];
    for end in endings {
        let bench = Bench::new();
        let waits = bench.waits("one");
        bench.taps(1, &allows(waits.number));
        end(&bench);
        refused(bench.passes(&waits.shown));

        let bench = Bench::new();
        let waits = bench.waits("one");
        bench.taps(1, &allows(waits.number));
        bench.passes(&waits.shown).unwrap();
        end(&bench);
        refused(bench.gives(&waits.shown, Reply::Allow));
        assert!(!waits.sent.is_finished());
    }
}

#[test]
fn a_dropped_key_takes_only_its_own_taps() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.phones.keys_dropped(REMOTE, &[KEY + 1]);
    bench.phones.keys_dropped("@x/y", &[KEY]);
    bench.phones.stopped("@x/y");
    bench.passes(&waits.shown).unwrap();
    bench.gives(&waits.shown, Reply::Allow).unwrap();
}

#[test]
fn another_chain_of_plugins_is_refused_at_every_step() {
    for path in [&[REMOTE][..], &[LIST], &["@x/y", LIST], &[REMOTE, "@x/y"], &["@x/y", REMOTE, LIST], &[REMOTE, "@x/y", LIST], &[]] {
        let bench = Bench::new();
        let waits = bench.waits("one");
        bench.taps(1, &allows(waits.number));
        assert!(!bench.phones.is_phone(&through(path)), "{path:?}");
        refused(bench.relay.by_phone(&through(path), &waits.shown));
        refused(bench.gives(&waits.shown, Reply::Allow));
    }
    for path in [&[HOLDER][..], &[REMOTE, HOLDER], &["@x/y", HOLDER], &[REMOTE, LIST, HOLDER], &["@x/y", LIST, HOLDER], &[LIST, "@x/y", HOLDER]] {
        let bench = Bench::new();
        let waits = bench.waits("one");
        bench.taps(1, &allows(waits.number));
        bench.passes(&waits.shown).unwrap();
        refused(bench.gives_through(path, &waits.shown, Reply::Allow));
        refused(bench.gives(&waits.shown, Reply::Allow));
    }
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
    let other = bench.gives_through(&[LIST, "@x/y"], &waits.shown, Reply::Allow).unwrap_err();
    assert_eq!(other.code, code::UNKNOWN);
}

#[test]
fn a_plugin_that_only_has_the_name_is_refused() {
    for impostor in [REMOTE, LIST, HOLDER] {
        let bench = Bench::new();
        let waits = bench.waits("one");
        bench.bundle.lock().unwrap().remove(impostor);
        bench.taps(1, &allows(waits.number));
        if impostor == HOLDER {
            assert_eq!(bench.passes(&waits.shown).unwrap_err().code, code::NOT_SHIPPED);
        } else {
            refused(bench.passes(&waits.shown));
            assert!(!bench.phones.is_phone(&through(&[REMOTE, LIST])));
        }
        refused(bench.gives(&waits.shown, Reply::Allow));
        assert!(!waits.sent.is_finished());
    }
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
    bench.bundle.lock().unwrap().remove(HOLDER);
    refused(bench.gives(&waits.shown, Reply::Allow));
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.bundle.lock().unwrap().remove(REMOTE);
    refused(bench.relay.number(&through(&[REMOTE]), waits.shown));
    refused(bench.phones.told(&through(&[REMOTE]), vec![phone(3, "Three")]));
}

#[test]
fn only_the_phone_remote_gets_numbers_and_tells_the_phones() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    refused(bench.relay.number(&through(&["@x/y"]), waits.shown.clone()));
    refused(bench.relay.number(&through(&[REMOTE, "@x/y"]), waits.shown.clone()));
    for path in [&["@x/y"][..], &["@x/y", REMOTE], &[REMOTE, "@x/y"], &[]] {
        refused(bench.phones.told(&through(path), vec![phone(3, "Three")]));
    }
    assert_eq!(bench.relay.number(&through(&[REMOTE]), waits.shown.clone()).unwrap(), waits.number);
    let gone = waits.shown.with_id("gone".to_owned());
    assert_eq!(bench.relay.number(&through(&[REMOTE]), gone).unwrap_err().code, code::UNKNOWN);
}

#[test]
fn a_long_request_is_answered_at_the_computer() {
    let bench = Bench::new();
    let waits = bench.waits(&"x".repeat(LONGEST_BY_PHONE - body("").len() + 1));
    bench.taps(1, &allows(waits.number));
    assert_eq!(bench.passes(&waits.shown).unwrap_err().code, code::TOO_LONG);
    refused(bench.gives(&waits.shown, Reply::Allow));
    let fits = bench.waits(&"x".repeat(LONGEST_BY_PHONE - body("").len()));
    bench.taps(1, &allows(fits.number));
    bench.passes(&fits.shown).unwrap();
    bench.gives(&fits.shown, Reply::Allow).unwrap();
}

#[test]
fn what_cannot_be_written_down_is_not_allowed() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
    bench.gate.full.store(true, Ordering::Relaxed);
    assert_eq!(bench.gives(&waits.shown, Reply::Allow).unwrap_err().code, code::NOT_NOTED);
    bench.gate.full.store(false, Ordering::Relaxed);
    refused(bench.gives(&waits.shown, Reply::Allow));
    assert!(!waits.sent.is_finished());
}

#[test]
fn a_new_phone_and_a_new_key_start_without_a_tick() {
    let bench = Bench::new();
    let list = || bench.phones.list().unwrap();
    assert_eq!(list().iter().map(|one| one.may_allow).collect::<Vec<_>>(), [true, false]);
    let first = list()[0].first_ms;
    bench.phones.told(&through(&[REMOTE]), vec![phone(1, "Renamed\n"), phone(3, "One")]).unwrap();
    let now = list();
    assert_eq!((now[0].name.as_str(), now[0].may_allow, now[0].first_ms), ("Renamed", true, first));
    assert_eq!((now[1].name.as_str(), now[1].may_allow), ("One", false));
    bench.phones.told(&through(&[REMOTE]), Vec::new()).unwrap();
    bench.phones.told(&through(&[REMOTE]), vec![phone(1, "One")]).unwrap();
    assert!(!list()[0].may_allow);
    assert!(bench.phones.let_allow(&public(2), true).is_err());
    let short = Phone::new().with_public(Bytes(vec![4; 64]));
    assert_eq!(bench.phones.told(&through(&[REMOTE]), vec![short]).unwrap_err().code, Failure::BAD_PARAMS);
}

#[test]
fn ticks_come_back_once_the_phones_are_told_again_and_nothing_else_does() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    let again = phones_of(&bench.room, &bench.bundle);
    assert!(again.list().unwrap().is_empty());
    assert!(again.let_allow(&public(1), true).is_err());
    again.told(&through(&[REMOTE]), vec![phone(1, "One"), phone(2, "Two")]).unwrap();
    assert_eq!(again.list().unwrap(), bench.phones.list().unwrap());
    again.heard(REMOTE, KEY, &[phone(1, "").public.0], allows(waits.number).as_bytes());
    assert!(again.pass(&through(&[REMOTE, LIST]), &waits.shown).is_err());
}

#[test]
fn while_the_ticks_cannot_be_read_or_kept_none_is_added_and_none_is_lost() {
    let bench = Bench::new();
    bench.room.broken.store(true, Ordering::Relaxed);
    let again = phones_of(&bench.room, &bench.bundle);
    assert!(again.told(&through(&[REMOTE]), vec![phone(1, "One")]).is_err());
    assert!(again.list().is_err());
    assert!(bench.phones.let_allow(&public(2), true).is_err());
    assert!(!bench.phones.list().unwrap()[1].may_allow);
    assert!(bench.phones.let_allow(&public(1), false).is_err());
    assert!(!bench.phones.list().unwrap()[0].may_allow);
    bench.room.broken.store(false, Ordering::Relaxed);
    assert!(again.list().unwrap()[0].may_allow);
    bench.phones.told(&through(&[REMOTE]), vec![phone(1, "One"), phone(2, "Two")]).unwrap();
    assert!(!bench.room.text.lock().unwrap().as_ref().unwrap().contains("true"));
}

#[test]
fn a_request_that_is_over_leaves_nothing_behind() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
    bench.gives(&waits.shown, Reply::Deny(None)).unwrap();
    waits.sent.join().unwrap();
    assert_eq!(bench.gives(&waits.shown, Reply::Allow).unwrap_err().code, code::UNKNOWN);
    assert_eq!(bench.passes(&waits.shown).unwrap_err().code, code::UNKNOWN);
    assert_eq!(bench.relay.number(&through(&[REMOTE]), waits.shown).unwrap_err().code, code::UNKNOWN);
}

#[test]
fn a_phone_that_taps_on_and_on_does_not_keep_another_from_being_heard() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    (0..100).for_each(|_| bench.taps(2, &allows(7)));
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
}

#[test]
fn two_phones_of_one_name_are_told_apart_in_what_the_computer_says() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    assert_eq!(bench.passes(&waits.shown).unwrap(), "One");
    bench.phones.told(&through(&[REMOTE]), vec![phone(1, "One"), phone(2, "One")]).unwrap();
    bench.taps(1, &allows(waits.number));
    let first = bench.phones.list().unwrap().remove(0);
    assert_eq!(bench.passes(&waits.shown).unwrap(), format!("One ({})", first.fingerprint()));
}

#[test]
fn a_name_that_turns_the_text_around_is_shown_without_that() {
    let bench = Bench::new();
    let name = "Pock\u{202E}et\u{200B} \u{2066}one\u{7}";
    bench.phones.told(&through(&[REMOTE]), vec![phone(3, name)]).unwrap();
    let names: Vec<String> = bench.phones.list().unwrap().into_iter().map(|phone| phone.name).collect();
    assert_eq!(names, ["Pocket one"]);
}

#[test]
fn a_stale_digest_query_does_not_wipe_an_approved_phone_pass() {
    let bench = Bench::new();
    let waits = bench.waits("one");
    bench.taps(1, &allows(waits.number));
    bench.passes(&waits.shown).unwrap();
    let stale = waits.shown.clone().with_digest("stale".to_owned());
    assert_eq!(bench.relay.number(&through(&[REMOTE]), stale).unwrap_err().code, code::UNKNOWN);
    assert_eq!(bench.relay.number(&through(&[REMOTE]), waits.shown.clone()).unwrap(), waits.number);
    bench.gives(&waits.shown, Reply::Allow).unwrap();
    let Outcome::Answer(answer) = waits.sent.join().unwrap() else { panic!("no answer") };
    assert!(String::from_utf8(answer).unwrap().contains(r#""behavior":"allow""#));
}
