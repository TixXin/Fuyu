use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{Agree, Erase, Keep, Load, Open, Pair, Seal, Sealed, Sign, Use, With};
use mobile_bridge::address::announce;
use mobile_bridge::hello::{Asks, Hello, HelloError, Keys, MAX_CLOCK_SKEW_MS, deny, greet_with, open, read_hello, seal};
use mobile_bridge::pairing::{Desktop, Endpoints, check_code, code, commit, commit_holds};
use mobile_bridge::qr::matrix;
use mobile_bridge::rooms::{proof_text, read_old, room_of, secret_name};
use mobile_bridge::services::Crypto;
use mobile_bridge::state::Listen;
use mobile_bridge::wire::{Envelope, fingerprint, frame_iv, unb64};
use serde_json::Value;

const IDENTITY: u64 = 1;
const ONCE: u64 = 2;
const HELLO: u64 = 3;
const RECEIVE: u64 = 4;
const SEND: u64 = 5;

fn sample() -> Value {
    serde_json::from_str(include_str!("samples/old-wire.json")).unwrap()
}

fn now(sample: &Value) -> u64 {
    sample["now"].as_u64().unwrap()
}

fn bytes(value: &Value) -> Bytes {
    Bytes(unb64(value.as_str().unwrap()).unwrap())
}

fn envelope(value: &Value) -> Envelope {
    serde_json::from_value(value.clone()).unwrap()
}

fn done<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("the recorded keys answer at once"),
    }
}

struct Recorded {
    greeting: Value,
    phone: Bytes,
    sent: Mutex<u64>,
    forgotten: Mutex<Vec<u64>>,
}

impl Recorded {
    fn new(sample: &Value, greeting: &Value) -> Recorded {
        let phone = bytes(&sample["phone"]["public"]);
        Recorded { greeting: greeting.clone(), phone, sent: Mutex::new(0), forgotten: Mutex::new(Vec::new()) }
    }

    fn sealed(&self) -> &Vec<Value> {
        self.greeting["sealed"].as_array().unwrap()
    }

    fn agreed(&self, agree: Agree) -> Vec<u64> {
        let once = bytes(&self.greeting["phoneOnce"]["public"]);
        if agree.info == "fuyu-mobile/v1 hello" {
            assert_eq!(agree.with, [With::new().with_key(IDENTITY).with_peer(once)]);
            assert_eq!((agree.salt.0.len(), agree.keys), (0, vec![Use::Once]));
            return vec![HELLO];
        }
        assert_eq!(agree.info, "fuyu-mobile/v1 session");
        let with = [
            With::new().with_key(ONCE).with_peer(once.clone()),
            With::new().with_key(IDENTITY).with_peer(once),
            With::new().with_key(ONCE).with_peer(self.phone.clone()),
        ];
        assert_eq!(agree.with, with);
        let hello: Value = serde_json::from_str(self.sealed()[0]["plain"].as_str().unwrap()).unwrap();
        assert_eq!(agree.salt.0, [bytes(&hello["n"]).0, welcome_nonce(&self.greeting).to_vec()].concat());
        assert_eq!(agree.keys, [Use::Receive { prefix: 1 }, Use::Send { prefix: 2 }]);
        vec![RECEIVE, SEND]
    }

    fn seals(&self, seal: Seal) -> Sealed {
        let (seq, bound) = if seal.key == HELLO {
            (0, format!("{}{}", seal.bound.before, seal.bound.after))
        } else {
            assert_eq!(seal.key, SEND);
            let mut sent = self.sent.lock().unwrap();
            let seq = *sent;
            *sent += 1;
            (seq, format!("{}{seq}{}", seal.bound.before, seal.bound.after))
        };
        let plain = String::from_utf8(seal.data.0).unwrap();
        let one = self.sealed().iter().find(|one| one["bound"] == *bound).unwrap_or_else(|| panic!("the old code never sealed {bound}"));
        assert_eq!(one["plain"], *plain);
        Sealed::new().with_seq(seq).with_iv(bytes(&one["iv"])).with_data(bytes(&one["data"]))
    }

