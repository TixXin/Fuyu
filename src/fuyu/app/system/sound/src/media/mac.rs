use std::{path::PathBuf, sync::Arc};

use app_system_base::Result;
use fuyu_system_sound::media_session::Key;

use super::{
    Device, Hear, Output, Players, Program, Trouble,
    apple::{Apple, Bundled},
    outputs,
};

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

const SIGKILL: i32 = 9;

pub(super) fn kill_group(pid: u32) {
    if let Ok(pgid) = i32::try_from(pid)
        && pgid > 1
    {
        unsafe {
            kill(-pgid, SIGKILL);
        }
    }
}

pub struct System(Apple);

impl System {
    pub fn new(frameworks: Option<PathBuf>) -> Self {
        Self(Apple::new(Arc::new(Bundled::new(frameworks))))
    }
}

impl Device for System {
    fn open(&self, hear: Hear) -> std::result::Result<Box<dyn Players>, Trouble> {
        self.0.open(hear)
    }

    fn press(&self, key: Key) -> Result<()> {
        self.0.press(key)
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        outputs::outputs()
    }

    fn programs(&self) -> Result<Vec<Program>> {
        outputs::programs()
    }
}
