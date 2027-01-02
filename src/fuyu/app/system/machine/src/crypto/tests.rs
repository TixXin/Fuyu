use std::sync::mpsc;

use app_system_base::{contract::Caller, oneshot, test_dir::TestDir, trace::Tracer};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use fuyu_system_machine::crypto::{
    Crypto as Contract, FORGED, Keep, LAST_SEQ, Load, MAX_KEYS, REPLAYED, Use, With, frame_iv,
};
use fuyu_system_machine::secrets::{Get, Secrets as _};
use serde_json::{Value, json};

use super::*;
use crate::secrets::{MemoryVault, RELEASE_SPACE, SecretsService, Vault};

const PHONE: &str = "@test/phone";
const SPY: &str = "@test/spy";
const TO_DESKTOP: Use = Use::Receive { prefix: 1 };
const TO_MOBILE: Use = Use::Send { prefix: 2 };

struct Bench {
    vault: Arc<MemoryVault>,
    secrets: Secrets,
    crypto: Crypto,
    _folder: TestDir,
}

fn bench() -> Bench {
    let folder = TestDir::new("crypto");
    let vault = Arc::new(MemoryVault::default());
    let silent: Tracer = Arc::new(|_| {});
    let secrets = Secrets::new(vault.clone(), folder.path(), RELEASE_SPACE, silent);
    let crypto = Crypto::new(secrets.clone());
    Bench {
        vault,
        secrets,
        crypto,
        _folder: folder,
    }
}

fn sample() -> Value {
    serde_json::from_str(include_str!("samples/old-wire.json")).unwrap()
}

fn unb64(value: &Value) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(value.as_str().unwrap()).unwrap()
}

fn code<T: std::fmt::Debug>(done: Done<T>) -> String {
    done.expect_err("should fail").code
}

impl Bench {
    fn load(&self, name: &str, create: bool) -> Done<Option<Pair>> {
        let run = self.crypto.run(PHONE);
        self.crypto.load(PHONE, run, name, create)
    }

    fn known(&self, name: &str, pair: &Value) -> Pair {
        let public = unb64(&pair["public"]);
        let whole = [unb64(&pair["d"]), public[1..].to_vec()].concat();
        let text = URL_SAFE_NO_PAD.encode(whole);
        self.secrets.set(PHONE, name, &text).unwrap();
        let loaded = self.load(name, false).unwrap().unwrap();
        assert_eq!(loaded.public.0, public);
        loaded
    }

    fn agreed(&self, keys: &[Use]) -> Vec<u64> {
        let (ours, theirs) = (
            self.crypto.make(PHONE).unwrap(),
            self.crypto.make(SPY).unwrap(),
        );
        self.crypto
            .agree(PHONE, &agree(ours.key, &theirs, keys))
            .unwrap()
    }

    fn two_ends(&self) -> (u64, u64) {
        let (ours, theirs) = (
            self.crypto.make(PHONE).unwrap(),
            self.crypto.make(PHONE).unwrap(),
        );
        let one = |key, peer: &Pair, good_for| {
            self.crypto
                .agree(PHONE, &agree(key, peer, &[good_for]))
                .unwrap()[0]
        };
        (
            one(ours.key, &theirs, Use::Send { prefix: 1 }),
            one(theirs.key, &ours, Use::Receive { prefix: 1 }),
        )
    }

    fn sealed(&self, key: u64, text: &str) -> Sealed {
        self.crypto.seal(PHONE, seal(key, text)).unwrap()
    }
}

fn agree(key: u64, peer: &Pair, keys: &[Use]) -> Agree {
    Agree::new()
        .with_with(vec![With::new().with_key(key).with_peer(peer.public.clone())])
        .with_salt(Bytes(b"salt".to_vec()))
        .with_info("test".into())
        .with_keys(keys.to_vec())
}

fn bound() -> Bound {
    Bound::new().with_before("a|".into()).with_after("|b".into())
}

fn seal(key: u64, text: &str) -> Seal {
    Seal::new().with_key(key).with_data(Bytes(text.into())).with_bound(bound())
}

fn open(key: u64, sealed: &Sealed) -> Open {
    let Sealed { seq, iv, data, .. } = sealed.clone();
    Open::new().with_key(key).with_seq(seq).with_iv(iv).with_data(data).with_bound(bound())
}

