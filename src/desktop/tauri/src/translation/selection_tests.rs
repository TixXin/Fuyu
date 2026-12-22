use std::{cell::Cell, time::Duration};

use super::{chosen_text, copy_through, fallback_original, terminal_text, wait_for_release, within_reach, AccessibleSelection, Captured, ClipboardPort, CopiedSelection, Reach, CAPTURE_SUSPEND};

type Picture = (usize, usize, Vec<u8>);

#[derive(Clone, Default, Debug, PartialEq)]
struct Content {
    text: Option<String>,
    image: Option<Picture>,
    files: Vec<String>,
}

fn text(text: &str) -> Content {
    Content { text: Some(text.to_owned()), ..Content::default() }
}

struct FakeClipboard {
    now: Content,
    copies: Option<Content>,
    restored: usize,
    version: u32,
    is_counted: bool,
    is_locked: bool,
    busy_reads: usize,
    slow_save: Duration,
    clock: Duration,
    history_paused_until: Duration,
}

impl FakeClipboard {
    fn holding(now: Content, copies: Option<Content>) -> Self {
        Self { now, copies, restored: 0, version: 1, is_counted: true, is_locked: false, busy_reads: 0, slow_save: Duration::ZERO, clock: Duration::ZERO, history_paused_until: Duration::ZERO }
    }

    fn read(&mut self) -> CopiedSelection {
        let copies = Cell::new(false);
        let copied = {
            let mut sent = Sent { clipboard: self, copies: &copies };
            copy_through(&mut sent, || copies.set(true), |_| {}, LIMIT, POLL)
        };
        assert_eq!(copies.get(), !self.is_locked);
        copied
    }
}

struct Sent<'a> {
    clipboard: &'a mut FakeClipboard,
    copies: &'a Cell<bool>,
}

impl Sent<'_> {
    fn arrive(&mut self) {
        if self.copies.get() {
            if let Some(copied) = self.clipboard.copies.take() {
                assert!(self.clipboard.clock < self.clipboard.history_paused_until, "the selection was recorded in the history");
                self.clipboard.now = copied;
                self.clipboard.version += 1;
            }
        }
    }
}

impl ClipboardPort for Sent<'_> {
    type Saved = Content;

    fn snapshot(&mut self) -> Option<Content> {
        self.clipboard.clock += self.clipboard.slow_save;
        (!self.clipboard.is_locked).then(|| self.clipboard.now.clone())
    }

    fn text(&mut self) -> Option<String> {
        self.arrive();
        if self.clipboard.busy_reads > 0 {
            self.clipboard.busy_reads -= 1;
            return None;
        }
        self.clipboard.now.text.clone()
    }

    fn put_back(&mut self, saved: &Content) -> Result<(), String> {
        self.clipboard.restored += 1;
        self.clipboard.now = saved.clone();
        Ok(())
    }

    fn version(&mut self) -> Option<u32> {
        self.arrive();
        self.clipboard.is_counted.then_some(self.clipboard.version)
    }

    fn keep_out_of_history(&mut self) {
        self.clipboard.history_paused_until = self.clipboard.clock + CAPTURE_SUSPEND;
    }
}

#[test]
fn copying_a_selection_puts_the_old_clipboard_back() {
    let picture = Content { image: Some((2, 1, vec![0; 8])), ..Content::default() };
    let files = Content { files: vec!["a.txt".to_string()], ..Content::default() };
    for before in [text("kept"), picture, files, Content::default()] {
        for is_counted in [true, false] {
            let mut clipboard = FakeClipboard { is_counted, ..FakeClipboard::holding(before.clone(), Some(text("picked"))) };
            let copied = clipboard.read();
            assert_eq!(copied.copied.as_deref(), Some("picked"));
            assert_eq!(copied.original, before.text);
            assert_eq!((clipboard.now, clipboard.restored), (before.clone(), 1));
        }
    }
}

#[test]
fn copying_a_picture_or_the_same_text_still_puts_the_old_clipboard_back() {
    let picture = Content { image: Some((2, 1, vec![0; 8])), ..Content::default() };
    let mut clipboard = FakeClipboard::holding(text("kept"), Some(picture));
    let copied = clipboard.read();
    assert_eq!((copied.original.as_deref(), copied.copied), (Some("kept"), None));
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));

    let rich = Content { files: vec!["html".to_string()], ..text("same") };
    let mut clipboard = FakeClipboard::holding(rich.clone(), Some(text("same")));
    let copied = clipboard.read();
    assert_eq!(copied.copied.as_deref(), Some("same"));
    assert_eq!((clipboard.now, clipboard.restored), (rich, 1));
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_never_replaced() {
    let mut clipboard = FakeClipboard { is_locked: true, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
    let copied = clipboard.read();
    assert_eq!((copied.original.as_deref(), copied.copied), (Some("kept"), None));
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 0));
}

