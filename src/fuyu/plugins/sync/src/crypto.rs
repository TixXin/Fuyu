use crate::layout::parse;
use std::sync::{Arc, Mutex, PoisonError};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{
    Check, Crypto, Erase, FORGED, Keep, LoadSecret, PIECE, Passphrase, Stage, Unwrap, Wrap, XOpen,
    XSeal,
};
use serde::{Deserialize, Serialize};

use crate::config::ENCRYPTION_DATA_KEY_SECRET;

pub const ENCRYPTION_VERSION: u32 = 1;
pub const ARGON2_MEMORY_KIB: u32 = 65_536;
pub const ARGON2_ITERATIONS: u32 = 3;
pub const ARGON2_PARALLELISM: u32 = 1;
pub const MIN_PASSPHRASE_CHARS: usize = 10;

const OLD_MAX_MEMORY_KIB: u32 = 262_144;
const MIN_ACCEPTED_MEMORY_KIB: u32 = 8_192;
const MAX_ACCEPTED_ITERATIONS: u32 = 8;
const MAX_ACCEPTED_PARALLELISM: u32 = 4;
const SALT_LEN: usize = 16;
pub const WRAP_AAD: &str = "fuyu-sync/meta.json:wrap:v1";
const KEY_CHECK_DOMAIN: &str = "fuyu-sync-key-check-v1:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    PassphraseTooShort,
    BadPassphrase,
    InvalidMeta,
    TooCostly,
    NewerVersion,
    Failed(String),
}

impl From<Failure> for CryptoError {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure.message)
    }
}

