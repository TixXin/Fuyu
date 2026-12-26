use std::{io, path::Path, time::Duration};

use app_market::update::{Plan, Runs, Start};

pub struct Here;

fn not_yet() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "Fuyu does not update itself on a Mac yet")
}

impl Runs for Here {
    fn gone(&self, _: u32, _: Duration) -> bool {
        false
    }

    fn install(&self, _: &Path) -> io::Result<bool> {
        Err(not_yet())
    }

    fn start(&self, _: &Path) -> io::Result<Box<dyn Start>> {
        Err(not_yet())
    }
}

pub fn hand_over(_: &Plan) -> io::Result<()> {
    Err(not_yet())
}

pub fn browse(_: &str) -> io::Result<()> {
    Err(not_yet())
}