#[test]
fn a_selection_copied_after_a_slow_save_stays_out_of_the_history() {
    let mut clipboard = FakeClipboard { slow_save: CAPTURE_SUSPEND * 2, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
    assert_eq!(clipboard.read().copied.as_deref(), Some("picked"));
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

#[test]
fn old_text_that_was_briefly_unreadable_is_not_taken_for_the_selection() {
    let mut clipboard = FakeClipboard { busy_reads: 1, ..FakeClipboard::holding(text("482913"), None) };
    let copied = clipboard.read();
    assert_eq!((copied.original, copied.copied), (None, None));
    assert_eq!((clipboard.now, clipboard.restored), (text("482913"), 0));
}

#[test]
fn copying_nothing_leaves_the_clipboard_alone_and_reports_no_selection() {
    let mut clipboard = FakeClipboard::holding(text("kept"), None);
    let mut pauses = 0;
    let copied = copy_through(&mut Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }, || {}, |_| pauses += 1, LIMIT, POLL);
    assert_eq!(copied.copied, None);
    assert_eq!(chosen_text(copied.original, copied.copied).as_deref(), Some("kept"));
    assert_eq!((clipboard.now, clipboard.restored, pauses), (text("kept"), 0, 10));
}

#[test]
fn a_terminal_with_nothing_selected_gets_no_keys_and_gives_no_text() {
    let untouched = || -> Option<String> { panic!("the terminal was sent keys") };
    assert_eq!(terminal_text(AccessibleSelection::Empty, untouched), None);
    assert_eq!(terminal_text(AccessibleSelection::Text("picked".to_string()), untouched).as_deref(), Some("picked"));
}

#[test]
fn a_terminal_that_cannot_be_read_is_copied_from_but_never_answers_with_the_old_clipboard() {
    assert_eq!(terminal_text(AccessibleSelection::Missing, || Some("picked".to_string())).as_deref(), Some("picked"));
    assert_eq!(terminal_text(AccessibleSelection::Missing, || None), None);
}

fn copied(original: Option<&str>, copied: Option<&str>) -> CopiedSelection {
    CopiedSelection { original: original.map(str::to_owned), original_private: false, copied: copied.map(str::to_owned) }
}

#[test]
fn a_window_that_runs_as_administrator_never_gets_the_old_clipboard_translated() {
    let untouched = || -> CopiedSelection { panic!("the window was sent keys") };
    assert_eq!(within_reach(Reach::Elevated, untouched), Captured::Elevated);
    assert_eq!(within_reach(Reach::Unsure, || copied(Some("old"), None)), Captured::Elevated);
    assert_eq!(within_reach(Reach::Unsure, || copied(Some("old"), Some("picked"))), Captured::Text("picked".to_string()));
}

#[test]
fn an_ordinary_window_with_nothing_selected_still_gives_the_clipboard_text() {
    assert_eq!(within_reach(Reach::Open, || copied(Some("old"), None)), Captured::Text("old".to_string()));
    assert_eq!(within_reach(Reach::Open, || copied(None, None)), Captured::Nothing);
    let private = CopiedSelection { original_private: true, ..copied(Some("482913"), None) };
    assert_eq!(within_reach(Reach::Open, || private), Captured::Nothing);
    assert_eq!(Captured::Elevated.into_text(), "");
}

const LIMIT: Duration = Duration::from_millis(100);
const POLL: Duration = Duration::from_millis(10);

#[test]
fn with_nothing_selected_a_private_or_secret_clipboard_is_never_used_as_the_selection() {
    assert_eq!(chosen_text(fallback_original(Some("482913".into()), true), None), None);
    assert_eq!(chosen_text(fallback_original(Some("ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345".into()), false), None), None);
    assert_eq!(chosen_text(fallback_original(Some("hello".into()), false), None).as_deref(), Some("hello"));
    assert_eq!(chosen_text(fallback_original(Some("482913".into()), true), Some("picked".into())).as_deref(), Some("picked"));
}

fn held_for(polls: usize) -> (bool, usize) {
    let checks = Cell::new(0);
    let pauses = Cell::new(0);
    let released = wait_for_release(
        || {
            checks.set(checks.get() + 1);
            checks.get() <= polls
        },
        |pause| {
            assert_eq!(pause, POLL);
            pauses.set(pauses.get() + 1);
        },
        LIMIT,
        POLL,
    );
    (released, pauses.get())
}

#[test]
fn copying_waits_until_the_hotkey_modifiers_are_released() {
    assert_eq!(held_for(0), (true, 0));
    assert_eq!(held_for(3), (true, 3));
    assert_eq!(held_for(10), (true, 10));
}

#[test]
fn copying_stops_waiting_at_the_limit_when_a_modifier_stays_down() {
    assert_eq!(held_for(11), (false, 10));
    assert_eq!(held_for(usize::MAX), (false, 10));
}

#[test]
fn a_changed_clipboard_is_the_selection_and_otherwise_the_old_text_is_kept() {
    assert_eq!(
        chosen_text(Some("hello".to_string()), Some("world".to_string())).as_deref(),
        Some("world")
    );
    assert_eq!(
        chosen_text(Some(" hello ".to_string()), Some("hello".to_string())).as_deref(),
        Some(" hello ")
    );
    assert_eq!(
        chosen_text(None, Some("picked".to_string())).as_deref(),
        Some("picked")
    );
    assert_eq!(chosen_text(None, None), None);
    assert_eq!(chosen_text(Some("   ".to_string()), None), None);
}
