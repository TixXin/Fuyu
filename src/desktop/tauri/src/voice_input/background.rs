use std::sync::Arc;

use fuyu_kernel::voice_input::{engine, session, PLUGIN_ID, SHORTCUTS};

use crate::plugin_kernel::builtins::{self, Background};

use super::hotkey;

struct Shortcuts;

impl Background for Shortcuts {
    fn start(&self) -> Result<(), String> {
        super::sync_shortcut();
        hotkey::start()
    }

    fn stop(&self) {
        hotkey::stop();
        let _ = session::stop(false);
        engine::unload();
    }

    fn running(&self) -> bool {
        hotkey::running()
    }
}

pub(super) fn register() {
    if let Err(error) = builtins::register(PLUGIN_ID, SHORTCUTS, Arc::new(Shortcuts)) {
        eprintln!("[plugins-v3] {error}");
    }
}
