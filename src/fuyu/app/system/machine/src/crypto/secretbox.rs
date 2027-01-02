use std::sync::PoisonError;

use app_system_base::{Error, contract::Failure};
use argon2::{Algorithm, Argon2, Params, Version};
use aws_lc_rs::{digest, rand};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{
    Boxed, Check, FORGED, MAX_CONTEXT, MAX_ITERATIONS, MAX_LANES, MAX_MEMORY_KIB,
    MAX_PASSPHRASE, MIN_MEMORY_KIB, Opened, Passphrase, Unwrap, Wrap, XNONCE_LENGTH, XOpen, XSeal,
};
use zeroize::Zeroizing;

use super::{Crypto, Done, held::Book, held::Key, short, stopped};
use crate::secrets::room_for_keys;

pub(super) const KEY_LENGTH: usize = 32;

const KEPT: &str = "sym:";
const RECOVERY_DOMAIN: &[u8] = b"fuyu-sync-rk-v1:";
const RECOVERY_PREFIX: &str = "FUYU";
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CHECK_LENGTH: usize = 3;
const WHOLE_LENGTH: usize = KEY_LENGTH + CHECK_LENGTH;

pub(super) type Symmetric = Zeroizing<[u8; KEY_LENGTH]>;

fn invalid(what: &str) -> Failure {
    Error::invalid(what).into()
}

fn forged() -> Failure {
    Failure::new(FORGED, "not sealed with this key")
}

fn cipher(key: &Symmetric) -> Done<XChaCha20Poly1305> {
    XChaCha20Poly1305::new_from_slice(&key[..]).map_err(|_| invalid("not a key"))
}

fn lock(key: &Symmetric, aad: &str, data: &[u8]) -> Done<Boxed> {
    let mut nonce = [0; XNONCE_LENGTH];
    rand::fill(&mut nonce).map_err(|_| Error::failed("the system gave no random bytes"))?;
    let payload = Payload { msg: data, aad: aad.as_bytes() };
    let sealed = cipher(key)?
        .encrypt(XNonce::from_slice(&nonce), payload)
        .map_err(|_| Error::failed("the data could not be sealed"))?;
    let nonce = Bytes(nonce.to_vec());
    Ok(Boxed::new().with_nonce(nonce).with_data(Bytes(sealed)).with_job(0).with_rest(0))
}

fn unlock(key: &Symmetric, nonce: &[u8], aad: &str, data: &[u8]) -> Done<Zeroizing<Vec<u8>>> {
    if nonce.len() != XNONCE_LENGTH {
        return Err(forged());
    }
    let payload = Payload { msg: data, aad: aad.as_bytes() };
    cipher(key)?
        .decrypt(XNonce::from_slice(nonce), payload)
        .map(Zeroizing::new)
        .map_err(|_| forged())
}

fn exact(bytes: &[u8]) -> Option<Symmetric> {
    let mut key = Zeroizing::new([0; KEY_LENGTH]);
    (bytes.len() == KEY_LENGTH).then(|| {
        key.copy_from_slice(bytes);
        key
    })
}

fn stretch(asked: &Passphrase) -> Done<Symmetric> {
    let Passphrase { passphrase, salt, memory_kib, iterations, parallelism, .. } = asked;
    let within = (1..=MAX_PASSPHRASE).contains(&passphrase.len())
        && (8..=64).contains(&salt.0.len())
        && (MIN_MEMORY_KIB..=MAX_MEMORY_KIB).contains(memory_kib)
        && (1..=MAX_ITERATIONS).contains(iterations)
        && (1..=MAX_LANES).contains(parallelism);
    if !within {
        return Err(invalid("the passphrase, salt or cost is out of range"));
    }
    let params = Params::new(*memory_kib, *iterations, *parallelism, Some(KEY_LENGTH))
        .map_err(|_| invalid("that cost is not possible"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0; KEY_LENGTH]);
    argon
        .hash_password_into(passphrase.as_bytes(), &salt.0, &mut key[..])
        .map_err(|_| Error::failed("the passphrase could not be turned into a key"))?;
    Ok(key)
}