fn halves(sample: &Value, seq: Option<u64>) -> Bound {
    let whole = sample["bound"].as_str().unwrap();
    let Some(seq) = seq else {
        return Bound::new().with_before(whole.to_owned()).with_after(String::new());
    };
    let (before, after) = whole.split_once(&format!("|{seq}|")).unwrap();
    Bound::new().with_before(format!("{before}|")).with_after(format!("|{after}"))
}

fn recorded(key: u64, sample: &Value, seq: Option<u64>) -> Open {
    Open::new()
        .with_key(key)
        .with_seq(seq.unwrap_or_default())
        .with_iv(Bytes(unb64(&sample["iv"])))
        .with_data(Bytes(unb64(&sample["data"])))
        .with_bound(halves(sample, seq))
}

#[test]
fn a_greeting_of_the_old_code_is_read_and_answered_byte_for_byte() {
    let (bench, sample) = (bench(), sample());
    let identity = bench.known("identity", &sample["desktop"]);
    let once = cipher::Private::read(&unb64(&sample["desktopOnce"]["d"])).unwrap();
    let once = bench.crypto.book().add_private(PHONE, once, true).unwrap();
    assert_eq!(once.public.0, unb64(&sample["desktopOnce"]["public"]));
    let phone_once = Bytes(unb64(&sample["phoneOnce"]["public"]));
    let phone = Bytes(unb64(&sample["phone"]["public"]));

    let hello = Agree::new()
        .with_with(vec![With::new().with_key(identity.key).with_peer(phone_once.clone())])
        .with_info("fuyu-mobile/v1 hello".into())
        .with_keys(vec![Use::Once]);
    let hello = bench.crypto.agree(PHONE, &hello).unwrap()[0];
    let sealed = &sample["sealed"];
    let plain = bench
        .crypto
        .open(PHONE, recorded(hello, &sealed[0], None))
        .unwrap();
    assert_eq!(plain.0, sealed[0]["plain"].as_str().unwrap().as_bytes());

    let said: Value = serde_json::from_slice(&plain.0).unwrap();
    let aad = URL_SAFE_NO_PAD
        .decode(sample["welcome"]["aad"].as_str().unwrap())
        .unwrap();
    let header: Value = serde_json::from_slice(&aad).unwrap();
    let session = Agree::new()
        .with_with(vec![
            With::new().with_key(once.key).with_peer(phone_once.clone()),
            With::new().with_key(identity.key).with_peer(phone_once),
            With::new().with_key(once.key).with_peer(phone),
        ])
        .with_salt(Bytes([unb64(&said["n"]), unb64(&header["n"])].concat()))
        .with_info("fuyu-mobile/v1 session".into())
        .with_keys(vec![TO_DESKTOP, TO_MOBILE]);
    let [receive, send] = bench.crypto.agree(PHONE, &session).unwrap()[..] else {
        panic!("two keys")
    };
    for (seq, at) in [(0, 2), (1, 3)] {
        let plain = bench
            .crypto
            .open(PHONE, recorded(receive, &sealed[at], Some(seq)))
            .unwrap();
        assert_eq!(plain.0, sealed[at]["plain"].as_str().unwrap().as_bytes());
    }
    for (seq, at) in [(0, 1), (1, 4), (2, 5)] {
        let one = Seal::new()
            .with_key(send)
            .with_data(Bytes(sealed[at]["plain"].as_str().unwrap().into()))
            .with_bound(halves(&sealed[at], Some(seq)));
        let done = bench.crypto.seal(PHONE, one).unwrap();
        assert_eq!(done.seq, seq);
        assert_eq!(done.iv.0, unb64(&sealed[at]["iv"]));
        assert_eq!(done.data.0, unb64(&sealed[at]["data"]));
    }
}