    fn opens(&self, open: Open) -> Option<Bytes> {
        let number = if open.key == HELLO { String::new() } else { open.seq.to_string() };
        let bound = format!("{}{number}{}", open.bound.before, open.bound.after);
        let one = self.sealed().iter().find(|one| one["bound"] == *bound && bytes(&one["data"]) == open.data)?;
        assert_eq!(bytes(&one["iv"]), open.iv);
        Some(Bytes(one["plain"].as_str().unwrap().as_bytes().to_vec()))
    }
}

fn ready<T: Send + 'static>(done: Result<T, Failure>) -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(std::future::ready(done))
}

impl Crypto for Recorded {
    fn load(&self, _caller: Caller, _load: Load) -> BoxFuture<'_, Result<Option<Pair>, Failure>> {
        ready(Ok(None))
    }

    fn make(&self, _caller: Caller, _nothing: ()) -> BoxFuture<'_, Result<Pair, Failure>> {
        ready(Ok(Pair::new().with_key(ONCE).with_public(bytes(&self.greeting["desktopOnce"]["public"]))))
    }

    fn keep(&self, _caller: Caller, _keep: Keep) -> BoxFuture<'_, Result<(), Failure>> {
        ready(Ok(()))
    }

    fn agree(&self, _caller: Caller, agree: Agree) -> BoxFuture<'_, Result<Vec<u64>, Failure>> {
        ready(Ok(self.agreed(agree)))
    }

    fn seal(&self, _caller: Caller, seal: Seal) -> BoxFuture<'_, Result<Sealed, Failure>> {
        ready(Ok(self.seals(seal)))
    }

    fn open(&self, _caller: Caller, open: Open) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.opens(open).ok_or_else(|| Failure::new("forged", "not a sealed text")))
    }

    fn sign(&self, _caller: Caller, _sign: Sign) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(Ok(Bytes::default()))
    }

    fn erase(&self, _caller: Caller, _erase: Erase) -> BoxFuture<'_, Result<(), Failure>> {
        ready(Ok(()))
    }

    fn hold(&self, _caller: Caller, _keys: Vec<u64>) -> BoxFuture<'_, Result<(), Failure>> {
        ready(Ok(()))
    }

    fn forget(&self, _caller: Caller, keys: Vec<u64>) -> BoxFuture<'_, Result<(), Failure>> {
        self.forgotten.lock().unwrap().extend(keys);
        ready(Ok(()))
    }
}

fn welcome_nonce(greeting: &Value) -> [u8; 16] {
    let header = envelope(&greeting["welcome"]).header().unwrap();
    unb64(&header.n.unwrap()).unwrap().try_into().unwrap()
}

fn read(crypto: &Recorded, at: u64) -> Result<Hello, HelloError> {
    done(read_hello(crypto, IDENTITY, &envelope(&crypto.greeting["hello"]), at))
}

fn greeting(sample: &Value, kind: &str) -> Value {
    sample["greetings"].as_array().unwrap().iter().find(|one| one["kind"] == kind).unwrap().clone()
}

#[test]
fn a_greeting_of_the_phone_app_is_answered_byte_for_byte_like_the_old_version() {
    let sample = sample();
    for greeting in sample["greetings"].as_array().unwrap() {
        let crypto = Recorded::new(&sample, greeting);
        let hello = read(&crypto, now(&sample)).unwrap();
        assert_eq!((hello.device.as_str(), hello.name.as_str()), ("phone-sample01", "Sample 手机 📱"));
        assert_eq!(hello.public, sample["phone"]["public"]);
        let plain = crypto.sealed()[1]["plain"].as_str().unwrap().as_bytes().to_vec();
        let (welcome, keys) = done(greet_with(&crypto, IDENTITY, &hello, plain, welcome_nonce(greeting))).unwrap();
        assert_eq!(keys, Keys { send: SEND, receive: RECEIVE });
        assert_eq!(serde_json::from_str::<Value>(&welcome.text()).unwrap(), greeting["welcome"]);
        assert_eq!(*crypto.forgotten.lock().unwrap(), [ONCE, HELLO]);
    }
}

