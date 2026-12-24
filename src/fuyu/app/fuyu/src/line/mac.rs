use std::{
    fs,
    io::Result,
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
};

use crate::places::Places;

pub struct Door(UnixListener);

fn path(places: &Places) -> PathBuf {
    places.data.join("open.sock")
}

impl Door {
    pub fn open(places: &Places) -> Result<Self> {
        drop(fs::remove_file(path(places)));
        UnixListener::bind(path(places)).map(Self)
    }

    pub fn next(&mut self) -> Result<UnixStream> {
        self.0.accept().map(|(caller, _)| caller)
    }
}

pub fn call(places: &Places) -> Result<UnixStream> {
    UnixStream::connect(path(places))
}
