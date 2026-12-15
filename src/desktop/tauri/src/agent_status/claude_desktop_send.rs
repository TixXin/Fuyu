use plugin_base::{host_service, ServeError};

use fuyu_kernel::agent_status::control::{claude_desktop, validate_send_inputs, ControlDirs, ControlSendResult};

use super::host::{dirs, switched_on, to_serve_error};
use crate::system::windows_home_dir;

#[host_service("agents.control.sendDesktop", timeout_ms = 25000)]
pub(crate) fn send_desktop(provider: String, session_id: String, text: String) -> Result<ControlSendResult, ServeError> {
    switched_on()?;
    validate_send_inputs("agents.control.sendDesktop", &provider, &session_id, &text, None, None, None).map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let dirs = ControlDirs { home: &home_dir, app: &app_dir, agent: &agent_dir };
    Ok(deliver(&dirs, &provider, &session_id, &text))
}

#[cfg(not(target_os = "macos"))]
fn deliver(_dirs: &ControlDirs, _provider: &str, _session_id: &str, _text: &str) -> ControlSendResult {
    claude_desktop::rejected("UNSUPPORTED")
}

#[cfg(target_os = "macos")]
fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str) -> ControlSendResult {
    use std::sync::atomic::{AtomicBool, Ordering};

    static SENDING: AtomicBool = AtomicBool::new(false);
    if SENDING.swap(true, Ordering::SeqCst) {
        return claude_desktop::rejected("SESSION_BUSY");
    }
    let result = macos::deliver(dirs, provider, session_id, text);
    SENDING.store(false, Ordering::SeqCst);
    match result {
        Ok(()) => ControlSendResult::accepted_l2(claude_desktop::MODE),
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
    use fuyu_platform::macos::pasteboard;

    use crate::platform::{input, session};

    const FOCUS_WAIT: Duration = Duration::from_millis(4000);
    const REFOCUS_AFTER: Duration = Duration::from_millis(1200);
    const PASTE_WAIT: Duration = Duration::from_millis(1500);
    const TURN_WAIT: Duration = Duration::from_millis(12_000);
    const POLL: Duration = Duration::from_millis(150);
    const TURN_POLL: Duration = Duration::from_millis(300);
    const SETTLE: Duration = Duration::from_millis(150);
    const CAPTURE_PAUSE: Duration = Duration::from_millis(4000);

    pub(super) fn deliver(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str) -> Result<(), &'static str> {
        if session::is_locked() {
            return Err("SCREEN_LOCKED");
        }
        let plan = claude_desktop::plan_in(dirs, provider, session_id)?;
        if !ax::trusted() || !input::can_post_keys() {
            return Err("NO_ACCESSIBILITY");
        }
        let pid = ax::claude_pid().ok_or("APP_NOT_RUNNING")?;
        let view = open_session(pid, &plan)?;
        if !view.is_blank() {
            return Err("INPUT_NOT_EMPTY");
        }
        paste(pid, text)?;
        let view = ax::read_view(pid);
        claude_desktop::check_composer(&view, plan.target.title.as_deref()).map_err(|_| "FOCUS_LOST")?;
        if !view.holds(text) {
            return Err("FOCUS_LOST");
        }
        input::send_enter();
        wait_for_turn(dirs, &plan, text)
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

    fn paste(pid: i32, text: &str) -> Result<(), &'static str> {
        crate::clipboard_history::suspend_clipboard_capture(CAPTURE_PAUSE);
        let saved = pasteboard::save_contents();
        if !pasteboard::write_transient_text(text) {
            pasteboard::restore_contents(&saved);
            return Err("PASTE_FAILED");
        }
        let written = pasteboard::change_count();
        input::send_paste_shortcut();
        let started = Instant::now();
        let landed = loop {
            thread::sleep(POLL);
            if ax::read_view(pid).holds(text) {
                break true;
            }
            if started.elapsed() >= PASTE_WAIT {
                break false;
            }
        };
        if pasteboard::change_count() == written {
            pasteboard::restore_contents(&saved);
        }
        if landed {
            Ok(())
        } else {
            Err("PASTE_FAILED")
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