#[test]
fn frames_after_the_greeting_match_the_old_version_both_ways() {
    let sample = sample();
    let greeting = greeting(&sample, "known");
    let crypto = Recorded::new(&sample, &greeting);
    *crypto.sent.lock().unwrap() = 1;
    let plain = |bound: &str| {
        let found = crypto.sealed().iter().find(|one| one["bound"] == *bound).unwrap();
        found["plain"].as_str().unwrap().as_bytes().to_vec()
    };
    for (at, frame) in greeting["up"].as_array().unwrap().iter().enumerate() {
        assert_eq!(done(open(&crypto, RECEIVE, &envelope(frame))), Some(plain(&format!("fuyu-mobile/1|1|{at}|"))));
        let mut moved = envelope(frame);
        moved.seq = Some(at as u64 + 1);
        assert_eq!(done(open(&crypto, RECEIVE, &moved)), None);
    }
    for (at, frame) in greeting["down"].as_array().unwrap().iter().enumerate() {
        let body = plain(&format!("fuyu-mobile/1|2|{}|", at + 1));
        let sealed = done(seal(&crypto, SEND, body, None, Some("phone-sample01".to_owned()))).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&sealed.text()).unwrap(), *frame);
    }
    assert_eq!(unb64(greeting["welcome"]["iv"].as_str().unwrap()).unwrap(), frame_iv(2, 0));
}

#[test]
fn what_a_phone_asks_for_is_told_apart() {
    let sample = sample();
    let read = |kind: &str| read(&Recorded::new(&sample, &greeting(&sample, kind)), now(&sample)).unwrap();
    assert_eq!((read("known").asks, read("known").token), (Asks::Nothing, None));
    assert_eq!(read("token").token.as_deref(), sample["token"].as_str());
    assert_eq!(read("request").asks, Asks::OldPairing);
    assert_eq!(read("commit").asks, Asks::Pairing);
    assert_eq!(read("commit").commit.as_deref(), sample["check"]["phoneCommit"].as_str());
}

#[test]
fn a_greeting_from_another_time_or_with_a_changed_text_is_not_taken() {
    let sample = sample();
    let known = greeting(&sample, "known");
    let crypto = Recorded::new(&sample, &known);
    assert!(read(&crypto, now(&sample) + MAX_CLOCK_SKEW_MS).is_ok());
    assert_eq!(read(&crypto, now(&sample) + MAX_CLOCK_SKEW_MS + 1).unwrap_err(), HelloError::Stale);
    assert_eq!(read(&crypto, now(&sample) - MAX_CLOCK_SKEW_MS - 1).unwrap_err(), HelloError::Stale);
    let mut changed = envelope(&known["hello"]);
    changed.data = envelope(&known["up"][0]).data;
    assert_eq!(done(read_hello(&crypto, IDENTITY, &changed, now(&sample))).unwrap_err(), HelloError::BadHello);
    let welcome = envelope(&known["welcome"]);
    assert_eq!(done(read_hello(&crypto, IDENTITY, &welcome, now(&sample))).unwrap_err(), HelloError::BadFrame);
}

#[test]
fn a_refusal_reads_like_the_old_one() {
    let sample = sample();
    let crypto = Recorded::new(&sample, &sample["refusal"]);
    let hello = read(&crypto, now(&sample)).unwrap();
    let denied = done(deny(&crypto, &hello, "not-paired")).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&denied.text()).unwrap(), sample["refusal"]["denied"]);
    assert_eq!(*crypto.forgotten.lock().unwrap(), [HELLO]);
}