#[test]
fn keys_the_old_app_kept_are_copied_to_a_place_no_plugin_reads_and_stay_for_the_old_app() {
    let (bench, sample) = (bench(), sample());
    let public = unb64(&sample["desktop"]["public"]);
    let identity = json!({
        "publicKey": sample["desktop"]["public"],
        "privateJwk": {
            "key_ops": ["deriveBits"], "ext": true, "kty": "EC", "crv": "P-256",
            "d": sample["desktop"]["d"],
            "x": URL_SAFE_NO_PAD.encode(&public[1..33]),
            "y": URL_SAFE_NO_PAD.encode(&public[33..]),
        },
    });
    bench
        .secrets
        .set(PHONE, "identity", &identity.to_string())
        .unwrap();
    bench
        .secrets
        .set(PHONE, "room", sample["room"]["secret"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        bench.load("identity", true).unwrap().unwrap().public.0,
        public
    );
    let room = bench.load("room", false).unwrap().unwrap();
    assert_eq!(room.public.0, unb64(&sample["room"]["proof"]["pk"]));

    let still_there = bench.secrets.get(PHONE, None, "identity").unwrap();
    assert_eq!(still_there, identity.to_string());
    let inside = room_for_keys(PHONE);
    for shape in [
        inside.clone(),
        inside.to_uppercase(),
        format!("{PHONE}//keys"),
    ] {
        for caller in [PHONE, SPY] {
            let read = bench.secrets.get(caller, Some(&shape), "identity");
            assert_eq!(read.unwrap_err().code, Code::Protected, "{shape}");
            let listed = bench.secrets.list(caller, Some(&shape));
            assert_eq!(listed.unwrap_err().code, Code::Protected, "{shape}");
        }
    }
    assert_eq!(
        bench.load("identity", true).unwrap().unwrap().public.0,
        public
    );
}

#[test]
fn a_private_key_is_read_by_no_other_plugin_and_by_its_own_only_until_it_is_taken_over() {
    let folder = TestDir::new("crypto-trace");
    let vault = Arc::new(MemoryVault::default());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&seen);
    let trace: Tracer = Arc::new(move |entry| heard.lock().unwrap().push(entry));
    let secrets = Secrets::new(vault.clone(), folder.path(), RELEASE_SPACE, trace);
    let crypto = Crypto::new(secrets.clone());
    let bench = Bench {
        vault,
        secrets,
        crypto,
        _folder: folder,
    };
    let sample = sample();
    let text = sample["room"]["secret"].as_str().unwrap();
    bench.secrets.set(PHONE, "identity", text).unwrap();
    bench.secrets.set(PHONE, "token", "not a key").unwrap();
    let service = SecretsService(bench.secrets.clone());
    let get = |caller: &str, plugin: Option<&str>, name: &str| {
        let get = Get::new(name.to_owned()).with_plugin(plugin.map(str::to_owned));
        oneshot::wait(service.get(Caller::of(&Arc::from(caller)), get)).map(|secret| secret.value)
    };
    assert_eq!(code(get(SPY, Some(PHONE), "identity")), "protected");
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(get(SPY, Some(PHONE), "token").unwrap(), "not a key");
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert_eq!(get(PHONE, None, "identity").unwrap(), text);
    bench.load("identity", false).unwrap().unwrap();
    for (caller, named) in [(PHONE, None), (PHONE, Some(PHONE)), (SPY, Some(PHONE))] {
        assert_eq!(code(get(caller, named, "identity")), "protected");
    }
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert_eq!(bench.secrets.get(PHONE, None, "identity").unwrap(), text);
}

#[test]
fn a_list_with_private_keys_in_it_is_read_by_its_own_plugin_only() {
    let (bench, sample) = (bench(), sample());
    let secret = sample["room"]["secret"].as_str().unwrap();
    let rooms = json!({ "active": { "room": "a", "secret": secret }, "retiring": [] });
    let earlier =
        json!({ "active": { "room": "a" }, "retiring": [{ "room": "b", "secret": secret }] });
    let nested = json!({ "rooms": [{ "privateJwk": { "kty": "EC" } }] });
    let plain = json!({ "active": { "room": "a" }, "retiring": [], "note": "not a key" });
    let service = SecretsService(bench.secrets.clone());
    let get = |caller: &str, plugin: Option<&str>| {
        let get = Get::new("relayRooms".to_owned()).with_plugin(plugin.map(str::to_owned));
        oneshot::wait(service.get(Caller::of(&Arc::from(caller)), get)).map(|secret| secret.value)
    };
    for (kept, with_a_key) in [
        (rooms, true),
        (earlier, true),
        (nested, true),
        (plain, false),
    ] {
        let kept = kept.to_string();
        bench.secrets.set(PHONE, "relayRooms", &kept).unwrap();
        assert_eq!(get(PHONE, None).unwrap(), kept);
        assert_eq!(get(PHONE, Some(PHONE)).unwrap(), kept);
        let read = get(SPY, Some(PHONE));
        if with_a_key {
            assert_eq!(code(read), "protected", "{kept}");
        } else {
            assert_eq!(read.unwrap(), kept);
        }
    }
}