fn sha256(domain: &[u8], key: &Symmetric) -> Vec<u8> {
    let mut hash = digest::Context::new(&digest::SHA256);
    hash.update(domain);
    hash.update(&key[..]);
    hash.finish().as_ref().to_vec()
}

fn written(key: &Symmetric) -> Zeroizing<String> {
    let mut whole = Zeroizing::new([0; WHOLE_LENGTH]);
    whole[..KEY_LENGTH].copy_from_slice(&key[..]);
    whole[KEY_LENGTH..].copy_from_slice(&sha256(RECOVERY_DOMAIN, key)[..CHECK_LENGTH]);
    let mut letters = Zeroizing::new(Vec::with_capacity(56));
    for group in whole.chunks(5) {
        let value = group.iter().fold(0_u64, |value, byte| (value << 8) | u64::from(*byte));
        for step in (0..8).rev() {
            letters.push(ALPHABET[((value >> (step * 5)) & 31) as usize]);
        }
    }
    let mut out = Zeroizing::new(String::from(RECOVERY_PREFIX));
    for chunk in letters.chunks(7) {
        out.push('-');
        out.extend(chunk.iter().map(|letter| char::from(*letter)));
    }
    out
}

fn typed(input: &str) -> Option<Symmetric> {
    let cleaned: Zeroizing<String> = Zeroizing::new(
        input
            .chars()
            .filter(|letter| !letter.is_whitespace() && *letter != '-')
            .map(|letter| letter.to_ascii_uppercase())
            .collect(),
    );
    let letters = cleaned.strip_prefix(RECOVERY_PREFIX).unwrap_or(&cleaned).as_bytes();
    if letters.len() != WHOLE_LENGTH * 8 / 5 {
        return None;
    }
    let mut whole = Zeroizing::new(Vec::with_capacity(WHOLE_LENGTH));
    for group in letters.chunks(8) {
        let mut value = 0_u64;
        for letter in group {
            let at = ALPHABET.iter().position(|known| known == letter)?;
            value = (value << 5) | at as u64;
        }
        whole.extend_from_slice(&value.to_be_bytes()[3..]);
    }
    let key = exact(&whole[..KEY_LENGTH])?;
    (sha256(RECOVERY_DOMAIN, &key)[..CHECK_LENGTH] == whole[KEY_LENGTH..]).then_some(key)
}

impl Crypto {
    fn add_secret(&self, plugin: &str, run: u64, key: Key) -> Done<u64> {
        let mut book = self.book();
        if book.run(plugin) != run {
            return Err(stopped().into());
        }
        Ok(book.add(plugin, vec![key])?[0])
    }

    pub(crate) fn derive_passphrase(
        &self,
        plugin: &str,
        run: u64,
        asked: Passphrase,
    ) -> Done<u64> {
        let key = {
            let _turn = self.inner.derive.lock().unwrap_or_else(PoisonError::into_inner);
            self.still(plugin, run)?;
            let key = stretch(&asked);
            drop(Zeroizing::new(asked.passphrase));
            key?
        };
        self.add_secret(plugin, run, Key::Wrapper(key))
    }

    pub(crate) fn make_secret(&self, plugin: &str) -> Done<u64> {
        let mut key = Zeroizing::new([0; KEY_LENGTH]);
        rand::fill(&mut key[..]).map_err(|_| Error::failed("the system gave no random bytes"))?;
        Ok(self.book().add(plugin, vec![Key::Secret(key)])?[0])
    }

    pub(crate) fn xseal(&self, plugin: &str, run: u64, seal: XSeal) -> Done<Boxed> {
        short(seal.aad.len())?;
        self.still(plugin, run)?;
        let data = Zeroizing::new(self.whole(plugin, seal.job, seal.data.0)?);
        let key = self.book().secret(plugin, seal.key)?.clone();
        let sealed = lock(&key, &seal.aad, &data)?;
        let (data, job, rest) = self.first_piece(plugin, run, Zeroizing::new(sealed.data.0))?;
        Ok(Boxed::new().with_nonce(sealed.nonce).with_data(data).with_job(job).with_rest(rest))
    }