#[test]
fn the_pairing_code_is_the_same_text() {
    let sample = sample();
    for one in sample["codes"].as_array().unwrap() {
        let mut endpoints: Endpoints = serde_json::from_value(sample["endpoints"].clone()).unwrap();
        endpoints.relay = serde_json::from_value(one["relay"].clone()).unwrap();
        let public = sample["desktop"]["public"].as_str().unwrap();
        let desktop = Desktop { id: "desk-sample01", public, name: one["name"].as_str().unwrap() };
        let made = code(&desktop, &endpoints, sample["token"].as_str().unwrap(), now(&sample) + 300_000);
        assert_eq!(made, one["code"].as_str().unwrap());
    }
}

#[test]
fn the_picture_of_a_code_has_the_same_dots() {
    for one in sample()["pictures"].as_array().unwrap() {
        let made = matrix(one["text"].as_str().unwrap()).unwrap();
        assert_eq!(made.size as u64, one["size"].as_u64().unwrap());
        let dark = bytes(&one["dark"]).0;
        for at in 0..made.size * made.size {
            let old = dark[at / 8] & (0x80 >> (at % 8)) != 0;
            assert_eq!(made.dark(at % made.size, at / made.size), old, "dot {at} of a code of {} dots", made.size);
        }
    }
}

#[test]
fn the_check_code_and_its_promises_match_the_old_version() {
    let sample = sample();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let check = &sample["check"];
    let (desktop, phone) = (text(&sample["desktop"]["public"]), text(&sample["phone"]["public"]));
    let (phone_nonce, desktop_nonce) = (text(&check["phoneNonce"]), text(&check["desktopNonce"]));
    assert_eq!(commit("desktop", &desktop, &desktop_nonce), text(&check["desktopCommit"]));
    assert!(commit_holds(&phone, &phone_nonce, &text(&check["phoneCommit"])));
    assert!(!commit_holds(&phone, &desktop_nonce, &text(&check["phoneCommit"])));
    assert_eq!(check_code(&desktop, &phone, &phone_nonce, &desktop_nonce), text(&check["code"]));
    assert_eq!(fingerprint(&bytes(&sample["desktop"]["public"]).0), text(&sample["fingerprint"]));
}

#[test]
fn the_room_and_its_proof_match_the_old_version() {
    let sample = sample();
    let room = &sample["room"];
    let id = room["id"].as_str().unwrap();
    assert_eq!(room_of(&bytes(&room["proof"]["pk"]).0), id);
    let nonce = room["proof"]["nonce"].as_str().unwrap();
    assert_eq!(proof_text(id, "desk-sample01", 7, nonce), format!("fuyu-room-proof/v2|{id}|desk-sample01|7|{nonce}"));
    let kept = serde_json::json!({ "active": { "room": id, "secret": room["secret"] } }).to_string();
    let old = read_old(Some(&kept), "", &[], now(&sample));
    assert_eq!(old.rooms.active.unwrap().id, id);
    assert_eq!(old.secrets, [(secret_name(id), room["secret"].as_str().unwrap().to_owned())]);
}

#[test]
fn a_phone_on_the_same_network_reads_the_same_notice() {
    let sample = sample();
    let made = announce("desk-sample01", "Desk 书房", sample["desktop"]["public"].as_str().unwrap(), Listen { wanted: 47821, port: 47821 });
    assert_eq!(serde_json::json!(made.txt), sample["txt"]);
    assert_eq!((made.service.as_str(), made.port), ("_fuyu-remote._tcp", 47821));
    assert_eq!(made.name, "desk-sample01-n");
    let long = announce(&"d".repeat(128), &"x".repeat(99), "", Listen { wanted: 47821, port: 47822 });
    assert_eq!((long.name.len(), long.txt[2].as_str()), (42, format!("n={} (47822)", "x".repeat(56)).as_str()));
}