struct Asks {
    kept: MemoryVault,
    asked: Mutex<mpsc::Sender<()>>,
    answers: Mutex<mpsc::Receiver<bool>>,
}

impl Vault for Asks {
    fn room(&self) -> usize {
        self.kept.room()
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        if service.ends_with(PHONE) {
            self.asked.lock().unwrap().send(()).unwrap();
            if !self.answers.lock().unwrap().recv().unwrap() {
                return Err(Error::os_permission("keychain", "the user said no"));
            }
        }
        self.kept.read(service, account)
    }

    fn write(&self, service: &str, account: &str, value: &str) -> Result<()> {
        self.kept.write(service, account, value)
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        self.kept.delete(service, account)
    }

    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>> {
        self.kept.accounts(service)
    }
}

#[test]
fn while_the_system_asks_only_that_plugin_waits_and_a_no_makes_no_new_key() {
    let folder = TestDir::new("crypto");
    let kept = MemoryVault::default();
    let sample = sample();
    let old = format!("{RELEASE_SPACE}plugin.{PHONE}");
    kept.write(&old, "identity", sample["room"]["secret"].as_str().unwrap())
        .unwrap();
    let (asked, asks) = mpsc::channel();
    let (answer, answers) = mpsc::channel();
    let vault = Arc::new(Asks {
        kept,
        asked: Mutex::new(asked),
        answers: Mutex::new(answers),
    });
    let secrets = Secrets::new(
        vault.clone(),
        folder.path(),
        RELEASE_SPACE,
        Arc::new(|_| {}),
    );
    let crypto = Crypto::new(secrets.clone());
    let load = || {
        let crypto = crypto.clone();
        std::thread::spawn(move || crypto.load(PHONE, crypto.run(PHONE), "identity", true))
    };
    let first = load();
    asks.recv().unwrap();
    secrets.set(SPY, "token", "x").unwrap();
    assert!(
        crypto
            .load(SPY, crypto.run(SPY), "own", true)
            .unwrap()
            .is_some()
    );
    assert!(!first.is_finished());
    answer.send(false).unwrap();
    assert_eq!(code(first.join().unwrap()), "os-permission");
    let inside = format!("{old}/keys");
    assert_eq!(vault.kept.read(&inside, "identity").unwrap(), None);
    let again = load();
    asks.recv().unwrap();
    answer.send(true).unwrap();
    let loaded = again.join().unwrap().unwrap().unwrap();
    assert_eq!(loaded.public.0, unb64(&sample["room"]["proof"]["pk"]));
}

#[test]
fn a_damaged_key_is_told_and_never_replaced() {
    let (bench, sample) = (bench(), sample());
    let mut wrong_public = unb64(&sample["room"]["secret"]);
    wrong_public[40] ^= 1;
    let zero = URL_SAFE_NO_PAD.encode([0; 96]);
    let texts = [
        "{",
        "{}",
        "nonsense",
        &zero,
        &URL_SAFE_NO_PAD.encode(wrong_public),
    ];
    for text in texts {
        bench.secrets.set(PHONE, "identity", text).unwrap();
        assert_eq!(code(bench.load("identity", true)), "damaged");
        assert_eq!(bench.secrets.get(PHONE, None, "identity").unwrap(), text);
        bench.crypto.erase(PHONE, bench.crypto.run(PHONE), "identity").unwrap();
        assert_eq!(bench.secrets.get(PHONE, None, "identity").unwrap(), text);
    }
}

