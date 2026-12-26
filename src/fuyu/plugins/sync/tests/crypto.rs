use std::{
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_plugin::api::Contract;
use fuyu_system_machine::crypto::{FakeCrypto, PIECE};
use sync::{
    crypto::{
        CryptoError, EncryptionMeta, KdfStrength, Keys, file_aad,
    },
    services,
};

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fake answers at once"),
    }
}

fn assert_part_of<Slim: Contract, Whole: Contract>() {
    assert_eq!(Slim::NAME, Whole::NAME);
    for method in Slim::METHODS {
        assert!(
            Whole::METHODS.contains(method),
            "{} has no method {method}",
            Whole::NAME
        );
        let waits = |all: &[(&str, u32)]| {
            all.iter()
                .find(|(name, _)| name == method)
                .map(|(_, secs)| *secs)
        };
        assert_eq!(
            waits(Slim::WITHIN),
            waits(Whole::WITHIN),
            "{} {method}",
            Whole::NAME
        );
    }
    for event in Slim::EVENTS {
        assert!(
            Whole::EVENTS.contains(event),
            "{} has no event {event}",
            Whole::NAME
        );
    }
}

#[test]
fn every_slim_service_matches_sdk_contract() {
    assert_part_of::<services::SecretsV1, fuyu_system_machine::secrets::SecretsV1>();
    assert_part_of::<services::FsV1, fuyu_system_data::fs::FsV1>();
    assert_part_of::<services::ClipboardV1, fuyu_system_input::clipboard::ClipboardV1>();
    assert_part_of::<services::LegacyV1, fuyu_system_legacy::LegacyV1>();
    assert_part_of::<services::SnippetsV1, fuyu_contracts_clipboard::snippets::SnippetsV1>();
    assert_part_of::<services::HistoryV1, fuyu_contracts_clipboard::HistoryV1>();
    assert_part_of::<services::IslandV1, fuyu_contracts_island::IslandV1>();
    assert_part_of::<services::TimerV1, fuyu_system_base::timer::TimerV1>();
    assert_part_of::<services::NetV1, fuyu_system_net::net::NetV1>();
    assert_part_of::<services::PowerV1, fuyu_system_machine::power::PowerV1>();
    assert_part_of::<services::ShellIntegrationV1, fuyu_system_integration::shell::ShellIntegrationV1>();
}

fn cost() -> KdfStrength {
    KdfStrength { memory_kib: 8_192, iterations: 1, parallelism: 1 }
}

#[test]
fn a_passphrase_or_the_recovery_key_gets_the_same_data_key_back() {
    let host = Arc::new(FakeCrypto::default());
    let keys = Keys::new(host.clone());
    let key = now(keys.generate()).unwrap();
    assert_eq!(
        now(keys.wrap(&key, "short", cost())),
        Err(CryptoError::PassphraseTooShort)
    );
    let meta = now(keys.wrap(&key, "  correct-horse-battery  ", cost())).unwrap();
    assert_eq!(meta.key_id().len(), 12);
    let again = now(keys.unwrap(&meta, "correct-horse-battery")).unwrap();
    assert_eq!(again.key_check(), key.key_check());
    let recovery = now(keys.recovery(&key)).unwrap();
    assert_eq!(now(keys.unwrap(&meta, &recovery)).unwrap().key_check(), key.key_check());
    assert_eq!(
        now(keys.unwrap(&meta, "wrong-passphrase-attempt")),
        Err(CryptoError::BadPassphrase)
    );

    let mut newer = meta.clone();
    newer.version = 2;
    assert_eq!(now(keys.unwrap(&newer, "correct-horse-battery")), Err(CryptoError::NewerVersion));
    let mut greedy = meta.clone();
    greedy.kdf.memory_kib = 65_537;
    assert_eq!(now(keys.unwrap(&greedy, "correct-horse-battery")), Err(CryptoError::TooCostly));
    assert!(now(keys.unwrap(&greedy, &recovery)).is_ok());
    greedy.kdf.memory_kib = 8_191;
    assert_eq!(now(keys.unwrap(&greedy, "correct-horse-battery")), Err(CryptoError::InvalidMeta));

    now(keys.keep(&key)).unwrap();
    now(keys.release());
    assert_eq!(host.count(), 0, "every number is given back");
    let loaded = now(keys.load()).unwrap().expect("kept");
    assert_eq!(loaded.key_check(), key.key_check());
    now(keys.erase()).unwrap();
    assert!(now(keys.load()).unwrap().is_none());
}

#[test]
fn a_file_is_sealed_to_its_path_and_long_ones_go_in_pieces() {
    let keys = Keys::new(Arc::new(FakeCrypto::default()));
    let key = now(keys.generate()).unwrap();
    let path = "devices/deva000000000001/todos.json";
    for length in [3, 2 * PIECE + 5] {
        let plain: Vec<u8> = (0..length).map(|at| (at % 251) as u8).collect();
        let sealed = now(keys.seal(&key, path, 1, &plain)).unwrap();
        let envelope: serde_json::Value = serde_json::from_slice(&sealed).unwrap();
        assert_eq!(envelope["fuyuEncrypted"], 1);
        assert_eq!(envelope["schemaVersion"], 1);
        assert_eq!(now(keys.open(&key, path, &sealed)).unwrap(), plain);
        assert!(now(keys.open(&key, "devices/devb/todos.json", &sealed)).is_err());
    }
}

#[test]
fn the_old_header_is_read_and_the_file_binding_is_unchanged() {
    let meta: EncryptionMeta = serde_json::from_str(
        r#"{"version":1,"kdf":{"algorithm":"argon2id","memoryKib":65536,"iterations":3,
        "parallelism":1,"salt":"c2FsdHNhbHRzYWx0c2FsdA=="},
        "wrappedKey":{"nonce":"bm9uY2U=","ciphertext":"Y2lwaGVy"},"keyCheck":"0123456789abcdef"}"#,
    )
    .unwrap();
    assert_eq!(meta.kdf.memory_kib, 65_536);
    assert_eq!(meta.wrapped_key.ciphertext, "Y2lwaGVy");
    assert_eq!(file_aad("a/b.json", 1), "fuyu-sync:v1:1:a/b.json");
    assert_eq!(sync::crypto::WRAP_AAD, "fuyu-sync/meta.json:wrap:v1");
}
