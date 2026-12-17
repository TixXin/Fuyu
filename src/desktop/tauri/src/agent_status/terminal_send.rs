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

#[cfg(any(target_os = "macos", test))]
trait PasteSubmitOps {
    type Saved;

    fn is_locked(&mut self) -> bool;
    fn check_target(&mut self) -> Result<(), &'static str>;
    fn suspend_capture(&mut self);
    fn save_pasteboard(&mut self) -> Self::Saved;
    fn write_transient_text(&mut self, text: &str) -> bool;
    fn change_count(&mut self) -> isize;
    fn send_paste(&mut self);
    fn settle(&mut self);
    fn send_enter(&mut self);
    fn restore_pasteboard(&mut self, saved: &Self::Saved);
}

#[cfg(any(target_os = "macos", test))]
fn paste_and_submit_with<O: PasteSubmitOps>(ops: &mut O, text: &str) -> Result<(), &'static str> {
    if ops.is_locked() {
        return Err("SCREEN_LOCKED");
    }
    ops.suspend_capture();
    let saved = ops.save_pasteboard();
    if !ops.write_transient_text(text) {
        ops.restore_pasteboard(&saved);
        return Err("PASTE_FAILED");
    }
    let written = ops.change_count();
    ops.send_paste();
    ops.settle();
    let outcome = if ops.is_locked() {
        Err("SCREEN_LOCKED")
    } else if ops.check_target().is_ok() {
        ops.send_enter();
        Ok(())
    } else {
        Err("FOCUS_LOST")
    };
    if ops.change_count() == written {
        ops.restore_pasteboard(&saved);
    }
    outcome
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
            if session::is_locked() {
                return Err("SCREEN_LOCKED");
            }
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

    struct MacPasteSubmitOps<'a> {
        target: &'a TerminalTarget,
    }

    impl super::PasteSubmitOps for MacPasteSubmitOps<'_> {
        type Saved = pasteboard::SavedContents;

        fn is_locked(&mut self) -> bool {
            session::is_locked()
        }

        fn check_target(&mut self) -> Result<(), &'static str> {
            check_now(self.target)
        }

        fn suspend_capture(&mut self) {
            crate::clipboard_history::suspend_clipboard_capture(CAPTURE_PAUSE);
        }

        fn save_pasteboard(&mut self) -> Self::Saved {
            pasteboard::save_contents()
        }

        fn write_transient_text(&mut self, text: &str) -> bool {
            pasteboard::write_transient_text(text)
        }

        fn change_count(&mut self) -> isize {
            pasteboard::change_count()
        }

        fn send_paste(&mut self) {
            input::send_paste_shortcut();
        }

        fn settle(&mut self) {
            thread::sleep(PASTE_SETTLE);
        }

        fn send_enter(&mut self) {
            input::send_enter();
        }

        fn restore_pasteboard(&mut self, saved: &Self::Saved) {
            pasteboard::restore_contents(saved);
        }
    }

    fn paste_and_submit(target: &TerminalTarget, text: &str) -> Result<(), &'static str> {
        let mut ops = MacPasteSubmitOps { target };
        super::paste_and_submit_with(&mut ops, text)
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
mod tests {
    use std::collections::VecDeque;

    use super::{paste_and_submit_with, PasteSubmitOps};

    struct FakeOps {
        locked: VecDeque<bool>,
        target_ok: bool,
        write_ok: bool,
        count: isize,
        bump_count_after_paste: bool,
        events: Vec<&'static str>,
    }

    impl FakeOps {
        fn new(locked: impl IntoIterator<Item = bool>) -> Self {
            Self {
                locked: locked.into_iter().collect(),
                target_ok: true,
                write_ok: true,
                count: 10,
                bump_count_after_paste: false,
                events: Vec::new(),
            }
        }
    }

    impl PasteSubmitOps for FakeOps {
        type Saved = &'static str;

        fn is_locked(&mut self) -> bool {
            self.events.push("check_lock");
            self.locked.pop_front().unwrap_or(false)
        }

        fn check_target(&mut self) -> Result<(), &'static str> {
            self.events.push("check_target");
            if self.target_ok {
                Ok(())
            } else {
                Err("NOT_FRONT")
            }
        }

        fn suspend_capture(&mut self) {
            self.events.push("suspend");
        }

        fn save_pasteboard(&mut self) -> Self::Saved {
            self.events.push("save");
            "saved"
        }

        fn write_transient_text(&mut self, _text: &str) -> bool {
            self.events.push("write");
            if self.write_ok {
                self.count += 1;
            }
            self.write_ok
        }

        fn change_count(&mut self) -> isize {
            self.count
        }

        fn send_paste(&mut self) {
            self.events.push("paste");
            if self.bump_count_after_paste {
                self.count += 1;
            }
        }

        fn settle(&mut self) {
            self.events.push("settle");
        }

        fn send_enter(&mut self) {
            self.events.push("enter");
        }

        fn restore_pasteboard(&mut self, _saved: &Self::Saved) {
            self.events.push("restore");
        }
    }

    #[test]
    fn aborts_with_screen_locked_before_paste_without_touching_clipboard_or_keys() {
        let mut ops = FakeOps::new([true]);
        assert_eq!(paste_and_submit_with(&mut ops, "hello"), Err("SCREEN_LOCKED"));
        assert_eq!(ops.events, vec!["check_lock"]);
    }

    #[test]
    fn aborts_with_screen_locked_before_enter_and_restores_clipboard_without_pressing_enter() {
        let mut ops = FakeOps::new([false, true]);
        assert_eq!(paste_and_submit_with(&mut ops, "hello"), Err("SCREEN_LOCKED"));
        assert_eq!(
            ops.events,
            vec!["check_lock", "suspend", "save", "write", "paste", "settle", "check_lock", "restore"]
        );
    }

    #[test]
    fn checks_lock_before_paste_and_before_enter_on_normal_delivery_and_focus_loss() {
        let mut ok_ops = FakeOps::new([false, false]);
        assert_eq!(paste_and_submit_with(&mut ok_ops, "hello"), Ok(()));
        assert_eq!(
            ok_ops.events,
            vec!["check_lock", "suspend", "save", "write", "paste", "settle", "check_lock", "check_target", "enter", "restore"]
        );

        let mut lost_ops = FakeOps::new([false, false]);
        lost_ops.target_ok = false;
        assert_eq!(paste_and_submit_with(&mut lost_ops, "hello"), Err("FOCUS_LOST"));
        assert_eq!(
            lost_ops.events,
            vec!["check_lock", "suspend", "save", "write", "paste", "settle", "check_lock", "check_target", "restore"]
        );

        let mut user_copied = FakeOps::new([false, true]);
        user_copied.bump_count_after_paste = true;
        assert_eq!(paste_and_submit_with(&mut user_copied, "hello"), Err("SCREEN_LOCKED"));
        assert!(!user_copied.events.contains(&"enter"));
        assert!(!user_copied.events.contains(&"restore"));
    }
}
