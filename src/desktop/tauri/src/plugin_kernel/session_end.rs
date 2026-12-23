use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{main_host, node_status, start_in_background, stop_host};
use crate::win32::session_end::SessionEnd;

static TURN: Mutex<()> = Mutex::new(());

pub(super) fn changed(change: SessionEnd) {
    let (wanted, work): (bool, fn()) = match change {
        SessionEnd::Asked => (main_host::session_end_asked(), stop),
        SessionEnd::Confirmed => (main_host::stop_for_good(), stop),
        SessionEnd::Cancelled => (main_host::session_end_cancelled(), start_again),
    };
    if !wanted {
        return;
    }
    if let Err(error) = std::thread::Builder::new().name("plugin-host-session-end".into()).spawn(work) {
        eprintln!("[plugins-v3] could not follow the session ending ({change:?}): {error}");
    }
}

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn stop_and_hand_over_countdowns() {
    stop_host();
    crate::timer::background::timers().service.plugin_host_down();
}

fn stop() {
    let _turn = turn();
    if main_host::stopping() {
        stop_and_hand_over_countdowns();
    }
}

fn start_again() {
    let _turn = turn();
    stop_and_hand_over_countdowns();
    node_status::gate().resume();
    if !main_host::resume() {
        node_status::gate().stop();
        return;
    }
    eprintln!("[plugins-v3] the session goes on; starting the plugin host again");
    if let Err(error) = start_in_background() {
        eprintln!("[plugins-v3] {error}");
    }
}
