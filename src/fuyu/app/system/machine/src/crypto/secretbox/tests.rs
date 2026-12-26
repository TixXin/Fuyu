use std::sync::Arc;

use app_system_base::{test_dir::TestDir, trace::Tracer};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{Check, Passphrase, Unwrap, Wrap, XOpen, XSeal};

use crate::{
    crypto::Crypto,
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

fn old_app_seal(key: &[u8], nonce: &[u8; 24], aad: &str, data: &[u8]) -> Vec<u8> {
    let payload = Payload { msg: data, aad: aad.as_bytes() };
    XChaCha20Poly1305::new_from_slice(key)
        .unwrap()
        .encrypt(XNonce::from_slice(nonce), payload)
        .unwrap()
}

#[test]
fn what_the_old_app_wrapped_and_sealed_opens_without_the_key_leaving() {
    let data_key = [0x42; 32];
    let mut wrapping = [0; 32];
    let params = Params::new(8_192, 1, 1, Some(32)).unwrap();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(b"correct-horse-battery", &[0x11; 16], &mut wrapping)
        .unwrap();
    let wrapped = old_app_seal(&wrapping, &[0x22; 24], WRAP_AAD, &data_key);
    let file = old_app_seal(&data_key, &[0x33; 24], "fuyu-sync:v1:1:a.json", b"{}");

    let (crypto, _folder) = crypto();
    let run = crypto.run(SYNC);
    let with = crypto.derive_passphrase(SYNC, run, asked("correct-horse-battery")).unwrap();
    let unwrap = Unwrap {
        with,
        nonce: Bytes(vec![0x22; 24]),
        aad: WRAP_AAD.into(),
        data: Bytes(wrapped),
    };
    let key = crypto.unwrap(SYNC, &unwrap).unwrap();
    let open = XOpen {
        key,
        nonce: Bytes(vec![0x33; 24]),
        aad: "fuyu-sync:v1:1:a.json".into(),
        data: Bytes(file),
    };
    assert_eq!(crypto.xopen(SYNC, open.clone()).unwrap().0, b"{}");
    assert!(crypto.xopen(SPY, open.clone()).is_err());

    let wrong = crypto.derive_passphrase(SYNC, run, asked("wrong-passphrase-here")).unwrap();
    assert!(crypto.unwrap(SYNC, &Unwrap { with: wrong, ..unwrap.clone() }).is_err());
    let as_data = XOpen { key: with, nonce: unwrap.nonce, aad: unwrap.aad, data: unwrap.data };
    assert!(crypto.xopen(SYNC, as_data).is_err(), "a wrapper must not open");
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

    let seal = XSeal { key, aad: "x".into(), data: Bytes(b"hello".to_vec()) };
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
    assert_eq!(crypto.count(SYNC), 0);
}
