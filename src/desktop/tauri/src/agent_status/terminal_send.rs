use plugin_base::{host_service, ServeError};

use fuyu_kernel::agent_status::control::{terminal_session, validate_send_inputs, ControlDirs, ControlSendResult};

use super::host::{dirs, switched_on, to_serve_error};
use crate::system::windows_home_dir;

#[host_service("agents.control.sendTerminal", timeout_ms = 25000)]
pub(crate) fn send_terminal(provider: String, session_id: String, text: String, steer: Option<bool>) -> Result<ControlSendResult, ServeError> {
    switched_on()?;
    validate_send_inputs("agents.control.sendTerminal", &provider, &session_id, &text, None, None, None).map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let dirs = ControlDirs { home: &home_dir, app: &app_dir, agent: &agent_dir };
    Ok(deliver(&dirs, &provider, &session_id, &text, steer.unwrap_or(false)))
}

#[cfg(not(target_os = "macos"))]
fn deliver(_dirs: &ControlDirs, _provider: &str, _session_id: &str, _text: &str, _steer: bool) -> ControlSendResult {
    terminal_session::rejected("UNSUPPORTED")
}

#[cfg(target_os = "macos")]
fn deliver_with_lock(run: impl FnOnce() -> Result<&'static str, &'static str>) -> ControlSendResult {
    let Some(_guard) = super::control::try_lock_desktop_send() else {
        return terminal_session::rejected("SESSION_BUSY");
    };
    match run() {
        Ok(mode) => ControlSendResult::accepted_l2(mode),
        Err(code) => terminal_session::rejected(code),
    }
}

#[cfg(target_os = "macos")]
fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str, steer: bool) -> ControlSendResult {
    deliver_with_lock(|| macos::deliver(dirs, provider, session_id, text, steer))
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use fuyu_kernel::agent_status::{
        control::{
            terminal_session::{self, AutomationPermission, FocusStep, TabScriptFailure, TerminalPlan, TerminalTarget},
            ControlDirs,
        },
        window_focus,
    };
    use fuyu_platform::macos::{
        accessibility, apps,
        terminal_tabs::{self, TabScriptError},
    };

    use super::super::paste_submit;
    use crate::platform::{input, session};

    const FOCUS_WAIT: Duration = Duration::from_millis(4000);
    const REFOCUS_AFTER: Duration = Duration::from_millis(1200);
    const PASTE_SETTLE: Duration = Duration::from_millis(250);
    const TURN_WAIT: Duration = Duration::from_millis(12_000);
    const POLL: Duration = Duration::from_millis(150);
    const TURN_POLL: Duration = Duration::from_millis(300);
    const SETTLE: Duration = Duration::from_millis(150);

    pub(super) fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str, steer: bool) -> Result<&'static str, &'static str> {
        if session::is_locked() {
            return Err("SCREEN_LOCKED");
        }
        let plan = terminal_session::plan_in(dirs, provider, session_id, text, steer)?;
        if !accessibility::is_trusted() || !input::can_post_keys() {
            return Err("NO_ACCESSIBILITY");
        }
        let pid = find_terminal_pid(&plan.target.app).ok_or("APP_NOT_RUNNING")?;
        let permission = terminal_tabs::automation_status(&plan.target.app, Some(pid))
            .map(AutomationPermission::from_os_status)
            .unwrap_or(AutomationPermission::Unknown(-1));
        terminal_session::automation_send_result(permission)?;
        focus_terminal(pid, &plan.target)?;
        let busy = terminal_session::ready_before_paste(
            || terminal_session::recheck_ready_in(dirs, provider, session_id, steer),
            || check_now(&plan.target),
        )?;
        paste_and_submit(&plan.target, text)?;
        if busy {
            return Ok(terminal_session::QUEUED_MODE);
        }
        wait_for_turn(dirs, provider, session_id, &plan, text).map(|()| terminal_session::MODE)
    }

    fn map_script_failure(error: TabScriptError) -> TabScriptFailure {
        match error {
            TabScriptError::NotAuthorized => TabScriptFailure::NotAuthorized,
            TabScriptError::TimedOut => TabScriptFailure::TimedOut,
        }
    }

    fn map_script_error(error: TabScriptError) -> &'static str {
        terminal_session::tab_script_error_code(map_script_failure(error))
    }

    fn find_terminal_pid(app: &str) -> Option<i32> {
        apps::regular_apps().into_iter().find_map(|(pid, path)| {
            (terminal_session::normalize_app(&window_focus::app_name(&path)) == Some(app))
                .then(|| i32::try_from(pid).ok())
                .flatten()
        })
    }

    fn check_step(target: &TerminalTarget) -> FocusStep {
        let front_app = apps::frontmost_path().map(|path| window_focus::app_name(&path));
        if terminal_session::check_terminal(front_app.as_deref(), Some(&target.tty), target).is_err() {
            return FocusStep::RetryNotFront;
        }
        let selected = terminal_tabs::selected_tty_checked(&target.app).map_err(map_script_failure);
        terminal_session::evaluate_tab_check(
            front_app.as_deref(),
            selected.as_ref().map(|value| value.as_deref()).map_err(|error| *error),
            target,
        )
    }

    fn check_now(target: &TerminalTarget) -> Result<(), &'static str> {
        match check_step(target) {
            FocusStep::Ready => Ok(()),
            FocusStep::Abort(code) => Err(code),
            FocusStep::RetryNotFront => Err("NOT_FRONT"),
            FocusStep::RetryWrongSession => Err("WRONG_SESSION"),
        }
    }

    fn focus_terminal(pid: i32, target: &TerminalTarget) -> Result<(), &'static str> {
        apps::activate(pid);
        thread::sleep(SETTLE);
        terminal_tabs::select_checked(&target.app, &target.tty).map_err(map_script_error)?;
        let started = Instant::now();
        let mut reselected = false;
        loop {
            thread::sleep(POLL);
            if session::is_locked() {
                return Err("SCREEN_LOCKED");
            }
            let step = check_step(target);
            let elapsed = started.elapsed();
            match step {
                FocusStep::Ready => return Ok(()),
                FocusStep::Abort(code) => return Err(code),
                FocusStep::RetryNotFront if elapsed >= REFOCUS_AFTER && elapsed < FOCUS_WAIT => {
                    apps::activate(pid);
                }
                FocusStep::RetryWrongSession if !reselected && elapsed >= REFOCUS_AFTER && elapsed < FOCUS_WAIT => {
                    reselected = terminal_tabs::select_checked(&target.app, &target.tty).map_err(map_script_error)?;
                }
                _ => {}
            }
            if elapsed >= FOCUS_WAIT {
                return Err(terminal_session::focus_timeout_code(step));
            }
        }
    }

    fn paste_and_submit(target: &TerminalTarget, text: &str) -> Result<(), &'static str> {
        paste_submit::macos::paste_and_submit(
            text,
            false,
            |_| {
                thread::sleep(PASTE_SETTLE);
                Ok(())
            },
            || check_now(target),
        )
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

