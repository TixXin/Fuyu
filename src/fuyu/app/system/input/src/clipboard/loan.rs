use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result};
use fuyu_system_input::clipboard::Write;

use super::{
    Gate, Shared,
    board::{Access, Dialect, Items},
    capture::capture,
    lock, save,
    write::write,
};

const SAVE_BUDGET: Duration = Duration::from_millis(800);
const SAVE_TRIES: usize = 3;
const WRITE_TRIES: usize = 4;
const WRITE_PAUSE: Duration = Duration::from_millis(40);

pub struct Loaned {
    id: u64,
    pub owner: Option<String>,
    saved: Items,
    version: u64,
    writer: Option<String>,
    pub written: Option<u64>,
}

impl Loaned {
    pub fn lets_out(&self, version: u64) -> bool {
        self.owner.is_none() && self.written == Some(version)
    }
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

pub struct Aside {
    shared: Arc<Shared>,
    id: u64,
}

impl std::fmt::Debug for Aside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Aside {}", self.id)
    }
}

impl Aside {
    pub fn version(&self) -> u64 {
        self.shared.board.version()
    }

    pub fn put_back(&self, over: Option<u64>) -> Result<bool> {
        let mut gate = lock(&self.shared.gate);
        let held = gate.loan.as_mut().filter(|held| held.id == self.id);
        let held = held.ok_or_else(|| Error::not_found("it is no longer set aside"))?;
        let current = self.shared.board.version();
        if over.is_some_and(|version| version != current) {
            return Ok(false);
        }
        if current != held.version {
            if !put_back(&self.shared, &held.saved, over)? {
                return Ok(false);
            }
            held.version = self.shared.board.version();
        }
        let (version, writer) = (held.version, held.writer.clone());
        gate.last_seen = version;
        gate.last_write = writer.map(|writer| (version, writer));
        Ok(true)
    }

    pub fn retake(&self, over: u64) -> Result<bool> {
        let mut gate = lock(&self.shared.gate);
        let is_held = gate.loan.as_ref().is_some_and(|held| held.id == self.id);
        if !is_held {
            return Err(Error::not_found("it is no longer set aside"));
        }
        let Some((saved, version)) = take(&self.shared, Some(over))? else {
            return Ok(false);
        };
        let writer = gate.writer_of(version);
        if let Some(held) = gate.loan.as_mut() {
            held.saved = saved;
            held.version = version;
            held.writer = writer;
        }
        Ok(true)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let mut gate = lock(&self.shared.gate);
        if gate.loan.take_if(|held| held.id == self.id).is_some() {
            gate.last_seen = self.shared.board.version();
        }
    }
}

pub fn borrow(shared: &Arc<Shared>, owner: &str) -> Result<Loan> {
    let id = occupy(shared, Some(owner.to_owned()))?;
    Ok(Loan {
        shared: Arc::clone(shared),
        owner: owner.to_owned(),
        id,
        ended: false,
    })
}

pub fn set_aside(shared: &Arc<Shared>) -> Result<Aside> {
    let id = occupy(shared, None)?;
    Ok(Aside {
        shared: Arc::clone(shared),
        id,
    })
}

fn occupy(shared: &Shared, owner: Option<String>) -> Result<u64> {
    let mut gate = lock(&shared.gate);
    if gate.closed {
        return Err(Error::failed("the clipboard is closed"));
    }
    if gate.loan.is_some() {
        return Err(Error::busy("the clipboard is already borrowed"));
    }
    capture(shared, &mut gate, false)?;
    let (saved, version) = take(shared, None)?.ok_or_else(unsaved)?;
    gate.loans += 1;
    let id = gate.loans;
    let writer = gate.writer_of(version);
    gate.loan = Some(Loaned {
        id,
        owner,
        saved,
        version,
        writer,
        written: None,
    });
    Ok(id)
}

fn unsaved() -> Error {
    Error::failed("the clipboard could not be saved, so it was left alone")
}

fn take(shared: &Shared, over: Option<u64>) -> Result<Option<(Items, u64)>> {
    let dialect = shared.board.dialect();
    let started = Instant::now();
    let mut expected = over;
    for _ in 0..SAVE_TRIES {
        let mut read = None;
        shared.board.with_open(Access::Read, &mut |session| {
            let before = session.version();
            if expected.is_some_and(|version| version != before) {
                return;
            }
            let kinds = session.kinds();
            let saved = save::collect(
                dialect,
                &kinds,
                |item, kind| session.data(item, kind),
                || started.elapsed() > SAVE_BUDGET,
            );
            read = Some((saved, before, session.version()));
        })?;
        let Some((saved, before, after)) = read else {
            return Ok(None);
        };
        if before == after {
            return saved.map(|saved| Some((saved, before))).ok_or_else(unsaved);
        }
        if over.is_some() {
            if dialect != Dialect::Windows {
                return Ok(None);
            }
            expected = Some(after);
        }
    }
    Err(unsaved())
}

fn end(shared: &Shared, id: u64, only_at: Option<u64>) -> Result<bool> {
    let mut gate = lock(&shared.gate);
    let Some(held) = gate.loan.as_ref().filter(|held| held.id == id) else {
        return Err(Error::not_found("there is no such loan"));
    };
    let current = shared.board.version();
    let is_untouched = current == held.version;
    let has_moved_on = only_at.is_some_and(|version| version != current);
    if is_untouched || has_moved_on || !put_back(shared, &held.saved, only_at)? {
        gate.loan = None;
        return Ok(false);
    }
    restored(shared, &mut gate);
    Ok(true)
}

fn restored(shared: &Shared, gate: &mut Gate) {
    let version = shared.board.version();
    let writer = gate.loan.take().and_then(|held| held.writer);
    gate.last_seen = version;
    gate.last_write = writer.map(|writer| (version, writer));
}

fn put_back(shared: &Shared, saved: &Items, over: Option<u64>) -> Result<bool> {
    let mut expected = over;
    let mut tries = 1;
    loop {
        let mut replaced = None;
        let opened = shared.board.with_open(Access::Write, &mut |session| {
            let has_moved = expected.is_some_and(|version| session.version() != version);
            replaced = Some(if has_moved {
                Ok(false)
            } else {
                session.replace(saved).map(|()| true)
            });
        });
        let has_entered = replaced.is_some();
        let failed = match opened.and_then(|()| replaced.unwrap_or(Ok(false))) {
            Ok(done) => return Ok(done),
            Err(error) => error,
        };
        let left = shared.board.version();
        thread::sleep(WRITE_PAUSE);
        if tries >= WRITE_TRIES || shared.board.version() != left {
            return Err(failed);
        }
        if has_entered {
            expected = Some(left);
        }
        tries += 1;
    }
}