#[test]
fn a_signature_is_the_kind_the_relay_checks() {
    let (bench, sample) = (bench(), sample());
    bench
        .secrets
        .set(PHONE, "room", sample["room"]["secret"].as_str().unwrap())
        .unwrap();
    let room = bench.load("room", false).unwrap().unwrap();
    let message = b"fuyu-room-proof/v2|room|desk|1|nonce";
    let sign = Sign::new().with_key(room.key).with_data(Bytes(message.to_vec()));
    let signed = bench.crypto.sign(PHONE, &sign).unwrap();
    assert_eq!(signed.0.len(), 64);
    let public = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &room.public.0);
    public.verify(message, &signed.0).unwrap();
    assert!(public.verify(b"another", &signed.0).is_err());
}

#[test]
fn a_kept_key_comes_back_and_an_erased_one_does_not() {
    let bench = bench();
    assert_eq!(bench.load("room", false).unwrap(), None);
    let made = bench.crypto.make(PHONE).unwrap();
    let run = bench.crypto.run(PHONE);
    bench.crypto.keep(PHONE, run, made.key, "room").unwrap();
    bench.crypto.forget(PHONE, &[made.key]);
    let back = bench.load("room", false).unwrap().unwrap();
    assert_eq!(back.public, made.public);
    assert_ne!(back.key, made.key);
    let created = bench.load("identity", true).unwrap().unwrap();
    assert_eq!(
        bench.load("identity", true).unwrap().unwrap().public,
        created.public
    );
    bench.crypto.erase(PHONE, run, "room").unwrap();
    bench.crypto.erase(PHONE, run, "room").unwrap();
    assert_eq!(bench.load("room", false).unwrap(), None);
    bench.crypto.purge(PHONE).unwrap();
    assert!(bench.vault.entries().is_empty());
}

#[test]
fn numbers_only_go_up_and_an_old_frame_is_never_opened_again() {
    let bench = bench();
    let (send, receive) = bench.two_ends();
    let frames: Vec<Sealed> = (0..4)
        .map(|at| bench.sealed(send, &format!("{at}")))
        .collect();
    let numbers: Vec<u64> = frames.iter().map(|frame| frame.seq).collect();
    assert_eq!(numbers, [0, 1, 2, 3]);
    let open = |frame: &Sealed| bench.crypto.open(PHONE, open(receive, frame));
    assert_eq!(open(&frames[1]).unwrap().0, b"1");
    assert_eq!(code(open(&frames[1])), REPLAYED);
    assert_eq!(code(open(&frames[0])), REPLAYED);

    let mut changed = frames[3].clone();
    changed.data.0[0] ^= 1;
    assert_eq!(code(open(&changed)), FORGED);
    let renumbered = frames[2].clone().with_seq(9).with_iv(Bytes(frame_iv(1, 9).to_vec()));
    assert_eq!(code(open(&renumbered)), FORGED);
    let other_iv = frames[2].clone().with_iv(Bytes(frame_iv(1, 9).to_vec()));
    assert_eq!(code(open(&other_iv)), FORGED);
    let far = frames[2].clone().with_seq(LAST_SEQ).with_iv(Bytes(frame_iv(1, LAST_SEQ).to_vec()));
    assert_eq!(code(open(&far)), FORGED);
    let short = frames[2].clone().with_data(Bytes(vec![1; 15]));
    assert_eq!(code(open(&short)), FORGED);
    assert_eq!(open(&frames[2]).unwrap().0, b"2");
    assert_eq!(open(&frames[3]).unwrap().0, b"3");
}

#[test]
fn a_key_used_once_opens_one_text_and_seals_one() {
    let bench = bench();
    let (ours, theirs) = (
        bench.crypto.make(PHONE).unwrap(),
        bench.crypto.make(PHONE).unwrap(),
    );
    let once = |key, peer| {
        bench
            .crypto
            .agree(PHONE, &agree(key, peer, &[Use::Once]))
            .unwrap()[0]
    };
    let (here, there) = (once(ours.key, &theirs), once(theirs.key, &ours));
    let sealed = bench.sealed(here, "hello");
    assert_eq!(code(bench.crypto.seal(PHONE, seal(here, "again"))), "gone");
    let mut changed = sealed.clone();
    changed.data.0[0] ^= 1;
    assert_eq!(
        code(bench.crypto.open(PHONE, open(there, &changed))),
        FORGED
    );
    assert_eq!(
        bench.crypto.open(PHONE, open(there, &sealed)).unwrap().0,
        b"hello"
    );
    assert_eq!(code(bench.crypto.open(PHONE, open(there, &sealed))), "gone");
    assert_eq!(bench.sealed(there, "answer").iv.0.len(), 12);
}

