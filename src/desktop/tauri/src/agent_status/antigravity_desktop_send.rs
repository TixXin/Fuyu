use plugin_base::{host_service, ServeError};

use fuyu_kernel::agent_status::control::{antigravity_desktop, validate_send_inputs, ControlDirs, ControlSendResult};

use super::host::{dirs, switched_on, to_serve_error};
use crate::system::windows_home_dir;

#[host_service("agents.control.sendAntigravity", timeout_ms = 25000)]
pub(crate) fn send_antigravity(provider: String, session_id: String, text: String) -> Result<ControlSendResult, ServeError> {
    switched_on()?;
    validate_send_inputs("agents.control.sendAntigravity", &provider, &session_id, &text, None, None, None).map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let dirs = ControlDirs { home: &home_dir, app: &app_dir, agent: &agent_dir };
    Ok(deliver(&dirs, &provider, &session_id, &text))
}

#[cfg(not(target_os = "macos"))]
fn deliver(_dirs: &ControlDirs, _provider: &str, _session_id: &str, _text: &str) -> ControlSendResult {
    antigravity_desktop::rejected("UNSUPPORTED")
}

#[cfg(target_os = "macos")]
fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str) -> ControlSendResult {
    let Some(_guard) = super::control::try_lock_desktop_send() else {
        return antigravity_desktop::rejected("SESSION_BUSY");
    };
    match macos::deliver(dirs, provider, session_id, text) {
        Ok(()) => ControlSendResult::accepted_l2(antigravity_desktop::MODE),
        Err(code) => antigravity_desktop::rejected(code),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use fuyu_kernel::agent_status::control::{
        antigravity_desktop::{self, ComposerView, DesktopPlan},
        antigravity_desktop_ax as ax, ControlDirs,
    };

    use super::super::paste_submit;
    use crate::platform::{input, session};

    const FOCUS_WAIT: Duration = Duration::from_millis(4000);
    const REFOCUS_AFTER: Duration = Duration::from_millis(1200);
    const PASTE_WAIT: Duration = Duration::from_millis(1500);
    const TURN_WAIT: Duration = Duration::from_millis(12_000);
    const POLL: Duration = Duration::from_millis(150);
    const TURN_POLL: Duration = Duration::from_millis(300);
    const SETTLE: Duration = Duration::from_millis(150);

    pub(super) fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str) -> Result<(), &'static str> {
        if session::is_locked() {
            return Err("SCREEN_LOCKED");
        }
        let plan = antigravity_desktop::plan_in(dirs, provider, session_id)?;
        if !ax::trusted() || !input::can_post_keys() {
            return Err("NO_ACCESSIBILITY");
        }
        let pid = ax::antigravity_pid().ok_or("APP_NOT_RUNNING")?;
        let view = open_session(pid, &plan)?;
        if !view.is_blank() {
            return Err("INPUT_NOT_EMPTY");
        }
        paste_submit::macos::paste_and_submit(
            text,
            false,
            |pasted| paste_submit::macos::wait_until_landed(POLL, PASTE_WAIT, || ax::read_view(pid).holds(pasted)),
            || {
                let view = ax::read_view(pid);
                super::verify_composer_view(&view, &plan.session_id, text)
            },
        )?;
        wait_for_turn(dirs, &plan, text)
    }

    fn open_session(pid: i32, plan: &DesktopPlan) -> Result<ComposerView, &'static str> {
        ax::bring_to_front(pid);
        thread::sleep(SETTLE);
        if !ax::select_session(pid, &plan.session_id, plan.folder.as_deref()) {
            return Err("WRONG_SESSION");
        }
        let started = Instant::now();
        let mut refocused = false;
        loop {
            thread::sleep(POLL);
            if session::is_locked() {
                return Err("SCREEN_LOCKED");
            }
            let view = ax::read_view(pid);
            let checked = antigravity_desktop::check_composer(&view, &plan.session_id);
            match checked {
                Ok(()) => return Ok(view),
                Err("NOT_IN_INPUT") if !refocused && started.elapsed() >= REFOCUS_AFTER => {
                    refocused = ax::focus_composer(pid);
                }
                Err("NOT_FRONT") if started.elapsed() >= REFOCUS_AFTER => {
                    ax::bring_to_front(pid);
                }
                _ => {}
            }
            if started.elapsed() >= FOCUS_WAIT {
                return Err(checked.err().unwrap_or("NOT_IN_INPUT"));
            }
        }
    }

    fn wait_for_turn(dirs: &ControlDirs, plan: &DesktopPlan, text: &str) -> Result<(), &'static str> {
        let started = Instant::now();
        while started.elapsed() < TURN_WAIT {
            thread::sleep(TURN_POLL);
            if antigravity_desktop::turn_started_in(dirs, plan, text) {
                return Ok(());
            }
        }
        Err("DELIVERY_FAILED")
    }
}

#[cfg(any(target_os = "macos", test))]
fn verify_composer_view(view: &antigravity_desktop::ComposerView, session_id: &str, text: &str) -> Result<(), &'static str> {
    antigravity_desktop::check_composer(view, session_id).map_err(|_| "FOCUS_LOST")?;
    if !view.holds(text) {
        return Err("FOCUS_LOST");
    }
    Ok(())
}

#[cfg(test)]
fn submit_with<O: super::paste_submit::PasteSubmitOps>(ops: &mut O, text: &str) -> Result<(), &'static str> {
    super::paste_submit::paste_and_submit_with(ops, text)
}

#[cfg(test)]
mod tests {
    use fuyu_kernel::agent_status::control::antigravity_desktop::ComposerView;

    use super::{submit_with, verify_composer_view};
    use crate::agent_status::paste_submit::tests::FakeOps;

    fn valid_view(text: &str) -> ComposerView {
        ComposerView {
            front: true,
            web_url: Some("https://antigravity.local/c/ag-session-1".to_string()),
            role: Some("AXTextArea".to_string()),
            description: Some("Message input".to_string()),
            value: Some(text.to_string()),
        }
    }

    #[test]
    fn antigravity_desktop_submit_rechecks_screen_lock_before_paste_and_before_enter() {
        let mut locked_before_paste = FakeOps::with_check([true], || {
            verify_composer_view(&valid_view("hello"), "ag-session-1", "hello")
        });
        assert_eq!(submit_with(&mut locked_before_paste, "hello"), Err("SCREEN_LOCKED"));
        assert_eq!(locked_before_paste.events, vec!["check_lock"]);

        let mut locked_before_enter = FakeOps::with_check([false, true], || {
            verify_composer_view(&valid_view("hello"), "ag-session-1", "hello")
        });
        assert_eq!(submit_with(&mut locked_before_enter, "hello"), Err("SCREEN_LOCKED"));
        assert!(!locked_before_enter.events.contains(&"enter"));
        assert!(locked_before_enter.events.contains(&"restore"));

        let mut unlocked = FakeOps::with_check([false, false, false], || {
            verify_composer_view(&valid_view("hello"), "ag-session-1", "hello")
        });
        assert_eq!(submit_with(&mut unlocked, "hello"), Ok(()));
        assert!(unlocked.events.contains(&"enter"));
    }
}
