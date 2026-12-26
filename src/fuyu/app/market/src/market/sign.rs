use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const KEY_BYTES: usize = 32;
const SIGNATURE_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub key_id: String,
    pub public_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signature {
    pub key_id: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trust {
    pub index: Vec<Key>,
    pub revocation: Vec<Key>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SignatureFile {
    One(Signature),
    Many(Vec<Signature>),
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

impl Key {
    pub fn of(raw: &[u8]) -> Self {
        Self {
            key_id: sha256(raw)[..16].to_owned(),
            public_key: STANDARD.encode(raw),
        }
    }

    fn raw(&self) -> Option<Vec<u8>> {
        let raw = STANDARD.decode(&self.public_key).ok()?;
        (raw.len() == KEY_BYTES && Self::of(&raw).key_id == self.key_id).then_some(raw)
    }

    pub fn is_sound(&self) -> bool {
        self.raw().is_some()
    }

    fn signed(&self, text: &[u8], signature: &Signature) -> bool {
        let Some(raw) = self.raw().filter(|_| self.key_id == signature.key_id) else {
            return false;
        };
        let Ok(signature) = STANDARD.decode(&signature.signature) else {
            return false;
        };
        signature.len() == SIGNATURE_BYTES
            && UnparsedPublicKey::new(&ED25519, raw)
                .verify(text, &signature)
                .is_ok()
    }
}

impl Trust {
    pub fn is_sound(&self) -> bool {
        let sound = |keys: &[Key]| !keys.is_empty() && keys.iter().all(Key::is_sound);
        let shared = |key: &Key| self.revocation.iter().any(|other| other.key_id == key.key_id);
        sound(&self.index) && sound(&self.revocation) && !self.index.iter().any(shared)
    }
}

pub fn signatures(file: &[u8]) -> Vec<Signature> {
    match serde_json::from_slice(file) {
        Ok(SignatureFile::One(one)) => vec![one],
        Ok(SignatureFile::Many(many)) => many,
        Err(_) => Vec::new(),
    }
}

pub fn signer<'k>(text: &[u8], signatures: &[Signature], keys: &'k [Key]) -> Option<&'k Key> {
    signatures
        .iter()
        .find_map(|signature| keys.iter().find(|key| key.signed(text, signature)))
}
