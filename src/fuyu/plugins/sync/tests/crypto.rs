use fuyu_plugin::api::Contract;
use sync::{
    crypto::{
        ARGON2_ITERATIONS, ARGON2_MEMORY_KIB, ARGON2_PARALLELISM, CryptoError, DataKey,
        EncryptionMeta, argon2id_hash, open_bytes, seal_bytes, unwrap_with_secret, wrap_data_key,
        wrap_data_key_deterministic, xchacha20_poly1305_decrypt, xchacha20_poly1305_encrypt,
    },
    services,
};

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
    assert_part_of::<services::TodosV1, fuyu_contracts_planner::todos::TodosV1>();
    assert_part_of::<services::NotesV1, fuyu_contracts_planner::notes::NotesV1>();
    assert_part_of::<services::SnippetsV1, fuyu_contracts_clipboard::snippets::SnippetsV1>();
    assert_part_of::<services::HistoryV1, fuyu_contracts_clipboard::HistoryV1>();
    assert_part_of::<services::IslandV1, fuyu_contracts_island::IslandV1>();
    assert_part_of::<services::TimerV1, fuyu_system_base::timer::TimerV1>();
    assert_part_of::<services::NetV1, fuyu_system_net::net::NetV1>();
    assert_part_of::<services::PowerV1, fuyu_system_machine::power::PowerV1>();
    assert_part_of::<services::ShellIntegrationV1, fuyu_system_integration::shell::ShellIntegrationV1>();
}

fn decode_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn xchacha20_poly1305_draft_irtf_cfrg_vector_and_authentication() {
    let key: [u8; 32] = decode_hex(
        "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
    )
    .try_into()
    .unwrap();
    let nonce: [u8; 24] = decode_hex("404142434445464748494a4b4c4d4e4f5051525354555657")
        .try_into()
        .unwrap();
    let aad = decode_hex("50515253c0c1c2c3c4c5c6c7");
    let plaintext = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";

    let encrypted = xchacha20_poly1305_encrypt(&key, &nonce, &aad, plaintext);
    let expected = decode_hex(
        "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b4522f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff921f9664c97637da9768812f615c68b13b52ec0875924c1c7987947deafd8780acf49",
    );
    assert_eq!(encrypted, expected);

    let decrypted = xchacha20_poly1305_decrypt(&key, &nonce, &aad, &encrypted).unwrap();
    assert_eq!(decrypted, plaintext);

    let mut bad_ct = encrypted.clone();
    bad_ct[0] ^= 1;
    assert!(xchacha20_poly1305_decrypt(&key, &nonce, &aad, &bad_ct).is_none());
    assert!(xchacha20_poly1305_decrypt(&key, &nonce, b"wrong-aad", &encrypted).is_none());
}

#[test]
fn rfc9106_argon2id_v13_test_vector() {
    let password = [0x01u8; 32];
    let salt = [0x02u8; 16];
    let secret = [0x03u8; 8];
    let ad = [0x04u8; 12];
    let mut tag = [0u8; 32];
    argon2id_hash(&password, &salt, &secret, &ad, 32, 3, 4, &mut tag).unwrap();
    let expected = decode_hex("0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
    assert_eq!(tag.as_slice(), expected.as_slice());
}

#[test]
fn legacy_64mib_wrap_unwrap_recovery_key_and_envelope_compatibility() {
    let raw_key = [0x42u8; 32];
    let key = DataKey::from_bytes(raw_key);
    assert!(!format!("{key:?}").contains("4242"));

    let hex = key.to_hex();
    assert_eq!(DataKey::from_hex(&hex).unwrap(), key);
    assert!(DataKey::from_hex("zzzz").is_none());
    assert!(DataKey::from_hex(&format!("{}é", &hex[..62])).is_none());

    let rk = key.to_recovery_key();
    assert!(rk.starts_with("FUYU-"));
    assert_eq!(rk.split('-').count(), 9);
    assert_eq!(DataKey::from_recovery_key(&rk).unwrap(), key);
    let messy_rk = rk.to_lowercase().replace('-', "  ");
    assert_eq!(DataKey::from_recovery_key(&messy_rk).unwrap(), key);

    let mut typo_rk: Vec<char> = rk.chars().collect();
    let pos = typo_rk.len() - 2;
    typo_rk[pos] = if typo_rk[pos] == 'A' { 'B' } else { 'A' };
    let typo_str: String = typo_rk.into_iter().collect();
    assert!(DataKey::from_recovery_key(&typo_str).is_none());

    assert_eq!(
        wrap_data_key(&key, "short"),
        Err(CryptoError::PassphraseTooShort)
    );

    let meta = wrap_data_key(&key, "correct-horse-battery-staple").unwrap();
    assert_eq!(meta.version, 1);
    assert_eq!(meta.kdf.algorithm, "argon2id");
    assert_eq!(meta.kdf.memory_kib, ARGON2_MEMORY_KIB);
    assert_eq!(meta.kdf.iterations, ARGON2_ITERATIONS);
    assert_eq!(meta.kdf.parallelism, ARGON2_PARALLELISM);
    assert_eq!(meta.key_id().len(), 12);

    let unwrapped_by_rk = unwrap_with_secret(&meta, &rk).unwrap();
    assert_eq!(unwrapped_by_rk, key);

    let salt = [0x11u8; 16];
    let nonce = [0x22u8; 24];
    let fast_meta =
        wrap_data_key_deterministic(&key, "correct-horse-battery", 8_192, 1, 1, &salt, &nonce)
            .unwrap();
    assert_eq!(
        unwrap_with_secret(&fast_meta, "correct-horse-battery").unwrap(),
        key
    );
    assert_eq!(
        unwrap_with_secret(&fast_meta, "wrong-passphrase-attempt"),
        Err(CryptoError::BadPassphrase)
    );

    let mut future_meta: EncryptionMeta = fast_meta.clone();
    future_meta.version = 2;
    assert_eq!(
        unwrap_with_secret(&future_meta, "correct-horse-battery"),
        Err(CryptoError::NewerVersion)
    );

    let path = "fuyu-sync/devices/a1b2c3d4e5f60718/todos.json";
    let plain = br#"{"schemaVersion":1,"category":"todos","deviceId":"a1b2c3d4e5f60718"}"#;
    let sealed = seal_bytes(&key, path, 1, plain).unwrap();
    let sealed_json: serde_json::Value = serde_json::from_slice(&sealed).unwrap();
    assert_eq!(sealed_json["fuyuEncrypted"], 1);
    assert_eq!(sealed_json["schemaVersion"], 1);

    let opened = open_bytes(&key, path, &sealed).unwrap();
    assert_eq!(opened, plain);
    assert!(open_bytes(&key, "fuyu-sync/devices/other/todos.json", &sealed).is_err());

    let mut wrong_ver = sealed_json;
    wrong_ver["schemaVersion"] = serde_json::json!(2);
    let tampered = serde_json::to_vec(&wrong_ver).unwrap();
    assert!(open_bytes(&key, path, &tampered).is_err());
}
