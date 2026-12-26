use std::{io, path::Path, time::Duration};

use rusqlite::{Connection, Error, ErrorCode, OpenFlags, backup::Backup};

const PAGES: i32 = 256;
const PAUSE: Duration = Duration::from_millis(5);
const PATIENCE: Duration = Duration::from_secs(5);

fn told(error: Error) -> io::Error {
    match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => io::Error::new(io::ErrorKind::StorageFull, error),
        _ => io::Error::other(error),
    }
}

pub fn copy_live(from: &Path, to: &Path) -> io::Result<()> {
    from.metadata()?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let open = Connection::open_with_flags(from, flags).map_err(told)?;
    open.busy_timeout(PATIENCE).map_err(told)?;
    let whole = open.unchecked_transaction().map_err(told)?;
    whole
        .query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))
        .map_err(told)?;
    let mut copy = Connection::open(to).map_err(told)?;
    Backup::new(&whole, &mut copy)
        .and_then(|backup| backup.run_to_completion(PAGES, PAUSE, None))
        .map_err(told)?;
    copy.close().map_err(|(_, error)| told(error))
}