#[test]
fn a_key_does_only_what_it_is_for() {
    let bench = bench();
    let (send, receive) = bench.two_ends();
    let private = bench.crypto.make(PHONE).unwrap();
    let frame = bench.sealed(send, "x");
    assert_eq!(
        code(bench.crypto.open(PHONE, open(send, &frame))),
        "bad-params"
    );
    assert_eq!(
        code(bench.crypto.seal(PHONE, seal(receive, "x"))),
        "bad-params"
    );
    assert_eq!(
        code(bench.crypto.seal(PHONE, seal(private.key, "x"))),
        "bad-params"
    );
    assert_eq!(code(bench.crypto.keep(PHONE, bench.crypto.run(PHONE), send, "send")), "bad-params");
    let sign = Sign::new().with_key(send).with_data(Bytes::default());
    assert_eq!(code(bench.crypto.sign(PHONE, &sign)), "bad-params");
    let with_a_session_key = agree(send, &private, &[Use::Once]);
    assert_eq!(
        code(bench.crypto.agree(PHONE, &with_a_session_key)),
        "bad-params"
    );
}

#[test]
fn numbered_keys_never_come_twice_from_the_same_agreement() {
    let bench = bench();
    let theirs = bench.crypto.make(SPY).unwrap();
    let ours = bench.crypto.make(PHONE).unwrap();
    let kept = bench.load("identity", true).unwrap().unwrap();
    for good_for in [TO_DESKTOP, TO_MOBILE] {
        let again = agree(kept.key, &theirs, &[Use::Once, good_for]);
        assert_eq!(code(bench.crypto.agree(PHONE, &again)), "bad-params");
    }
    let session = agree(ours.key, &theirs, &[TO_DESKTOP, TO_MOBILE]);
    let other = bench.crypto.make(PHONE).unwrap();
    let first_for_another_use = agree(other.key, &theirs, &[Use::Once]);
    assert!(bench.crypto.agree(PHONE, &first_for_another_use).is_ok());
    let then_numbered = agree(other.key, &theirs, &[TO_DESKTOP]);
    assert_eq!(code(bench.crypto.agree(PHONE, &then_numbered)), "gone");
    assert_eq!(bench.crypto.agree(PHONE, &session).unwrap().len(), 2);
    assert_eq!(code(bench.crypto.agree(PHONE, &session)), "gone");

    let room = bench.crypto.make(PHONE).unwrap();
    bench.crypto.keep(PHONE, bench.crypto.run(PHONE), room.key, "room").unwrap();
    let from_kept = agree(room.key, &theirs, &[TO_MOBILE]);
    assert_eq!(code(bench.crypto.agree(PHONE, &from_kept)), "bad-params");
    let once = agree(room.key, &theirs, &[Use::Once]);
    assert_eq!(bench.crypto.agree(PHONE, &once).unwrap().len(), 1);
}

#[test]
fn a_public_key_that_is_not_on_the_curve_is_refused() {
    let bench = bench();
    let ours = bench.crypto.make(PHONE).unwrap();
    let mut off = ours.public.0.clone();
    off[64] ^= 1;
    let mut compressed = ours.public.0[..33].to_vec();
    compressed[0] = 2 + (ours.public.0[64] & 1);
    let mut hybrid = ours.public.0.clone();
    hybrid[0] = 6 + (ours.public.0[64] & 1);
    for public in [
        off,
        compressed,
        hybrid,
        vec![],
        vec![0],
        vec![4; 65],
        [vec![4], vec![0; 64]].concat(),
    ] {
        let peer = Pair::new().with_key(0).with_public(Bytes(public));
        let before = bench.crypto.count(PHONE);
        assert_eq!(
            code(
                bench
                    .crypto
                    .agree(PHONE, &agree(ours.key, &peer, &[Use::Once]))
            ),
            "bad-params"
        );
        assert_eq!(bench.crypto.count(PHONE), before);
    }
}

