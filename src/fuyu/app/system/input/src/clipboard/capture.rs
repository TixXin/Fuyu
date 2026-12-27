use std::{sync::mpsc, thread, time::Duration};

use app_system_base::{Error, Result};

use super::{
    Gate, Shared,
    board::Access,
    content::{Seen, Want, see},
    keeper::{Fresh, Job},
    kept::Stamp,
    lock,
};

const LOOKS: usize = 3;
const TRIES: usize = 10;
const PAUSE: Duration = Duration::from_millis(100);

pub enum Poke {
    Changed,
    CatchUp,
    #[cfg(test)]
    Sync(mpsc::Sender<()>),
    Stop,
}

pub fn look(shared: &Shared, want: Want<'_>) -> Result<Seen> {
    let dialect = shared.board.dialect();
    for _ in 0..LOOKS {
        let mut seen = None;
        shared.board.with_open(Access::Read, &mut |session| {
            seen = see(session, dialect, want);
        })?;
        if let Some(seen) = seen {
            return Ok(seen);
        }
    }
    Err(Error::busy("the clipboard keeps changing"))
}

pub fn capture(shared: &Shared, gate: &mut Gate, catching_up: bool) -> Result<()> {
    if gate.keeper.is_none() {
        return Ok(());
    }
    if !gate.flush()? {
        return Err(Error::busy("the clipboard queue is full"));
    }
    let version = shared.board.version();
    if is_held_back(gate, version) || version == gate.last_seen {
        return Ok(());
    }
    if shared.is_quiet() {
        gate.last_seen = shared.board.version();
        return Ok(());
    }
    let seen = look(shared, Want::Listening)?;
    if is_held_back(gate, seen.version) {
        return Ok(());
    }
    if catching_up && seen.empty {
        gate.last_seen = seen.version;
        return Ok(());
    }
    let bare = Stamp {
        seq: gate.last + 1,
        at_ms: shared.clock.wall_ms(),
        ..Stamp::default()
    };
    let stamp = if seen.private {
        bare
    } else {
        Stamp {
            remote: seen.remote,
            written_by: gate.writer_of(seen.version),
            program: seen.program,
            kinds: seen.kinds,
            ..bare
        }
    };
    let fresh = Fresh {
        stamp,
        private: seen.private,
        version: seen.version,
        held: shared.pending.pack(seen.held, seen.private)?,
    };
    gate.waiting = Some(Job::Entry(Box::new(fresh)));
    gate.flush()?;
    gate.last += 1;
    gate.last_seen = seen.version;
    Ok(())
}

fn is_held_back(gate: &Gate, version: u64) -> bool {
    gate.loan
        .as_ref()
        .is_some_and(|held| !held.lets_out(version))
}

pub fn run(shared: &Shared, pokes: mpsc::Receiver<Poke>) {
    for poke in pokes {
        let catching_up = match poke {
            Poke::Changed => false,
            Poke::CatchUp => true,
            #[cfg(test)]
            Poke::Sync(done) => {
                let keeper = lock(&shared.gate).keeper.clone();
                if let Some(keeper) = keeper {
                    let _ = keeper.send(Job::Sync(done));
                }
                continue;
            }
            Poke::Stop => return,
        };
        for _ in 0..TRIES {
            if capture(shared, &mut lock(&shared.gate), catching_up).is_ok() {
                break;
            }
            thread::sleep(PAUSE);
        }
    }
}
