use fuyu_system_base::blob::{MAX_BORROWERS, MAX_LEND_SECONDS};

use crate::{
    Error, Result,
    trace::{What, record},
};

use super::{Blobs, Data, missing};

const LONGEST_ID: usize = 214;

#[derive(Default)]
pub(super) struct Access {
    until: i64,
    held: usize,
}

pub struct Loan {
    blobs: Blobs,
    id: u64,
    to: String,
}

impl Drop for Loan {
    fn drop(&mut self) {
        let mut book = self.blobs.lock();
        let Some(loans) = book.lent.get_mut(&self.id) else { return };
        if let Some(access) = loans.get_mut(&self.to) {
            access.held -= 1;
            if access.held == 0 && access.until == 0 {
                loans.remove(&self.to);
            }
        }
        if loans.is_empty() {
            book.lent.remove(&self.id);
        }
    }
}

impl Blobs {
    pub fn lend(&self, owner: &str, id: u64, to: &str, seconds: u32) -> Result<()> {
        if !(1..=MAX_LEND_SECONDS).contains(&seconds) {
            return Err(Error::invalid(format!(
                "a loan lasts 1 to {MAX_LEND_SECONDS} seconds"
            )));
        }
        self.grant(owner, id, to, Some(seconds))
    }

    pub fn lend_for_command(&self, owner: &str, id: u64, to: &str) -> Result<Loan> {
        self.grant(owner, id, to, None)?;
        Ok(Loan { blobs: self.clone(), id, to: to.to_owned() })
    }

    fn grant(&self, owner: &str, id: u64, to: &str, seconds: Option<u32>) -> Result<()> {
        if to.is_empty() || to == owner || to.len() > LONGEST_ID {
            return Err(Error::invalid("lend to another plugin"));
        }
        {
            let now = self.inner.clock.steady_ms();
            let mut book = self.lock();
            if !matches!(book.held.get(&id), Some((held_by, _)) if held_by == owner) {
                return Err(missing(id));
            }
            let loans = book.lent.entry(id).or_default();
            loans.retain(|_, access| access.held > 0 || access.until > now);
            if !loans.contains_key(to) && loans.len() >= MAX_BORROWERS {
                return Err(Error::busy("lent to too many plugins"));
            }
            let access = loans.entry(to.to_owned()).or_default();
            match seconds {
                Some(seconds) => access.until = now + i64::from(seconds) * 1000,
                None => access.held += 1,
            }
        }
        let detail = format!("blob lent to {to}");
        record(self.inner.places.tracer(), owner, What::Lent, detail);
        Ok(())
    }

    pub fn copy(&self, who: &str, id: u64, limit: u64) -> Result<Vec<u8>> {
        let data = self.visible(who, id)?;
        if data.size() > limit {
            return Err(Error::invalid("the data is too large to be taken"));
        }
        data.range(0, data.size())
    }

    pub(super) fn visible(&self, who: &str, id: u64) -> Result<Data> {
        let now = self.inner.clock.steady_ms();
        let book = self.lock();
        let lent = || {
            book.lent
                .get(&id)
                .and_then(|loans| loans.get(who))
                .is_some_and(|access| access.held > 0 || access.until > now)
        };
        match book.held.get(&id) {
            Some((held_by, data)) if held_by == who || lent() => Ok(data.clone()),
            _ => Err(missing(id)),
        }
    }
}