#[test]
fn another_plugin_cannot_use_drop_or_keep_a_key() {
    let bench = bench();
    let (send, receive) = bench.two_ends();
    let private = bench.crypto.make(PHONE).unwrap();
    let frame = bench.sealed(send, "x");
    assert_eq!(code(bench.crypto.seal(SPY, seal(send, "x"))), "gone");
    assert_eq!(code(bench.crypto.open(SPY, open(receive, &frame))), "gone");
    assert_eq!(code(bench.crypto.keep(SPY, bench.crypto.run(SPY), private.key, "mine")), "gone");
    bench.crypto.forget(SPY, &[send, receive, private.key]);
    bench.crypto.end_run(SPY);
    bench.crypto.release(SPY);
    assert_eq!(bench.sealed(send, "y").seq, 1);
}

#[test]
fn when_a_run_ends_only_the_keys_it_holds_stay_and_the_numbers_go_on() {
    let bench = bench();
    let (send, receive) = bench.two_ends();
    let first = bench.sealed(send, "0");
    bench.crypto.open(PHONE, open(receive, &first)).unwrap();
    bench.crypto.hold(PHONE, vec![send, receive, 999]);
    let greeting = bench.agreed(&[Use::Once, TO_DESKTOP]);
    assert!(bench.crypto.count(PHONE) > 2);

    bench.crypto.end_run(PHONE);
    assert_eq!(bench.crypto.count(PHONE), 2);
    for lost in greeting {
        assert_eq!(code(bench.crypto.seal(PHONE, seal(lost, "x"))), "gone");
    }
    let next = bench.sealed(send, "1");
    assert_eq!(next.seq, 1);
    assert_eq!(
        code(bench.crypto.open(PHONE, open(receive, &first))),
        REPLAYED
    );
    assert_eq!(
        bench.crypto.open(PHONE, open(receive, &next)).unwrap().0,
        b"1"
    );

    bench.crypto.end_run(PHONE);
    assert_eq!(bench.crypto.count(PHONE), 2);
    bench.crypto.hold(PHONE, vec![receive]);
    bench.crypto.end_run(PHONE);
    assert_eq!(code(bench.crypto.seal(PHONE, seal(send, "2"))), "gone");
    bench.crypto.hold(PHONE, Vec::new());
    bench.crypto.end_run(PHONE);
    assert_eq!(bench.crypto.count(PHONE), 0);
}

#[test]
fn turning_the_plugin_off_drops_the_keys_it_holds_too() {
    let bench = bench();
    let (send, receive) = bench.two_ends();
    bench.crypto.hold(PHONE, vec![send, receive]);
    bench.crypto.release(PHONE);
    assert_eq!(bench.crypto.count(PHONE), 0);
    let later = bench.crypto.make(PHONE).unwrap();
    assert!(later.key > send.max(receive));
}

#[test]
fn a_key_asked_for_before_the_run_ended_is_neither_held_nor_kept_afterwards() {
    let bench = bench();
    let run = bench.crypto.run(PHONE);
    let made = bench.crypto.make(PHONE).unwrap();
    bench.crypto.purge(PHONE).unwrap();
    assert_eq!(
        code(bench.crypto.load(PHONE, run, "identity", true)),
        "gone"
    );
    assert_eq!(code(bench.crypto.keep(PHONE, run, made.key, "room")), "gone");
    assert_eq!(code(bench.crypto.erase(PHONE, run, "room")), "gone");
    assert_eq!(bench.crypto.count(PHONE), 0);
    assert!(bench.vault.entries().is_empty());
}

#[test]
fn load_create_stops_without_writing_an_orphan_key_if_released_during_read() {
    let folder = TestDir::new("crypto-orphan");
    let kept = MemoryVault::default();
    let (asked, asks) = mpsc::channel();
    let (answer, answers) = mpsc::channel();
    let vault = Arc::new(Asks {
        kept,
        asked: Mutex::new(asked),
        answers: Mutex::new(answers),
    });
    let secrets = Secrets::new(vault.clone(), folder.path(), RELEASE_SPACE, Arc::new(|_| {}));
    let crypto = Crypto::new(secrets);
    let run = crypto.run(PHONE);
    let handle = {
        let crypto = crypto.clone();
        std::thread::spawn(move || crypto.load(PHONE, run, "identity", true))
    };
    asks.recv().unwrap();
    crypto.release(PHONE);
    answer.send(true).unwrap();
    assert_eq!(code(handle.join().unwrap()), "gone");
    assert!(vault.kept.entries().is_empty());
}