#[cfg(test)]
fn submit_with<O: super::paste_submit::PasteSubmitOps>(ops: &mut O, text: &str) -> Result<(), &'static str> {
    super::paste_submit::paste_and_submit_with(ops, text)
}

#[cfg(test)]
mod tests {
    use fuyu_kernel::agent_status::control::terminal_session::{check_terminal, TerminalTarget};

    use super::submit_with;
    use crate::agent_status::paste_submit::tests::FakeOps;

    fn target() -> TerminalTarget {
        TerminalTarget {
            app: "ghostty".to_string(),
            tty: "/dev/ttys004".to_string(),
        }
    }

    #[test]
    fn terminal_submit_aborts_on_screen_lock_and_tab_focus_loss_before_enter() {
        let term = target();
        let mut locked_before_paste = FakeOps::with_check([true], || {
            check_terminal(Some("Ghostty"), Some("/dev/ttys004"), &term)
        });
        assert_eq!(submit_with(&mut locked_before_paste, "hello"), Err("SCREEN_LOCKED"));
        assert_eq!(locked_before_paste.events, vec!["check_lock"]);

        let mut locked_before_enter = FakeOps::with_check([false, true], || {
            check_terminal(Some("Ghostty"), Some("/dev/ttys004"), &term)
        });
        assert_eq!(submit_with(&mut locked_before_enter, "hello"), Err("SCREEN_LOCKED"));
        assert!(!locked_before_enter.events.contains(&"enter"));
        assert!(locked_before_enter.events.contains(&"restore"));

        let mut switched_tab = FakeOps::with_check([false, false, false], || {
            check_terminal(Some("Ghostty"), Some("/dev/ttys009"), &term)
        });
        assert_eq!(submit_with(&mut switched_tab, "hello"), Err("FOCUS_LOST"));
        assert!(!switched_tab.events.contains(&"enter"));
        assert!(switched_tab.events.contains(&"restore"));

        let mut unlocked = FakeOps::with_check([false, false, false], || {
            check_terminal(Some("Ghostty"), Some("/dev/ttys004"), &term)
        });
        assert_eq!(submit_with(&mut unlocked, "hello"), Ok(()));
        assert!(unlocked.events.contains(&"enter"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn failed_or_timed_out_send_releases_desktop_send_lock() {
        let denied = super::deliver_with_lock(|| Err("NO_AUTOMATION"));
        assert!(!denied.accepted);
        assert_eq!(denied.error_code.as_deref(), Some("NO_AUTOMATION"));

        let timed_out = super::deliver_with_lock(|| Err("WRONG_SESSION"));
        assert!(!timed_out.accepted);
        assert_eq!(timed_out.error_code.as_deref(), Some("WRONG_SESSION"));

        let held = crate::agent_status::control::try_lock_desktop_send();
        assert!(held.is_some());
        let busy = super::deliver_with_lock(|| Ok("terminal"));
        assert!(!busy.accepted);
        assert_eq!(busy.error_code.as_deref(), Some("SESSION_BUSY"));
        drop(held);

        let accepted = super::deliver_with_lock(|| Ok("terminal"));
        assert!(accepted.accepted);
        assert_eq!(accepted.mode.as_deref(), Some("terminal"));
    }
}
