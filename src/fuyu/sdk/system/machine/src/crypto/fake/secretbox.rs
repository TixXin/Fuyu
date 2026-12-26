use fuyu_api::Failure;
use fuyu_system_base::Bytes;

use super::{Fakes, forged, gone, lock, mix, other_kind, unlock};
use crate::crypto::{
    Boxed, Check, Opened, PIECE, Stage, Unwrap, Wrap, XNONCE_LENGTH, XOpen, XSeal,
};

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
        Boxed { nonce: Bytes(nonce), data: Bytes(data), job: 0, rest: 0 }
    }

    pub(super) fn stage(&mut self, stage: Stage) -> u64 {
        let mut job = stage.job;
        if job == 0 {
            self.last += 1;
            job = self.last;
        }
        self.jobs.entry(job).or_default().extend_from_slice(&stage.data.0);
        job
    }

    fn whole(&mut self, job: u64, last: &[u8]) -> Vec<u8> {
        let mut all = self.jobs.remove(&job).unwrap_or_default();
        all.extend_from_slice(last);
        all
    }

    fn first_piece(&mut self, mut all: Vec<u8>) -> (Bytes, u64, u64) {
        if all.len() <= PIECE {
            return (Bytes(all), 0, 0);
        }
        let rest = all.split_off(PIECE);
        let left = rest.len() as u64;
        self.last += 1;
        self.jobs.insert(self.last, rest);
        (Bytes(all), self.last, left)
    }

    pub(super) fn fetch(&mut self, job: u64) -> Result<Bytes, Failure> {
        let mut all = self.jobs.remove(&job).ok_or_else(gone)?;
        if all.len() > PIECE {
            let rest = all.split_off(PIECE);
            self.jobs.insert(job, rest);
        }
        Ok(Bytes(all))
    }

    pub(super) fn xseal(&mut self, seal: &XSeal) -> Result<Boxed, Failure> {
        let key = self.of_kind(seal.key, false)?;
        let whole = self.whole(seal.job, &seal.data.0);
        let sealed = self.sealed(&key, &seal.aad, &whole);
        let (data, job, rest) = self.first_piece(sealed.data.0);
        Ok(Boxed { nonce: sealed.nonce, data, job, rest })
    }

    pub(super) fn xopen(&mut self, open: &XOpen) -> Result<Opened, Failure> {
        let key = self.of_kind(open.key, false)?;
        let whole = self.whole(open.job, &open.data.0);
        let plain = unlock(&key, &open.nonce.0, &open.aad, &whole).ok_or_else(forged)?;
        let (data, job, rest) = self.first_piece(plain);
        Ok(Opened { data, job, rest })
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