#[derive(Default)]
struct Heard(Mutex<Vec<String>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl Hears for Heard {
    fn opened(&self, plugin: &str, key: u64, peers: &[Vec<u8>], plain: &[u8]) {
        let peers: Vec<u8> = peers.iter().map(|peer| peer[1]).collect();
        let plain = String::from_utf8_lossy(plain);
        let line = format!("opened {plugin} {key} {peers:?} {plain}");
        self.0.lock().unwrap().push(line);
    }

    fn dropped(&self, plugin: &str, keys: &[u64]) {
        self.0
            .lock()
            .unwrap()
            .push(format!("dropped {plugin} {keys:?}"));
    }

    fn stopped(&self, plugin: &str) {
        self.0.lock().unwrap().push(format!("stopped {plugin}"));
    }
}

#[test]
fn whoever_listens_hears_only_numbered_frames_with_the_keys_a_fresh_one_was_agreed_with() {
    let heard = Arc::new(Heard::default());
    let crypto = Crypto::heard_by(bench().secrets, Some(heard.clone()));
    let make = || crypto.make(PHONE).unwrap();
    let (fresh, once, lasting, kept) = (make(), make(), make(), make());
    crypto.keep(PHONE, crypto.run(PHONE), kept.key, "identity").unwrap();
    let with = |key: u64, peer: &Pair| With::new().with_key(key).with_peer(peer.public.clone());
    let agree = |with: Vec<With>, keys: Vec<Use>| {
        let agree = Agree::new()
            .with_with(with)
            .with_salt(Bytes(b"salt".to_vec()))
            .with_info("info".to_owned())
            .with_keys(keys);
        crypto.agree(PHONE, &agree).unwrap()
    };
    let one = |peer: &Pair| peer.public.0[1];
    let mine = agree(
        vec![
            with(fresh.key, &once),
            with(kept.key, &once),
            with(fresh.key, &lasting),
        ],
        vec![TO_DESKTOP],
    )[0];
    let theirs = agree(
        vec![
            with(once.key, &fresh),
            with(once.key, &kept),
            with(lasting.key, &fresh),
        ],
        vec![Use::Send { prefix: 1 }],
    )[0];
    assert_eq!(heard.take(), Vec::<String>::new());
    let sealed = crypto.seal(PHONE, seal(theirs, "a tap")).unwrap();
    crypto.open(PHONE, open(mine, &sealed)).unwrap();
    let peers = [one(&once), one(&lasting)];
    assert_eq!(
        heard.take(),
        [format!("opened {PHONE} {mine} {peers:?} a tap")]
    );
    let again = code(crypto.open(PHONE, open(mine, &sealed)));
    assert_eq!(again, REPLAYED);
    let mut broken = crypto.seal(PHONE, seal(theirs, "a tap")).unwrap();
    broken.data.0[0] ^= 1;
    assert_eq!(code(crypto.open(PHONE, open(mine, &broken))), FORGED);
    assert_eq!(heard.take(), Vec::<String>::new());

    let lasting_only = |peer: &Pair| agree(vec![with(kept.key, peer)], vec![Use::Once, Use::Once]);
    let used_once = lasting_only(&kept)[0];
    let sealed = crypto.seal(PHONE, seal(used_once, "a greeting")).unwrap();
    crypto.open(PHONE, open(used_once, &sealed)).unwrap();
    assert_eq!(
        heard.take(),
        [format!("opened {PHONE} {used_once} [] a greeting")]
    );

    crypto.hold(PHONE, vec![mine]);
    crypto.end_run(PHONE);
    assert_eq!(crypto.count(PHONE), 1);
    crypto.forget(PHONE, &[mine]);
    crypto.release(PHONE);
    assert_eq!(
        heard.take(),
        [
            format!("stopped {PHONE}"),
            format!("dropped {PHONE} [{mine}]"),
            format!("stopped {PHONE}")
        ]
    );
}

mod limits;
