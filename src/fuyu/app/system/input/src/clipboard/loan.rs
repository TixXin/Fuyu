use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result};
use fuyu_system_input::clipboard::Write;

use super::{
    Gate, Shared,
    board::{Access, Items},
    capture::capture,
    lock, save,
    write::{replace, write},
};

const SAVE_BUDGET: Duration = Duration::from_millis(800);
const WRITE_TRIES: usize = 4;
const WRITE_PAUSE: Duration = Duration::from_millis(40);

pub struct Loaned {
    id: u64,
    pub owner: String,
    saved: Items,
    version: u64,
    writer: Option<String>,
}

pub struct Loan {
    shared: Arc<Shared>,
    owner: String,
    id: u64,
    ended: bool,
}

impl std::fmt::Debug for Loan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Loan {} of {:?}", self.id, self.owner)
    }
}

impl Loan {
    pub fn write(&self, request: Write) -> Result<()> {
        write(&self.shared, &self.owner, request)
    }

    pub fn version(&self) -> u64 {
        self.shared.board.version()
    }

    pub fn give_back(mut self) -> Result<()> {
        end(&self.shared, self.id, None)?;
        self.ended = true;
        Ok(())
    }

    pub fn give_back_if_still(mut self, version: u64) -> Result<bool> {
        let restored = end(&self.shared, self.id, Some(version))?;
        self.ended = true;
        capture(&self.shared, &mut lock(&self.shared.gate), false)?;
        Ok(restored)
    }
}

impl Drop for Loan {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        if end(&self.shared, self.id, None).is_err() {
            lock(&self.shared.gate)
                .loan
                .take_if(|held| held.id == self.id);
        }
    }
}

pub fn borrow(shared: &Arc<Shared>, owner: &str) -> Result<Loan> {
    let mut gate = lock(&shared.gate);
    if gate.loan.is_some() {
        return Err(Error::busy("the clipboard is already borrowed"));
    }
    capture(shared, &mut gate, false)?;
    let (saved, version) = take(shared)?;
    gate.loans += 1;
    let id = gate.loans;
    gate.loan = Some(Loaned {
        id,
        owner: owner.to_owned(),
        saved,
        version,
        writer: gate.writer_of(version),
    });
    Ok(Loan {
        shared: Arc::clone(shared),
        owner: owner.to_owned(),
        id,
        ended: false,
    })
}

fn take(shared: &Shared) -> Result<(Items, u64)> {
    let dialect = shared.board.dialect();
    let mut taken = None;
    shared.board.with_open(Access::Read, &mut |session| {
        let version = session.version();
        let kinds = session.kinds();
        let started = Instant::now();
        let saved = save::collect(
            dialect,
            &kinds,
            |item, kind| session.data(item, kind),
            || started.elapsed() > SAVE_BUDGET,
        );
        taken = saved
            .filter(|_| session.version() == version)
            .map(|saved| (saved, version));
    })?;
    taken.ok_or_else(|| Error::failed("the clipboard could not be saved, so it was left alone"))
}

fn end(shared: &Shared, id: u64, only_at: Option<u64>) -> Result<bool> {
    let mut gate = lock(&shared.gate);
    let Some(held) = gate.loan.as_ref().filter(|held| held.id == id) else {
        return Err(Error::not_found("there is no such loan"));
    };
    let current = shared.board.version();
    let is_untouched = current == held.version;
    let has_moved_on = only_at.is_some_and(|version| version != current);
    if is_untouched || has_moved_on {
        gate.loan = None;
        return Ok(false);
    }
    put_back(shared, &held.saved)?;
    close(shared, &mut gate);
    Ok(true)
}

fn close(shared: &Shared, gate: &mut Gate) {
    let version = shared.board.version();
    let writer = gate.loan.take().and_then(|held| held.writer);
    gate.last_seen = version;
    gate.last_write = writer.map(|writer| (version, writer));
}

fn put_back(shared: &Shared, saved: &Items) -> Result<()> {
    let mut tries = 1;
    loop {
        let failed = match replace(shared, saved) {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        let left = shared.board.version();
        thread::sleep(WRITE_PAUSE);
        if tries >= WRITE_TRIES || shared.board.version() != left {
            return Err(failed);
        }
        tries += 1;
    }
}