fn rejected(failure: Failure) -> CryptoError {
    if failure.code == FORGED {
        CryptoError::BadPassphrase
    } else {
        failure.into()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct KdfStrength {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for KdfStrength {
    fn default() -> Self {
        Self {
            memory_kib: ARGON2_MEMORY_KIB,
            iterations: ARGON2_ITERATIONS,
            parallelism: ARGON2_PARALLELISM,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataKey {
    number: u64,
    check: String,
}

impl DataKey {
    pub fn key_check(&self) -> &str {
        &self.check
    }

    pub fn key_id(&self) -> String {
        self.check.chars().take(12).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KdfMeta {
    pub algorithm: String,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
    pub salt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WrappedKeyMeta {
    pub nonce: String,
    pub ciphertext: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptionMeta {
    pub version: u32,
    pub kdf: KdfMeta,
    pub wrapped_key: WrappedKeyMeta,
    pub key_check: String,
}

impl EncryptionMeta {
    pub fn key_id(&self) -> String {
        self.key_check.chars().take(12).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncryptedEnvelope {
    fuyu_encrypted: u32,
    schema_version: u32,
    nonce: String,
    ciphertext: String,
}

pub fn check_passphrase_strength(passphrase: &str) -> Result<&str, CryptoError> {
    let trimmed = passphrase.trim();
    if trimmed.chars().count() < MIN_PASSPHRASE_CHARS {
        return Err(CryptoError::PassphraseTooShort);
    }
    Ok(trimmed)
}

pub fn file_aad(path: &str, schema_version: u32) -> String {
    format!("fuyu-sync:v1:{schema_version}:{path}")
}

pub struct Keys {
    host: Arc<dyn Crypto>,
    made: Mutex<Vec<u64>>,
}

impl Keys {
    pub fn new(host: Arc<dyn Crypto>) -> Self {
        Self { host, made: Mutex::default() }
    }

    fn made(&self, number: u64) -> u64 {
        self.made.lock().unwrap_or_else(PoisonError::into_inner).push(number);
        number
    }

    pub async fn release(&self) {
        let keys = std::mem::take(&mut *self.made.lock().unwrap_or_else(PoisonError::into_inner));
        if !keys.is_empty() {
            let _ = self.host.forget(Caller::default(), keys).await;
        }
    }

    async fn named(&self, number: u64) -> Result<DataKey, CryptoError> {
        let asked = Check::new().with_key(self.made(number)).with_domain(KEY_CHECK_DOMAIN.into());
        let value = self.host.check_value(Caller::default(), asked).await?;
        let check = value.0.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(DataKey { number, check })
    }

    pub async fn generate(&self) -> Result<DataKey, CryptoError> {
        let number = self.host.make_secret(Caller::default(), ()).await?;
        self.named(number).await
    }

    pub async fn load(&self) -> Result<Option<DataKey>, CryptoError> {
        let asked = LoadSecret::new(ENCRYPTION_DATA_KEY_SECRET.into());
        match self.host.load_secret(Caller::default(), asked).await? {
            Some(number) => self.named(number).await.map(Some),
            None => Ok(None),
        }
    }

    pub async fn keep(&self, key: &DataKey) -> Result<(), CryptoError> {
        let asked = Keep::new().with_key(key.number).with_name(ENCRYPTION_DATA_KEY_SECRET.into());
        Ok(self.host.keep(Caller::default(), asked).await?)
    }

    pub async fn erase(&self) -> Result<(), CryptoError> {
        let asked = Erase::new(ENCRYPTION_DATA_KEY_SECRET.into());
        Ok(self.host.erase(Caller::default(), asked).await?)
    }

    async fn wrapper(
        &self,
        passphrase: &str,
        salt: Vec<u8>,
        cost: KdfStrength,
    ) -> Result<u64, CryptoError> {
        let asked = Passphrase::new()
            .with_passphrase(passphrase.into())
            .with_salt(Bytes(salt))
            .with_memory_kib(cost.memory_kib)
            .with_iterations(cost.iterations)
            .with_parallelism(cost.parallelism);
        let number = self.host.derive_passphrase(Caller::default(), asked).await?;
        Ok(self.made(number))
    }

    pub async fn wrap(
        &self,
        key: &DataKey,
        passphrase: &str,
        cost: KdfStrength,
    ) -> Result<EncryptionMeta, CryptoError> {
        let trimmed = check_passphrase_strength(passphrase)?;
        let mut salt = vec![0u8; SALT_LEN];
        getrandom::fill(&mut salt).map_err(|error| CryptoError::Failed(error.to_string()))?;
        let with = self.wrapper(trimmed, salt.clone(), cost).await?;
        let asked = Wrap::new().with_key(key.number).with_with(with).with_aad(WRAP_AAD.into());
        let wrapped = self.host.wrap_secret(Caller::default(), asked).await?;
        Ok(EncryptionMeta {
            version: ENCRYPTION_VERSION,
            kdf: KdfMeta {
                algorithm: "argon2id".into(),
                memory_kib: cost.memory_kib,
                iterations: cost.iterations,
                parallelism: cost.parallelism,
                salt: BASE64.encode(salt),
            },
            wrapped_key: WrappedKeyMeta {
                nonce: BASE64.encode(wrapped.nonce.0),
                ciphertext: BASE64.encode(wrapped.data.0),
            },
            key_check: key.check.clone(),
        })
    }

    pub async fn unwrap(
        &self,
        meta: &EncryptionMeta,
        secret: &str,
    ) -> Result<DataKey, CryptoError> {
        if meta.version > ENCRYPTION_VERSION {
            return Err(CryptoError::NewerVersion);
        }
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            return Err(CryptoError::BadPassphrase);
        }
        if let Ok(number) = self.host.import_recovery(Caller::default(), trimmed.into()).await {
            let recovered = self.named(number).await?;
            if recovered.check == meta.key_check {
                return Ok(recovered);
            }
        }
        let kdf = &meta.kdf;
        if kdf.memory_kib > ARGON2_MEMORY_KIB && kdf.memory_kib <= OLD_MAX_MEMORY_KIB {
            return Err(CryptoError::TooCostly);
        }
        if kdf.algorithm != "argon2id"
            || !(MIN_ACCEPTED_MEMORY_KIB..=ARGON2_MEMORY_KIB).contains(&kdf.memory_kib)
            || !(1..=MAX_ACCEPTED_ITERATIONS).contains(&kdf.iterations)
            || !(1..=MAX_ACCEPTED_PARALLELISM).contains(&kdf.parallelism)
        {
            return Err(CryptoError::InvalidMeta);
        }
        let decode = |text: &str| BASE64.decode(text).map_err(|_| CryptoError::InvalidMeta);
        let salt = decode(&kdf.salt)?;
        if !(8..=64).contains(&salt.len()) {
            return Err(CryptoError::InvalidMeta);
        }
        let nonce = decode(&meta.wrapped_key.nonce)?;
        let data = decode(&meta.wrapped_key.ciphertext)?;
        let cost = KdfStrength {
            memory_kib: kdf.memory_kib,
            iterations: kdf.iterations,
            parallelism: kdf.parallelism,
        };
        let with = self.wrapper(trimmed, salt, cost).await?;
        let asked = Unwrap::new().with_with(with).with_nonce(Bytes(nonce)).with_aad(WRAP_AAD.into()).with_data(Bytes(data));
        let number = self.host.unwrap_secret(Caller::default(), asked).await.map_err(rejected)?;
        let key = self.named(number).await?;
        if key.check != meta.key_check {
            return Err(CryptoError::BadPassphrase);
        }
        Ok(key)
    }

    async fn staged(&self, data: &[u8]) -> Result<(u64, Bytes), Failure> {
        let mut job = 0;
        let mut left = data;
        while left.len() > PIECE {
            let (piece, rest) = left.split_at(PIECE);
            let asked = Stage::new().with_job(job).with_data(Bytes(piece.to_vec()));
            job = self.host.stage(Caller::default(), asked).await?;
            left = rest;
        }
        Ok((job, Bytes(left.to_vec())))
    }

    async fn drained(&self, first: Bytes, job: u64, rest: u64) -> Result<Vec<u8>, Failure> {
        let mut all = first.0;
        let whole = all.len() + usize::try_from(rest).unwrap_or(0);
        while all.len() < whole {
            let piece = self.host.fetch(Caller::default(), job).await?;
            if piece.0.is_empty() {
                return Err(Failure::new("failed", "the sealed data came back short"));
            }
            all.extend_from_slice(&piece.0);
        }
        Ok(all)
    }

    pub async fn seal(
        &self,
        key: &DataKey,
        path: &str,
        schema_version: u32,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, String> {
        let said = |failure: Failure| format!("Could not encrypt {path}: {}", failure.message);
        let (job, data) = self.staged(plaintext).await.map_err(said)?;
        let aad = file_aad(path, schema_version);
        let asked = XSeal::new().with_key(key.number).with_aad(aad).with_data(data).with_job(job);
        let sealed = self.host.xchacha20_seal(Caller::default(), asked).await.map_err(said)?;
        let ciphertext = self.drained(sealed.data, sealed.job, sealed.rest).await.map_err(said)?;
        let envelope = EncryptedEnvelope {
            fuyu_encrypted: ENCRYPTION_VERSION,
            schema_version,
            nonce: BASE64.encode(sealed.nonce.0),
            ciphertext: BASE64.encode(ciphertext),
        };
        let mut out = serde_json::to_vec(&envelope)
            .map_err(|error| format!("Could not serialize encrypted envelope for {path}: {error}"))?;
        out.push(b'\n');
        Ok(out)
    }

    pub async fn open(&self, key: &DataKey, path: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let envelope: EncryptedEnvelope = parse(bytes)
            .map_err(|error| format!("{path} is not a valid encrypted sync file: {error}"))?;
        if envelope.fuyu_encrypted != ENCRYPTION_VERSION {
            return Err(format!(
                "{path} uses unsupported encryption version {}.",
                envelope.fuyu_encrypted
            ));
        }
        let nonce = BASE64
            .decode(&envelope.nonce)
            .map_err(|_| format!("{path} has an invalid nonce."))?;
        let ciphertext = BASE64
            .decode(&envelope.ciphertext)
            .map_err(|_| format!("{path} has invalid ciphertext encoding."))?;
        let said = |_: Failure| format!("{path} failed authentication or could not be decrypted.");
        let (job, data) = self.staged(&ciphertext).await.map_err(said)?;
        let aad = file_aad(path, envelope.schema_version);
        let asked = XOpen::new().with_key(key.number).with_nonce(Bytes(nonce)).with_aad(aad).with_data(data).with_job(job);
        let opened = self.host.xchacha20_open(Caller::default(), asked).await.map_err(said)?;
        self.drained(opened.data, opened.job, opened.rest).await.map_err(said)
    }

    pub async fn recovery(&self, key: &DataKey) -> Result<String, CryptoError> {
        Ok(self.host.export_recovery(Caller::default(), key.number).await?)
    }
}
