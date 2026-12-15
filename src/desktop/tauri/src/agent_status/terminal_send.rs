use plugin_base::{host_service, ServeError};

use fuyu_kernel::agent_status::control::{terminal_session, validate_send_inputs, ControlDirs, ControlSendResult};

use super::host::{dirs, switched_on, to_serve_error};
use crate::system::windows_home_dir;

#[host_service("agents.control.sendTerminal", timeout_ms = 25000)]
pub(crate) fn send_terminal(provider: String, session_id: String, text: String) -> Result<ControlSendResult, ServeError> {
    switched_on()?;
    validate_send_inputs("agents.control.sendTerminal", &provider, &session_id, &text, None, None, None).map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let dirs = ControlDirs { home: &home_dir, app: &app_dir, agent: &agent_dir };
    Ok(deliver(&dirs, &provider, &session_id, &text))
}

#[cfg(not(target_os = "macos"))]
fn deliver(_dirs: &ControlDirs, _provider: &str, _session_id: &str, _text: &str) -> ControlSendResult {
    terminal_session::rejected("UNSUPPORTED")
}

#[cfg(target_os = "macos")]
fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str) -> ControlSendResult {
    let Some(_guard) = super::control::try_lock_desktop_send() else {
        return terminal_session::rejected("SESSION_BUSY");
    };
    match macos::deliver(dirs, provider, session_id, text) {
        Ok(()) => ControlSendResult::accepted_l2(terminal_session::MODE),
        Err(code) => terminal_session::rejected(code),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use fuyu_kernel::agent_status::{
        control::{
            terminal_session::{self, TerminalPlan, TerminalTarget},
            ControlDirs,
        },
        window_focus,
    };
    use fuyu_platform::macos::{accessibility, apps, pasteboard, terminal_tabs};

    use crate::platform::{input, session};

    const FOCUS_WAIT: Duration = Duration::from_millis(4000);
    const REFOCUS_AFTER: Duration = Duration::from_millis(1200);
    const PASTE_SETTLE: Duration = Duration::from_millis(250);
    const TURN_WAIT: Duration = Duration::from_millis(12_000);
    const POLL: Duration = Duration::from_millis(150);
    const TURN_POLL: Duration = Duration::from_millis(300);
    const SETTLE: Duration = Duration::from_millis(150);
    const CAPTURE_PAUSE: Duration = Duration::from_millis(4000);

    pub(super) fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str) -> Result<(), &'static str> {
        if session::is_locked() {
            return Err("SCREEN_LOCKED");
        }
        let plan = terminal_session::plan_in(dirs, provider, session_id, text)?;
        if !accessibility::is_trusted() || !input::can_post_keys() {
            return Err("NO_ACCESSIBILITY");
        }
        let pid = find_terminal_pid(&plan.target.app).ok_or("APP_NOT_RUNNING")?;
        focus_terminal(pid, &plan.target)?;
        paste_and_submit(&plan.target, text)?;
        wait_for_turn(dirs, provider, session_id, &plan, text)
    }

    fn find_terminal_pid(app: &str) -> Option<i32> {
        apps::regular_apps().into_iter().find_map(|(pid, path)| {
            (terminal_session::normalize_app(&window_focus::app_name(&path)) == Some(app))
                .then(|| i32::try_from(pid).ok())
                .flatten()
        })
    }

    fn check_now(target: &TerminalTarget) -> Result<(), &'static str> {
        let front_app = apps::frontmost_path().map(|path| window_focus::app_name(&path));
        if terminal_session::check_terminal(front_app.as_deref(), Some(&target.tty), target).is_err() {
            return Err("NOT_FRONT");
        }
        let selected = terminal_tabs::selected_tty(&target.app);
        terminal_session::check_terminal(front_app.as_deref(), selected.as_deref(), target)
    }

    fn focus_terminal(pid: i32, target: &TerminalTarget) -> Result<(), &'static str> {
        apps::activate(pid);
        thread::sleep(SETTLE);
        terminal_tabs::select(&target.app, &target.tty);
        let started = Instant::now();
        let mut reselected = false;
        loop {
            thread::sleep(POLL);
            let checked = check_now(target);
            match checked {
                Ok(()) => return Ok(()),
                Err("NOT_FRONT") if started.elapsed() >= REFOCUS_AFTER => {
                    apps::activate(pid);
                }
                Err("WRONG_SESSION") if !reselected && started.elapsed() >= REFOCUS_AFTER => {
                    reselected = terminal_tabs::select(&target.app, &target.tty);
                }
                _ => {}
            }
            if started.elapsed() >= FOCUS_WAIT {
                return Err(checked.err().unwrap_or("NOT_FRONT"));
            }
        }
    }

    fn paste_and_submit(target: &TerminalTarget, text: &str) -> Result<(), &'static str> {
        crate::clipboard_history::suspend_clipboard_capture(CAPTURE_PAUSE);
        let saved = pasteboard::save_contents();
        if !pasteboard::write_transient_text(text) {
            pasteboard::restore_contents(&saved);
            return Err("PASTE_FAILED");
        }
        let written = pasteboard::change_count();
        input::send_paste_shortcut();
        thread::sleep(PASTE_SETTLE);
        let still_there = check_now(target).is_ok();
        if still_there {
            input::send_enter();
        }
        if pasteboard::change_count() == written {
            pasteboard::restore_contents(&saved);
        }
        if still_there {
            Ok(())
        } else {
            Err("FOCUS_LOST")
        }
    }

    fn wait_for_turn(
        dirs: &ControlDirs,
        provider: &str,
        session_id: &str,
        plan: &TerminalPlan,
        text: &str,
    ) -> Result<(), &'static str> {
        let started = Instant::now();
        while started.elapsed() < TURN_WAIT {
            thread::sleep(TURN_POLL);
            if terminal_session::turn_started_in(dirs, provider, session_id, &plan.cursor, text) {
                return Ok(());
            }
        }
        Err("DELIVERY_FAILED")
    }
}