    pub(crate) fn xopen(&self, plugin: &str, run: u64, open: XOpen) -> Done<Opened> {
        if open.aad.len() > MAX_CONTEXT {
            return Err(invalid("too much data at once"));
        }
        self.still(plugin, run)?;
        let data = self.whole(plugin, open.job, open.data.0)?;
        let key = self.book().secret(plugin, open.key)?.clone();
        let plain = unlock(&key, &open.nonce.0, &open.aad, &data)?;
        let (data, job, rest) = self.first_piece(plugin, run, plain)?;
        Ok(Opened::new().with_data(data).with_job(job).with_rest(rest))
    }

    pub(crate) fn wrap(&self, plugin: &str, wrap: &Wrap) -> Done<Boxed> {
        short(wrap.aad.len())?;
        let (key, with) = {
            let book = self.book();
            (book.secret(plugin, wrap.key)?.clone(), book.wrapper(plugin, wrap.with)?.clone())
        };
        lock(&with, &wrap.aad, &key[..])
    }

    pub(crate) fn unwrap(&self, plugin: &str, unwrap: &Unwrap) -> Done<u64> {
        short(unwrap.aad.len())?;
        let with = self.book().wrapper(plugin, unwrap.with)?.clone();
        let plain = unlock(&with, &unwrap.nonce.0, &unwrap.aad, &unwrap.data.0)?;
        let key = exact(&plain).ok_or_else(forged)?;
        Ok(self.book().add(plugin, vec![Key::Secret(key)])?[0])
    }

    pub(crate) fn keep_secret(&self, plugin: &str, key: &Symmetric, name: &str) -> Done<()> {
        let text = Zeroizing::new(format!("{KEPT}{}", URL_SAFE_NO_PAD.encode(&key[..])));
        Ok(self.inner.secrets.set(&room_for_keys(plugin), name, &text)?)
    }

    pub(crate) fn load_secret(&self, plugin: &str, run: u64, name: &str) -> Done<Option<u64>> {
        let found = {
            let store = self.store(plugin);
            let _store = store.take();
            self.still(plugin, run)?;
            self.text(&room_for_keys(plugin), name)?
        };
        let Some(text) = found else { return Ok(None) };
        let key = text
            .strip_prefix(KEPT)
            .and_then(|text| URL_SAFE_NO_PAD.decode(text).ok().map(Zeroizing::new))
            .and_then(|bytes| exact(&bytes))
            .ok_or_else(|| Error::damaged("what is kept under that name is not a key"))?;
        self.add_secret(plugin, run, Key::Secret(key)).map(Some)
    }

    pub(crate) fn export_recovery(&self, plugin: &str, key: u64) -> Done<String> {
        let text = written(self.book().secret(plugin, key)?);
        Ok(text.to_string())
    }

    pub(crate) fn import_recovery(&self, plugin: &str, text: String) -> Done<u64> {
        let text = Zeroizing::new(text);
        let key = typed(&text).ok_or_else(|| invalid("that is not a recovery key"))?;
        Ok(self.book().add(plugin, vec![Key::Secret(key)])?[0])
    }

    pub(crate) fn check_value(&self, plugin: &str, check: &Check) -> Done<Bytes> {
        if check.domain.is_empty() {
            return Err(invalid("the domain is empty"));
        }
        short(check.domain.len())?;
        let book = self.book();
        Ok(Bytes(sha256(check.domain.as_bytes(), book.secret(plugin, check.key)?)))
    }
}

impl Book {
    pub(super) fn secret(&self, plugin: &str, key: u64) -> Done<&Symmetric> {
        match self.find(plugin, key)? {
            Key::Secret(key) => Ok(key),
            _ => Err(invalid("that key is not for this")),
        }
    }

    fn wrapper(&self, plugin: &str, key: u64) -> Done<&Symmetric> {
        match self.find(plugin, key)? {
            Key::Wrapper(key) => Ok(key),
            _ => Err(invalid("that key is not for this")),
        }
    }
}

#[cfg(test)]
mod tests;
