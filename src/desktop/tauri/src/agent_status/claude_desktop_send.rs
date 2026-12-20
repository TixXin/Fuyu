use plugin_base::{host_service, ServeError};

use fuyu_kernel::agent_status::control::{claude_desktop, validate_send_inputs, ControlDirs, ControlSendResult};

use super::host::{dirs, switched_on, to_serve_error};
use crate::system::windows_home_dir;

#[host_service("agents.control.sendDesktop", timeout_ms = 25000)]
pub(crate) fn send_desktop(provider: String, session_id: String, text: String, steer: Option<bool>) -> Result<ControlSendResult, ServeError> {
    switched_on()?;
    validate_send_inputs("agents.control.sendDesktop", &provider, &session_id, &text, None, None, None).map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let dirs = ControlDirs { home: &home_dir, app: &app_dir, agent: &agent_dir };
    Ok(deliver(&dirs, &provider, &session_id, &text, steer.unwrap_or(false)))
}

#[cfg(not(target_os = "macos"))]
fn deliver(_dirs: &ControlDirs, _provider: &str, _session_id: &str, _text: &str, _steer: bool) -> ControlSendResult {
    claude_desktop::rejected("UNSUPPORTED")
}

#[cfg(target_os = "macos")]
fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str, steer: bool) -> ControlSendResult {
    let Some(_guard) = super::control::try_lock_desktop_send() else {
        return claude_desktop::rejected("SESSION_BUSY");
    };
    match macos::deliver(dirs, provider, session_id, text, steer) {
        Ok(mode) => ControlSendResult::accepted_l2(mode),
        Err(code) => claude_desktop::rejected(code),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use fuyu_kernel::agent_status::claude_desktop_focus;
    use fuyu_kernel::agent_status::control::{
        claude_desktop::{self, ComposerView, DesktopPlan},
        claude_desktop_ax as ax, ControlDirs,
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

    pub(super) fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str, steer: bool) -> Result<&'static str, &'static str> {
        if session::is_locked() {
            return Err("SCREEN_LOCKED");
        }
        let plan = claude_desktop::plan_in(dirs, provider, session_id, steer)?;
        if !ax::trusted() || !input::can_post_keys() {
            return Err("NO_ACCESSIBILITY");
        }
        let pid = ax::claude_pid().ok_or("APP_NOT_RUNNING")?;
        let view = open_session(pid, &plan)?;
        if !view.is_blank() {
            return Err("INPUT_NOT_EMPTY");
        }
        paste_submit::macos::paste_and_submit(
            text,
            plan.busy,
            |pasted| paste_submit::macos::wait_until_landed(POLL, PASTE_WAIT, || ax::read_view(pid).holds(pasted)),
            || {
                let view = ax::read_view(pid);
                super::verify_composer_view(&view, plan.target.title.as_deref(), text)
            },
        )?;
        if plan.busy {
            paste_submit::macos::wait_until_landed(POLL, PASTE_WAIT, || ax::read_view(pid).is_blank()).map_err(|_| "DELIVERY_FAILED")?;
            return Ok(claude_desktop::QUEUED_MODE);
        }
        wait_for_turn(dirs, &plan, text).map(|()| claude_desktop::MODE)
    }

    fn open_session(pid: i32, plan: &DesktopPlan) -> Result<ComposerView, &'static str> {
        ax::bring_to_front(pid);
        thread::sleep(SETTLE);
        if !claude_desktop_focus::open(&plan.target) {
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
            let checked = claude_desktop::check_composer(&view, plan.target.title.as_deref());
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
            if claude_desktop::turn_started_in(dirs, plan, text) {
                return Ok(());
            }
        }
        Err("DELIVERY_FAILED")
    }
}

#[cfg(any(target_os = "macos", test))]
fn verify_composer_view(view: &claude_desktop::ComposerView, title: Option<&str>, text: &str) -> Result<(), &'static str> {
    claude_desktop::check_composer(view, title).map_err(|_| "FOCUS_LOST")?;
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
    use fuyu_kernel::agent_status::control::claude_desktop::ComposerView;

    use super::{submit_with, verify_composer_view};
    use crate::agent_status::paste_submit::tests::FakeOps;

    fn valid_view(text: &str) -> ComposerView {
        ComposerView {
            front: true,
            web_title: Some("Demo - Claude Code".to_string()),
            role: Some("AXTextArea".to_string()),
            classes: vec!["ProseMirror".to_string()],
            value: Some(text.to_string()),
        }
    }

    #[test]
    fn claude_desktop_submit_rechecks_screen_lock_before_paste_and_before_enter() {
        let mut locked_before_paste = FakeOps::with_check([true], || {
            verify_composer_view(&valid_view("hello"), Some("Demo"), "hello")
        });
        assert_eq!(submit_with(&mut locked_before_paste, "hello"), Err("SCREEN_LOCKED"));
        assert_eq!(locked_before_paste.events, vec!["check_lock"]);

        let mut locked_before_enter = FakeOps::with_check([false, true], || {
            verify_composer_view(&valid_view("hello"), Some("Demo"), "hello")
        });
        assert_eq!(submit_with(&mut locked_before_enter, "hello"), Err("SCREEN_LOCKED"));
        assert!(!locked_before_enter.events.contains(&"enter"));
        assert!(locked_before_enter.events.contains(&"restore"));

        let mut unlocked = FakeOps::with_check([false, false, false], || {
            verify_composer_view(&valid_view("hello"), Some("Demo"), "hello")
        });
        assert_eq!(submit_with(&mut unlocked, "hello"), Ok(()));
        assert!(unlocked.events.contains(&"enter"));
    }
}
