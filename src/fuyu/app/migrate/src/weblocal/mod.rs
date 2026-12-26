mod bytes;
mod database;
mod log;
mod manifest;
mod sqlite;
pub mod storage;
mod table;
#[cfg(test)]
mod tests;
mod webkit;

use std::fmt;
use std::io;

pub use database::Stats;
pub(crate) use sqlite::Scratch;
pub use sqlite::clear_leftovers;
pub(crate) use webkit::{found as webkit_databases, is_store as is_webkit};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Corrupt(&'static str),
    Unsupported(String),
    Missing(String),
    Empty(String),
    Incomplete(String),
    Moved,
    Sqlite(rusqlite::Error),
}

impl Error {
    fn corrupt(what: &'static str) -> Self {
        Self::Corrupt(what)
    }

    fn unsupported(what: String) -> Self {
        Self::Unsupported(what)
    }

    fn may_pass(&self) -> bool {
        !matches!(self, Self::Unsupported(_) | Self::Missing(_) | Self::Empty(_))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "read failed: {error}"),
            Self::Corrupt(what) => write!(f, "damaged: {what}"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::Missing(what) => write!(f, "nothing stored for {what}"),
            Self::Incomplete(what) => write!(f, "incomplete: {what}"),
            Self::Empty(origin) => write!(f, "nothing stored for {origin}; do not treat this as an empty profile"),
            Self::Moved => write!(f, "the database changed while it was being read"),
            Self::Sqlite(error) => write!(f, "sqlite: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
