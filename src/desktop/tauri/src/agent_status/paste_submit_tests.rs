use std::{cell::Cell, collections::VecDeque};

use super::{paste_and_submit_with, wait_until_landed_with, PasteSubmitOps};

pub(crate) struct FakeOps<C = fn() -> Result<(), &'static str>> {
    pub(crate) locked: VecDeque<bool>,
    pub(crate) wait_result: Result<(), &'static str>,
    pub(crate) save_ok: bool,
    pub(crate) write_ok: bool,
    pub(crate) count: isize,
    pub(crate) bump_count_after_paste: bool,
    pub(crate) check_target: C,
    pub(crate) events: Vec<&'static str>,
}

impl FakeOps<fn() -> Result<(), &'static str>> {
    pub(crate) fn new(locked: impl IntoIterator<Item = bool>) -> Self {
        Self {
            locked: locked.into_iter().collect(),
            wait_result: Ok(()),
            save_ok: true,
            write_ok: true,
            count: 10,
            bump_count_after_paste: false,
            check_target: || Ok(()),
            events: Vec::new(),
        }
    }
}

impl<C> FakeOps<C>
where
    C: FnMut() -> Result<(), &'static str>,
{
    pub(crate) fn with_check(locked: impl IntoIterator<Item = bool>, check_target: C) -> Self {
        Self {
            locked: locked.into_iter().collect(),
            wait_result: Ok(()),
            save_ok: true,
            write_ok: true,
            count: 10,
            bump_count_after_paste: false,
            check_target,
            events: Vec::new(),
        }
    }
}

impl<C> PasteSubmitOps for FakeOps<C>
where
    C: FnMut() -> Result<(), &'static str>,
{
    type Saved = &'static str;

    fn is_locked(&mut self) -> bool {
        self.events.push("check_lock");
        self.locked.pop_front().unwrap_or(false)
    }

    fn wait_after_paste(&mut self, _text: &str) -> Result<(), &'static str> {
        self.events.push("wait_paste");
        self.wait_result
    }

    fn check_target(&mut self) -> Result<(), &'static str> {
        self.events.push("check_target");
        (self.check_target)()
    }

    fn suspend_capture(&mut self) {
        self.events.push("suspend");
    }

    fn save_pasteboard(&mut self) -> Option<Self::Saved> {
        self.events.push("save");
        self.save_ok.then_some("saved")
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
fn a_clipboard_that_is_in_use_is_left_alone_and_nothing_is_pasted() {
    let mut ops = FakeOps::new([false]);
    ops.save_ok = false;
    assert_eq!(paste_and_submit_with(&mut ops, "hello"), Err("PASTE_FAILED"));
    assert_eq!(ops.events, vec!["check_lock", "suspend", "save"]);
}

#[test]
fn aborts_with_screen_locked_before_enter_and_restores_clipboard_without_pressing_enter() {
    let mut ops = FakeOps::new([false, true]);
    assert_eq!(paste_and_submit_with(&mut ops, "hello"), Err("SCREEN_LOCKED"));
    assert_eq!(
        ops.events,
        vec!["check_lock", "suspend", "save", "write", "paste", "wait_paste", "check_lock", "restore"]
    );

    let mut locked_right_before_enter = FakeOps::new([false, false, true]);
    assert_eq!(paste_and_submit_with(&mut locked_right_before_enter, "hello"), Err("SCREEN_LOCKED"));
    assert_eq!(
        locked_right_before_enter.events,
        vec!["check_lock", "suspend", "save", "write", "paste", "wait_paste", "check_lock", "check_target", "check_lock", "restore"]
    );
}

#[test]
fn checks_lock_before_paste_and_before_enter_on_normal_delivery_and_focus_loss() {
    let mut ok_ops = FakeOps::new([false, false, false]);
    assert_eq!(paste_and_submit_with(&mut ok_ops, "hello"), Ok(()));
    assert_eq!(
        ok_ops.events,
        vec![
            "check_lock",
            "suspend",
            "save",
            "write",
            "paste",
            "wait_paste",
            "check_lock",
            "check_target",
            "check_lock",
            "enter",
            "restore",
        ]
    );

    let mut lost_ops = FakeOps::with_check([false, false, false], || Err("NOT_FRONT"));
    assert_eq!(paste_and_submit_with(&mut lost_ops, "hello"), Err("FOCUS_LOST"));
    assert_eq!(
        lost_ops.events,
        vec!["check_lock", "suspend", "save", "write", "paste", "wait_paste", "check_lock", "check_target", "check_lock", "restore"]
    );

    let mut locked_during_target_check = FakeOps::with_check([false, false, true], || Err("NOT_FRONT"));
    assert_eq!(paste_and_submit_with(&mut locked_during_target_check, "hello"), Err("SCREEN_LOCKED"));
    assert!(!locked_during_target_check.events.contains(&"enter"));

    let mut user_copied = FakeOps::new([false, true]);
    user_copied.bump_count_after_paste = true;
    assert_eq!(paste_and_submit_with(&mut user_copied, "hello"), Err("SCREEN_LOCKED"));
    assert!(!user_copied.events.contains(&"enter"));
    assert!(!user_copied.events.contains(&"restore"));
}

#[test]
fn wait_for_paste_aborts_immediately_when_screen_locks() {
    let mut locks = VecDeque::from([false, true]);
    let checks = Cell::new(0usize);
    let result = wait_until_landed_with(
        || checks.set(checks.get() + 1),
        || locks.pop_front().unwrap_or(false),
        || false,
        || checks.get() >= 5,
    );
    assert_eq!(result, Err("SCREEN_LOCKED"));
    assert_eq!(checks.get(), 2);

    let timeout_checks = Cell::new(0usize);
    let timed_out = wait_until_landed_with(
        || timeout_checks.set(timeout_checks.get() + 1),
        || false,
        || false,
        || timeout_checks.get() >= 3,
    );
    assert_eq!(timed_out, Err("PASTE_FAILED"));
    assert_eq!(timeout_checks.get(), 3);
}
