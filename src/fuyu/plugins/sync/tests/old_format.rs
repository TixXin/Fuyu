use argon2::{Algorithm, Argon2, Params, Version};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use sync::crypto::{DataKey, EncryptionMeta, open_bytes, seal_bytes, unwrap_with_secret};

const PASSPHRASE: &str = "interop passphrase 旧版";
const PATH: &str = "devices/deva000000000001/todos.json";
const PLAIN: &[u8] = br#"{"hello":"from the old app"}"#;

fn old_cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.into())
}

fn old_seal(key: &[u8; 32], nonce: &[u8; 24], aad: &[u8], msg: &[u8]) -> Vec<u8> {
    old_cipher(key)
        .encrypt(XNonce::from_slice(nonce), Payload { msg, aad })
        .unwrap()
}

#[test]
fn what_the_old_app_wrote_opens_and_what_we_write_it_can_open() {
    let data = [0x55u8; 32];
    let salt = [7u8; 16];
    let wrap_nonce = [9u8; 24];
    let params = Params::new(65_536, 3, 1, Some(32)).unwrap();
    let mut kek = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(PASSPHRASE.as_bytes(), &salt, &mut kek)
        .unwrap();
    let wrapped = old_seal(&kek, &wrap_nonce, b"fuyu-sync/meta.json:wrap:v1", &data);
    let mut check = Sha256::new();
    check.update(b"fuyu-sync-key-check-v1:");
    check.update(data);
    let key_check: String = check
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();

    let meta: EncryptionMeta = serde_json::from_value(json!({
        "version": 1,
        "kdf": {
            "algorithm": "argon2id",
            "memoryKib": 65_536,
            "iterations": 3,
            "parallelism": 1,
            "salt": BASE64.encode(salt),
        },
        "wrappedKey": { "nonce": BASE64.encode(wrap_nonce), "ciphertext": BASE64.encode(wrapped) },
        "keyCheck": key_check,
    }))
    .unwrap();
    let key = unwrap_with_secret(&meta, PASSPHRASE).unwrap();
    assert_eq!(key.to_hex(), "55".repeat(32));

    let file_nonce = [3u8; 24];
    let aad = format!("fuyu-sync:v1:1:{PATH}");
    let envelope = serde_json::to_vec(&json!({
        "fuyuEncrypted": 1,
        "schemaVersion": 1,
        "nonce": BASE64.encode(file_nonce),
        "ciphertext": BASE64.encode(old_seal(&data, &file_nonce, aad.as_bytes(), PLAIN)),
    }))
    .unwrap();
    assert_eq!(open_bytes(&key, PATH, &envelope).unwrap(), PLAIN);
    assert!(open_bytes(&key, "devices/devb000000000002/todos.json", &envelope).is_err());

    let ours = seal_bytes(&DataKey::from_bytes(data), PATH, 1, PLAIN).unwrap();
    let ours: serde_json::Value = serde_json::from_slice(&ours).unwrap();
    let field = |name: &str| BASE64.decode(ours[name].as_str().unwrap()).unwrap();
    let opened = old_cipher(&data)
        .decrypt(
            XNonce::from_slice(&field("nonce")),
            Payload {
                msg: &field("ciphertext"),
                aad: aad.as_bytes(),
            },
        )
        .unwrap();
    assert_eq!(opened, PLAIN);
}
