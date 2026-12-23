#[cfg(any(target_os = "macos", test))]
pub(super) trait PasteSubmitOps {
    type Saved;

    fn is_locked(&mut self) -> bool;
    fn wait_after_paste(&mut self, text: &str) -> Result<(), &'static str>;
    fn check_target(&mut self) -> Result<(), &'static str>;
    fn suspend_capture(&mut self);
    fn save_pasteboard(&mut self) -> Option<Self::Saved>;
    fn write_transient_text(&mut self, text: &str) -> bool;
    fn change_count(&mut self) -> isize;
    fn send_paste(&mut self);
    fn send_enter(&mut self);
    fn restore_pasteboard(&mut self, saved: &Self::Saved);
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn paste_and_submit_with<O: PasteSubmitOps>(ops: &mut O, text: &str) -> Result<(), &'static str> {
    if ops.is_locked() {
        return Err("SCREEN_LOCKED");
    }
    ops.suspend_capture();
    let Some(saved) = ops.save_pasteboard() else {
        return Err("PASTE_FAILED");
    };
    if !ops.write_transient_text(text) {
        ops.restore_pasteboard(&saved);
        return Err("PASTE_FAILED");
    }
    let written = ops.change_count();
    ops.send_paste();
    let outcome = match ops.wait_after_paste(text) {
        Err(code) => Err(code),
        Ok(()) => {
            if ops.is_locked() {
                Err("SCREEN_LOCKED")
            } else if ops.check_target().is_ok() {
                if ops.is_locked() {
                    Err("SCREEN_LOCKED")
                } else {
                    ops.send_enter();
                    Ok(())
                }
            } else if ops.is_locked() {
                Err("SCREEN_LOCKED")
            } else {
                Err("FOCUS_LOST")
            }
        }
    };
    if ops.change_count() == written {
        ops.restore_pasteboard(&saved);
    }
    outcome
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn wait_until_landed_with(
    mut sleep_step: impl FnMut(),
    mut is_locked: impl FnMut() -> bool,
    mut landed: impl FnMut() -> bool,
    mut timed_out: impl FnMut() -> bool,
) -> Result<(), &'static str> {
    loop {
        sleep_step();
        if is_locked() {
            return Err("SCREEN_LOCKED");
        }
        if landed() {
            return Ok(());
        }
        if timed_out() {
            return Err("PASTE_FAILED");
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) mod macos {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use fuyu_platform::macos::pasteboard;

    use crate::computer_control::keys::{Key, Modifiers};
    use crate::platform::{input, session};

    const CAPTURE_PAUSE: Duration = Duration::from_millis(4000);

    struct MacPasteSubmitOps<W, C> {
        wait_after_paste: W,
        check_target: C,
        queue: bool,
    }

    impl<W, C> super::PasteSubmitOps for MacPasteSubmitOps<W, C>
    where
        W: FnMut(&str) -> Result<(), &'static str>,
        C: FnMut() -> Result<(), &'static str>,
    {
        type Saved = pasteboard::SavedContents;

        fn is_locked(&mut self) -> bool {
            session::is_locked()
        }

        fn wait_after_paste(&mut self, text: &str) -> Result<(), &'static str> {
            (self.wait_after_paste)(text)
        }

        fn check_target(&mut self) -> Result<(), &'static str> {
            (self.check_target)()
        }

        fn suspend_capture(&mut self) {
            crate::clipboard_history::suspend_clipboard_capture(CAPTURE_PAUSE);
        }

        fn save_pasteboard(&mut self) -> Option<Self::Saved> {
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

        fn send_enter(&mut self) {
            if self.queue {
                input::send_key(Key::Enter, Modifiers { meta: true, ..Modifiers::default() });
            } else {
                input::send_enter();
            }
        }

        fn restore_pasteboard(&mut self, saved: &Self::Saved) {
            pasteboard::restore_contents(saved);
        }
    }

    pub(crate) fn paste_and_submit<W, C>(text: &str, queue: bool, wait_after_paste: W, check_target: C) -> Result<(), &'static str>
    where
        W: FnMut(&str) -> Result<(), &'static str>,
        C: FnMut() -> Result<(), &'static str>,
    {
        let mut ops = MacPasteSubmitOps {
            wait_after_paste,
            check_target,
            queue,
        };
        super::paste_and_submit_with(&mut ops, text)
    }

    pub(crate) fn wait_until_landed(
        poll: Duration,
        timeout: Duration,
        landed: impl FnMut() -> bool,
    ) -> Result<(), &'static str> {
        let started = Instant::now();
        super::wait_until_landed_with(
            || thread::sleep(poll),
            session::is_locked,
            landed,
            || started.elapsed() >= timeout,
        )
    }
}

#[cfg(test)]
#[path = "paste_submit_tests.rs"]
pub(super) mod tests;
