use std::sync::Arc;

use app_system_base::{contract::Caller, oneshot, test_dir::TestDir, trace::Tracer};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{
    Check, Crypto as _, PIECE, Passphrase, Stage, Unwrap, Wrap, XOpen, XSeal,
};
use serde_json::{Value, json};

use crate::{
    crypto::{Crypto, service::CryptoService},
    secrets::{MemoryVault, RELEASE_SPACE, Secrets},
};

const SYNC: &str = "@test/sync";
const SPY: &str = "@test/spy";
const WRAP_AAD: &str = "fuyu-sync/meta.json:wrap:v1";

fn crypto() -> (Crypto, TestDir) {
    let folder = TestDir::new("secretbox");
    let silent: Tracer = Arc::new(|_| {});
    let vault = Arc::new(MemoryVault::default());
    (Crypto::new(Secrets::new(vault, folder.path(), RELEASE_SPACE, silent)), folder)
}

fn asked(passphrase: &str) -> Passphrase {
    Passphrase {
        passphrase: passphrase.into(),
        salt: Bytes(vec![0x11; 16]),
        memory_kib: 8_192,
        iterations: 1,
        parallelism: 1,
    }
}

#[test]
fn what_the_old_app_wrapped_and_sealed_opens_without_the_key_leaving() {
    let sample: Value = serde_json::from_str(include_str!("../samples/old-sync.json")).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let bytes = |value: &Value| Bytes(STANDARD.decode(text(value)).unwrap());
    let (meta, envelope) = (&sample["meta"], &sample["envelope"]);
    let number = |name: &str| u32::try_from(meta["kdf"][name].as_u64().unwrap()).unwrap();
    let typed = text(&sample["passphrase"]);
    let old = Passphrase {
        passphrase: typed.trim().into(),
        salt: bytes(&meta["kdf"]["salt"]),
        memory_kib: number("memoryKib"),
        iterations: number("iterations"),
        parallelism: number("parallelism"),
    };

    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let with = crypto.derive_passphrase(SYNC, run, old.clone()).unwrap();
    let unwrap = Unwrap {
        with,
        nonce: bytes(&meta["wrappedKey"]["nonce"]),
        aad: WRAP_AAD.into(),
        data: bytes(&meta["wrappedKey"]["ciphertext"]),
    };
    let key = crypto.unwrap(SYNC, &unwrap).unwrap();
    let check = |key| {
        let asked = Check { key, domain: "fuyu-sync-key-check-v1:".into() };
        let value = crypto.check_value(SYNC, &asked).unwrap().0;
        value.iter().map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    assert_eq!(check(key), text(&meta["keyCheck"]));
    let recovery = text(&sample["recoveryKey"]);
    assert_eq!(crypto.export_recovery(SYNC, key).unwrap(), recovery);
    assert_eq!(check(crypto.import_recovery(SYNC, recovery).unwrap()), check(key));

    let open = XOpen {
        key,
        nonce: bytes(&envelope["nonce"]),
        aad: format!("fuyu-sync:v1:1:{}", text(&sample["path"])),
        data: bytes(&envelope["ciphertext"]),
        job: 0,
    };
    assert_eq!(crypto.xopen(SYNC, open.clone()).unwrap().data.0, text(&sample["plain"]).as_bytes());
    assert!(crypto.xopen(SPY, open.clone()).is_err());
    let mut tampered = open.clone();
    tampered.data.0[0] ^= 1;
    assert!(crypto.xopen(SYNC, tampered).is_err());
    let moved = XOpen { aad: "fuyu-sync:v1:1:devices/other/todos.json".into(), ..open };
    assert!(crypto.xopen(SYNC, moved).is_err());

    let other = Passphrase { passphrase: "wrong-passphrase-here".into(), ..old };
    let wrong = crypto.derive_passphrase(SYNC, run, other).unwrap();
    assert!(crypto.unwrap(SYNC, &Unwrap { with: wrong, ..unwrap.clone() }).is_err());
    let as_data =
        XOpen { key: with, nonce: unwrap.nonce, aad: unwrap.aad, data: unwrap.data, job: 0 };
    assert!(crypto.xopen(SYNC, as_data).is_err(), "a wrapper must not open");
}

#[test]
#[ignore = "writes a sample for the old app's code to read back"]
fn a_sample_for_the_old_app() {
    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let typed = "interop passphrase 新版";
    let asked = Passphrase {
        passphrase: typed.into(),
        salt: Bytes(vec![0x5a; 16]),
        memory_kib: 64 * 1024,
        iterations: 3,
        parallelism: 1,
    };
    let with = crypto.derive_passphrase(SYNC, run, asked).unwrap();
    let key = crypto.make_secret(SYNC).unwrap();
    let wrapped = crypto.wrap(SYNC, &Wrap { key, with, aad: WRAP_AAD.into() }).unwrap();
    let path = "devices/deva000000000001/todos.json";
    let plain = r#"{"hello":"from the new app"}"#;
    let aad = format!("fuyu-sync:v1:1:{path}");
    let seal = XSeal { key, aad, data: Bytes(plain.as_bytes().to_vec()), job: 0 };
    let sealed = crypto.xseal(SYNC, seal).unwrap();
    let asked = Check { key, domain: "fuyu-sync-key-check-v1:".into() };
    let check: String = crypto
        .check_value(SYNC, &asked)
        .unwrap()
        .0
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let b64 = |bytes: &Bytes| STANDARD.encode(&bytes.0);
    let sample = json!({
        "passphrase": typed,
        "meta": {
            "version": 1,
            "kdf": {
                "algorithm": "argon2id",
                "memoryKib": 65536,
                "iterations": 3,
                "parallelism": 1,
                "salt": b64(&Bytes(vec![0x5a; 16])),
            },
            "wrappedKey": { "nonce": b64(&wrapped.nonce), "ciphertext": b64(&wrapped.data) },
            "keyCheck": check,
        },
        "plain": plain,
        "envelope": {
            "fuyuEncrypted": 1,
            "schemaVersion": 1,
            "nonce": b64(&sealed.nonce),
            "ciphertext": b64(&sealed.data),
        },
    });
    std::fs::write(std::env::var("NEW_SAMPLE").unwrap(), sample.to_string()).unwrap();
}

#[test]
fn a_secret_is_wrapped_kept_and_typed_back_as_the_same_key() {
    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let key = crypto.make_secret(SYNC).unwrap();
    let check = |key| {
        let asked = Check { key, domain: "fuyu-sync-key-check-v1:".into() };
        crypto.check_value(SYNC, &asked).unwrap()
    };
    let same = check(key);

    let with = crypto.derive_passphrase(SYNC, run, asked("correct-horse-battery")).unwrap();
    let wrapped = crypto.wrap(SYNC, &Wrap { key, with, aad: WRAP_AAD.into() }).unwrap();
    let unwrap = Unwrap {
        with,
        nonce: wrapped.nonce,
        aad: WRAP_AAD.into(),
        data: wrapped.data,
    };
    assert_eq!(check(crypto.unwrap(SYNC, &unwrap).unwrap()), same);
    assert!(crypto.wrap(SYNC, &Wrap { key: with, with, aad: String::new() }).is_err());

    crypto.keep(SYNC, key, "data-key").unwrap();
    let loaded = crypto.load_secret(SYNC, run, "data-key").unwrap().unwrap();
    assert_eq!(check(loaded), same);
    assert!(crypto.load_secret(SPY, crypto.run(SPY), "data-key").unwrap().is_none());

    let written = crypto.export_recovery(SYNC, key).unwrap();
    assert!(written.starts_with("FUYU-") && written.split('-').count() == 9);
    let messy = written.to_lowercase().replace('-', "  ");
    assert_eq!(check(crypto.import_recovery(SYNC, messy).unwrap()), same);
    let mut typo: Vec<char> = written.chars().collect();
    let at = typo.len() - 2;
    typo[at] = if typo[at] == 'A' { 'B' } else { 'A' };
    assert!(crypto.import_recovery(SYNC, typo.into_iter().collect()).is_err());

    let seal = XSeal { key, aad: "x".into(), data: Bytes(b"hello".to_vec()), job: 0 };
    assert_ne!(crypto.xseal(SYNC, seal.clone()).unwrap().nonce, crypto.xseal(SYNC, seal).unwrap().nonce);
}

#[test]
fn a_passphrase_cannot_ask_for_more_than_the_host_gives() {
    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let heavy = Passphrase { memory_kib: 64 * 1024 + 1, ..asked("correct-horse-battery") };
    assert!(crypto.derive_passphrase(SYNC, run, heavy).is_err());
    let slow = Passphrase { iterations: 11, ..asked("correct-horse-battery") };
    assert!(crypto.derive_passphrase(SYNC, run, slow).is_err());
    let weak = Passphrase { memory_kib: 8_192 - 1, ..asked("correct-horse-battery") };
    assert!(crypto.derive_passphrase(SYNC, run, weak).is_err());
    assert_eq!(crypto.count(SYNC), 0);
}

#[test]
fn a_changed_box_a_changed_binding_and_a_wrong_length_nonce_are_all_refused() {
    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let key = crypto.make_secret(SYNC).unwrap();
    let with = crypto.derive_passphrase(SYNC, run, asked("correct-horse-battery")).unwrap();
    let wrapped = crypto.wrap(SYNC, &Wrap { key, with, aad: WRAP_AAD.into() }).unwrap();
    let seal = XSeal { key, aad: "x".into(), data: Bytes(b"hello".to_vec()), job: 0 };
    let sealed = crypto.xseal(SYNC, seal).unwrap();
    let unwrap = Unwrap { with, nonce: wrapped.nonce, aad: WRAP_AAD.into(), data: wrapped.data };
    let open = XOpen { key, nonce: sealed.nonce, aad: "x".into(), data: sealed.data, job: 0 };
    let held = crypto.count(SYNC);

    for at in [0, unwrap.data.0.len() - 1] {
        let mut changed = unwrap.clone();
        changed.data.0[at] ^= 1;
        assert!(crypto.unwrap(SYNC, &changed).is_err());
    }
    for at in [0, open.data.0.len() - 1] {
        let mut changed = open.clone();
        changed.data.0[at] ^= 1;
        assert!(crypto.xopen(SYNC, changed).is_err());
    }
    assert!(crypto.unwrap(SYNC, &Unwrap { aad: "other".into(), ..unwrap.clone() }).is_err());
    assert!(crypto.xopen(SYNC, XOpen { aad: "other".into(), ..open.clone() }).is_err());
    for length in [0, 12, 23, 25] {
        let nonce = Bytes(vec![0; length]);
        assert!(crypto.unwrap(SYNC, &Unwrap { nonce: nonce.clone(), ..unwrap.clone() }).is_err());
        assert!(crypto.xopen(SYNC, XOpen { nonce, ..open.clone() }).is_err());
    }
    assert_eq!(crypto.count(SYNC), held, "a refusal hands out no key");
    assert!(crypto.unwrap(SYNC, &unwrap).is_ok() && crypto.xopen(SYNC, open).is_ok());
}

#[test]
fn the_recovery_key_is_written_out_only_after_the_person_clicked() {
    let (crypto, _folder) = crypto();
    let key = crypto.make_secret(SYNC).unwrap();
    let service = CryptoService(crypto);
    let caller = Caller::of(&Arc::from(SYNC));
    let asked = oneshot::wait(service.export_recovery(caller.clone(), key));
    assert!(asked.is_err());
    let clicked = Caller { by_user: true, ..caller };
    let written = oneshot::wait(service.export_recovery(clicked, key)).unwrap();
    assert!(written.starts_with("FUYU-"));
}

#[test]
fn turning_off_drops_the_keys_in_memory_and_removing_the_plugin_drops_the_kept_one() {
    let (crypto, _folder) = crypto();
    let key = crypto.make_secret(SYNC).unwrap();
    crypto.keep(SYNC, key, "data-key").unwrap();
    let run = crypto.run(SYNC);
    let with = crypto.derive_passphrase(SYNC, run, asked("correct-horse")).unwrap();

    crypto.release(SYNC);
    assert_eq!(crypto.count(SYNC), 0);
    for lost in [key, with] {
        assert!(crypto.export_recovery(SYNC, lost).is_err());
    }
    let run = crypto.run(SYNC);
    assert!(crypto.load_secret(SYNC, run, "data-key").unwrap().is_some(), "kept for later");

    crypto.purge(SYNC).unwrap();
    assert_eq!(crypto.count(SYNC), 0);
    let run = crypto.run(SYNC);
    assert!(crypto.load_secret(SYNC, run, "data-key").unwrap().is_none());
}

#[test]
fn something_longer_than_a_message_goes_in_and_comes_out_in_pieces() {
    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let key = crypto.make_secret(SYNC).unwrap();
    let plain: Vec<u8> = (0..2 * PIECE + 7).map(|at| (at % 251) as u8).collect();
    let feed = |data: &[u8]| {
        let mut job = 0;
        let mut pieces = data.chunks(PIECE).peekable();
        while let Some(piece) = pieces.next() {
            if pieces.peek().is_none() {
                return (job, Bytes(piece.to_vec()));
            }
            let stage = Stage { job, data: Bytes(piece.to_vec()) };
            job = crypto.stage(SYNC, run, stage).unwrap();
        }
        (job, Bytes(Vec::new()))
    };
    let drain = |first: Bytes, job: u64, rest: u64| {
        let mut all = first.0;
        let whole = all.len() + usize::try_from(rest).unwrap();
        while all.len() < whole {
            all.extend(crypto.fetch(SYNC, job).unwrap().0);
        }
        all
    };

    let (job, last) = feed(&plain);
    let sealed = crypto.xseal(SYNC, XSeal { key, aad: "x".into(), data: last, job }).unwrap();
    assert_eq!(sealed.data.0.len(), PIECE);
    assert!(crypto.fetch(SPY, sealed.job).is_err());
    let data = drain(sealed.data, sealed.job, sealed.rest);
    assert!(crypto.fetch(SYNC, sealed.job).is_err(), "taken once");

    let (job, last) = feed(&data);
    let open = XOpen { key, nonce: sealed.nonce, aad: "x".into(), data: last, job };
    let opened = crypto.xopen(SYNC, open).unwrap();
    assert_eq!(drain(opened.data, opened.job, opened.rest), plain);

    let waiting = crypto.stage(SYNC, run, Stage { job: 0, data: Bytes(vec![1]) }).unwrap();
    crypto.end_run(SYNC);
    assert!(crypto.fetch(SYNC, waiting).is_err(), "a run takes its pieces with it");
}

#[test]
fn a_data_key_is_wrapped_only_after_the_person_clicked() {
    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let key = crypto.make_secret(SYNC).unwrap();
    let with = crypto.derive_passphrase(SYNC, run, asked("correct-horse-battery")).unwrap();
    let service = CryptoService(crypto);
    let caller = Caller::of(&Arc::from(SYNC));
    let wrap = Wrap { key, with, aad: WRAP_AAD.into() };
    assert!(oneshot::wait(service.wrap_secret(caller.clone(), wrap.clone())).is_err());
    let clicked = Caller { by_user: true, ..caller };
    assert!(oneshot::wait(service.wrap_secret(clicked, wrap)).is_ok());
}

#[test]
fn pieces_added_to_what_is_waiting_count_toward_the_total() {
    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let put = |job, length| {
        let data = Bytes(vec![0; length]);
        crypto.stage(SYNC, run, fuyu_system_machine::crypto::Stage { job, data })
    };
    let most = fuyu_system_machine::crypto::MAX_SEALED;
    put(0, most).unwrap();
    let small = put(0, 1).unwrap();
    put(0, most - 1).unwrap();
    assert!(put(small, 1).is_err());
}
