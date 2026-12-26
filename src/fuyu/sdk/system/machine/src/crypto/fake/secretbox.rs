use fuyu_api::Failure;
use fuyu_system_base::Bytes;

use super::{Fakes, forged, gone, lock, mix, other_kind, unlock};
use crate::crypto::{Boxed, Check, Unwrap, Wrap, XNONCE_LENGTH, XOpen, XSeal};

impl Fakes {
    pub(super) fn boxed(&mut self, wrapper: bool, key: Vec<u8>) -> u64 {
        self.last += 1;
        self.boxes.insert(self.last, (wrapper, key));
        self.last
    }

    fn of_kind(&self, key: u64, wrapper: bool) -> Result<Vec<u8>, Failure> {
        match self.boxes.get(&key) {
            Some((kind, bytes)) if *kind == wrapper => Ok(bytes.clone()),
            Some(_) => Err(other_kind()),
            None => Err(gone()),
        }
    }

    fn sealed(&mut self, key: &[u8], aad: &str, data: &[u8]) -> Boxed {
        self.last += 1;
        let nonce = mix(&[b"nonce", &self.last.to_be_bytes()])[..XNONCE_LENGTH].to_vec();
        let data = lock(key, &nonce, aad, data);
        Boxed { nonce: Bytes(nonce), data: Bytes(data) }
    }

    pub(super) fn xseal(&mut self, seal: &XSeal) -> Result<Boxed, Failure> {
        let key = self.of_kind(seal.key, false)?;
        Ok(self.sealed(&key, &seal.aad, &seal.data.0))
    }

    pub(super) fn xopen(&self, open: &XOpen) -> Result<Bytes, Failure> {
        let key = self.of_kind(open.key, false)?;
        unlock(&key, &open.nonce.0, &open.aad, &open.data.0).map(Bytes).ok_or_else(forged)
    }

    pub(super) fn wrap(&mut self, wrap: &Wrap) -> Result<Boxed, Failure> {
        let key = self.of_kind(wrap.key, false)?;
        let with = self.of_kind(wrap.with, true)?;
        Ok(self.sealed(&with, &wrap.aad, &key))
    }

    pub(super) fn unwrap(&mut self, unwrap: &Unwrap) -> Result<u64, Failure> {
        let with = self.of_kind(unwrap.with, true)?;
        let key = unlock(&with, &unwrap.nonce.0, &unwrap.aad, &unwrap.data.0).ok_or_else(forged)?;
        Ok(self.boxed(false, key))
    }

    pub(super) fn export(&self, key: u64) -> Result<String, Failure> {
        let key = self.of_kind(key, false)?;
        let text: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(format!("FUYU-{text}"))
    }

    pub(super) fn import(&mut self, text: &str) -> Result<u64, Failure> {
        let wrong = || Failure::new(Failure::BAD_PARAMS, "that is not a recovery key");
        let hex = text.trim().strip_prefix("FUYU-").ok_or_else(wrong)?;
        let key: Option<Vec<u8>> = (0..hex.len())
            .step_by(2)
            .map(|at| hex.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok()))
            .collect();
        let key = key.filter(|key| key.len() == 32).ok_or_else(wrong)?;
        Ok(self.boxed(false, key))
    }

    pub(super) fn check(&self, check: &Check) -> Result<Bytes, Failure> {
        let key = self.of_kind(check.key, false)?;
        Ok(Bytes(mix(&[check.domain.as_bytes(), &key]).to_vec()))
    }
}
