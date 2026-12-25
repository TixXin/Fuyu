use std::io::{self, Read, Write};
use std::time::Duration;

use crate::endpoint::Endpoint;
use crate::message::Ancestor;

pub(crate) enum Connect {
    #[allow(dead_code)]
    Open(Stream),
    Nobody,
    #[allow(dead_code)]
    Stranger,
}

pub(crate) struct Stream;

impl Stream {
    pub fn within<T>(&mut self, _time: Duration, read: impl FnOnce(&mut Stream) -> io::Result<T>) -> io::Result<T> {
        read(self)
    }

    pub fn ready(&mut self) -> io::Result<bool> {
        Err(unsupported())
    }

    pub fn closed(&mut self) -> bool {
        true
    }

    pub fn acknowledge(&mut self) {}

    pub fn wait_for_ack(&mut self, _time: Duration) -> bool {
        false
    }
}

impl Read for Stream {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(unsupported())
    }
}

impl Write for Stream {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(unsupported())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) struct Listener;

impl Listener {
    pub fn bind(_endpoint: &Endpoint) -> io::Result<Listener> {
        Err(unsupported())
    }

    pub fn accept(&mut self) -> io::Result<Stream> {
        Err(unsupported())
    }
}

pub(crate) fn connect(_endpoint: &Endpoint) -> Connect {
    Connect::Nobody
}

/// The processes above this one; empty where this is not written yet.
pub fn ancestors() -> Vec<Ancestor> {
    Vec::new()
}

/// The Windows system folder; `None` elsewhere.
pub fn git_bash() -> Option<std::path::PathBuf> {
    None
}

pub fn system_directory() -> Option<String> {
    None
}

pub fn short_path(_path: &std::path::Path) -> Option<String> {
    None
}

fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "fuyu relay is only written for Windows so far")
}
