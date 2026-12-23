use std::{cell::Cell, rc::Rc, time::Duration};

use super::{
    chosen_text, copy_through, fallback_original, finish, from_terminal, or_accessible, pause_history_during, refusal, resume, unless_sensitive, wait_for_release, within_reach, AccessibleSelection, Captured, ClipboardPort, Clock, Copied, CopiedSelection, Reach, Source, Unfinished, CAPTURE_SUSPEND,
    LATE_COPY_LIMIT, LATE_COPY_SUSPEND, MODIFIER_RELEASE_WAIT, PUT_BACK_LIMIT, SEND_LIMIT,
};

type Picture = (usize, usize, Vec<u8>);

#[derive(Clone, Default, Debug, PartialEq)]
struct Content {
    text: Option<String>,
    image: Option<Picture>,
    files: Vec<String>,
    is_private: bool,
    is_only_unrecorded: bool,
}

fn text(text: &str) -> Content {
    Content { text: Some(text.to_owned()), ..Content::default() }
}

fn private(text: &str) -> Content {
    Content { text: Some(text.to_owned()), is_private: true, ..Content::default() }
}

fn unrecorded(text: &str) -> Content {
    Content { is_only_unrecorded: true, ..private(text) }
}

#[derive(Clone, Default)]
struct FakeClock(Rc<Cell<Duration>>);

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        self.0.get()
    }

    fn pause(&mut self, duration: Duration) {
        self.0.set(self.0.get() + duration);
    }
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
    clock: FakeClock,
    is_front_kept: bool,
    is_browser_in_front: bool,
    source: Source,
    is_own: bool,
    acted_at: Option<Duration>,
    answered_at: Duration,
    arrives_at: Duration,
    busy_until: Duration,
    then: Option<(Duration, Content, Source)>,
    history_paused_until: Rc<Cell<Duration>>,
    has_left_owner: bool,
    saves_left: usize,
}

impl FakeClipboard {
    fn holding(now: Content, copies: Option<Content>) -> Self {
        Self { now, copies, restored: 0, version: 1, is_counted: true, is_locked: false, busy_reads: 0, slow_save: Duration::ZERO, clock: FakeClock::default(), is_front_kept: true, is_browser_in_front: false, source: Source::Target, is_own: false, acted_at: None, answered_at: Duration::ZERO, arrives_at: Duration::ZERO, busy_until: Duration::ZERO, then: None, history_paused_until: Rc::default(), has_left_owner: false, saves_left: usize::MAX }
    }

    fn ask(&mut self) -> (Copied, bool) {
        let (copied, is_sent, unfinished) = self.start(None);
        self.answered_at = self.clock.now();
        if let Some(unfinished) = unfinished {
            assert!(self.finish(unfinished, false).is_none());
        }
        (copied, is_sent)
    }

    fn finish(&mut self, unfinished: Unfinished<Content>, is_wanted: bool) -> Option<Unfinished<Content>> {
        self.finish_until(unfinished, if is_wanted { Duration::ZERO } else { Duration::MAX })
    }

    fn finish_until(&mut self, unfinished: Unfinished<Content>, wanted_at: Duration) -> Option<Unfinished<Content>> {
        let mut clock = self.clock.clone();
        let now = self.clock.clone();
        finish(&mut Sent { clipboard: self, copies: &Cell::new(true) }, &mut clock, unfinished, || now.now() >= wanted_at, POLL)
    }

    fn resume(&mut self, left: Unfinished<Content>) -> Option<Unfinished<Content>> {
        resume(&mut Sent { clipboard: self, copies: &Cell::new(true) }, left)
    }

    fn start(&mut self, resumed: Option<Unfinished<Content>>) -> (Copied, bool, Option<Unfinished<Content>>) {
        let copies = Cell::new(false);
        let mut clock = self.clock.clone();
        let is_front_kept = self.is_front_kept;
        let refused = |taken| refusal(taken, is_front_kept, Reach::Open, true);
        let (copied, unfinished) = copy_through(&mut Sent { clipboard: self, copies: &copies }, &mut clock, resumed, refused, || copies.set(true), LIMIT, POLL);
        (copied, copies.get(), unfinished)
    }

    fn read(&mut self) -> CopiedSelection {
        match self.ask() {
            (Copied::Done(selection), is_sent) => {
                assert!(is_sent);
                selection
            }
            (copied, _) => panic!("{copied:?}"),
        }
    }
}

struct Sent<'a> {
    clipboard: &'a mut FakeClipboard,
    copies: &'a Cell<bool>,
}

impl Sent<'_> {
    fn pause_history(&mut self, duration: Duration) {
        let paused_until = &self.clipboard.history_paused_until;
        paused_until.set(paused_until.get().max(self.clipboard.clock.now() + duration));
    }

    fn arrive(&mut self) {
        let now = self.clipboard.clock.now();
        if self.copies.get() && now >= self.clipboard.arrives_at {
            if let Some(copied) = self.clipboard.copies.take() {
                assert!(self.clipboard.clock.now() < self.clipboard.history_paused_until.get(), "the selection was recorded in the history");
                self.clipboard.now = copied;
                self.clipboard.is_own = false;
                self.clipboard.version += 1;
            }
        }
        if let Some((_, content, source)) = self.clipboard.then.take_if(|(at, ..)| now >= *at) {
            assert!(source != Source::Target || now < self.clipboard.history_paused_until.get(), "the selection was recorded in the history");
            self.clipboard.now = content;
            self.clipboard.source = source;
            self.clipboard.is_own = false;
            self.clipboard.version += 1;
        }
    }
}

impl ClipboardPort for Sent<'_> {
    type Saved = Content;

    fn snapshot(&mut self) -> Option<Content> {
        let slow_save = self.clipboard.slow_save;
        self.clipboard.clock.pause(slow_save);
        let can_save = !self.clipboard.is_locked && self.clipboard.saves_left > 0;
        self.clipboard.saves_left = self.clipboard.saves_left.saturating_sub(1);
        can_save.then(|| self.clipboard.now.clone())
    }

    fn text(&mut self) -> Option<String> {
        self.arrive();
        if self.clipboard.busy_reads > 0 {
            self.clipboard.busy_reads -= 1;
            return None;
        }
        self.clipboard.now.text.clone()
    }

    fn is_private(&mut self) -> bool {
        self.clipboard.now.is_private
    }

    fn may_use_unrecorded(&mut self) -> bool {
        self.clipboard.is_browser_in_front && self.clipboard.now.is_only_unrecorded
    }

    fn source(&mut self) -> Source {
        if self.clipboard.is_own { Source::Unowned } else { self.clipboard.source }
    }

    fn target_left_owner(&mut self) {
        self.clipboard.has_left_owner = true;
    }

    fn has_target_left_owner(&mut self) -> bool {
        self.clipboard.has_left_owner
    }

    fn user_acted(&mut self) -> Option<bool> {
        Some(self.clipboard.acted_at.is_some_and(|at| self.clipboard.clock.now() >= at))
    }

    fn put_back(&mut self, saved: &Content) -> Result<(), String> {
        if self.clipboard.clock.now() < self.clipboard.busy_until {
            return Err("in use".to_string());
        }
        self.clipboard.restored += 1;
        self.clipboard.now = saved.clone();
        self.clipboard.is_own = true;
        self.clipboard.version += 1;
        Ok(())
    }

    fn version(&mut self) -> Option<u32> {
        self.arrive();
        self.clipboard.is_counted.then_some(self.clipboard.version)
    }

    fn keep_out_of_history(&mut self) {
        self.pause_history(CAPTURE_SUSPEND);
    }

    fn keep_late_copy_out_of_history(&mut self) {
        self.pause_history(LATE_COPY_SUSPEND);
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
fn something_another_program_puts_on_the_clipboard_is_neither_the_selection_nor_replaced() {
    for (content, source) in [(text("482913"), Source::Other), (Content::default(), Source::Cleared)] {
        let mut clipboard = FakeClipboard { source, ..FakeClipboard::holding(text("kept"), Some(content.clone())) };
        let read = clipboard.read();
        assert_eq!((read.original, read.copied), (None, None), "{source:?}");
        assert_eq!((clipboard.now, clipboard.restored), (content, 0));
    }
}

fn unowned(content: Content) -> FakeClipboard {
    FakeClipboard { has_left_owner: true, source: Source::Unowned, arrives_at: POLL * 2, ..FakeClipboard::holding(text("kept"), Some(content)) }
}

#[test]
fn a_copy_that_nobody_signed_is_used_but_not_replaced_by_the_old_clipboard() {
    let picture = Content { image: Some((2, 1, vec![0; 8])), ..Content::default() };
    for (content, answer) in [(text("482913"), Some("482913")), (picture, None), (private("482913"), None)] {
        for saves_left in [usize::MAX, 1] {
            let mut clipboard = FakeClipboard { saves_left, ..unowned(content.clone()) };
            assert_eq!(clipboard.ask(), (copied(None, answer), true));
            assert_eq!((clipboard.now, clipboard.restored, clipboard.answered_at), (content.clone(), 0, LIMIT), "{saves_left}");
        }
    }
}

#[test]
fn the_selection_that_follows_a_copy_nobody_signed_is_used_and_that_copy_is_put_back() {
    for foreign in [text("482913"), private("482913")] {
        let then = Some((POLL * 5, text("picked"), Source::Target));
        let mut clipboard = FakeClipboard { then, ..unowned(foreign.clone()) };
        assert_eq!(clipboard.read().copied.as_deref(), Some("picked"));
        assert_eq!((clipboard.now, clipboard.restored), (foreign, 1));
    }
}

#[test]
fn a_selection_that_comes_late_does_not_replace_a_copy_nobody_signed() {
    let then = Some((LIMIT + POLL * 3, text("late"), Source::Target));
    let mut clipboard = FakeClipboard { then, ..unowned(text("482913")) };
    assert_eq!(clipboard.read().copied.as_deref(), Some("482913"));
    assert_eq!((clipboard.now, clipboard.restored), (text("482913"), 1));
}

#[test]
fn a_copy_nobody_signed_is_kept_once_the_program_in_front_has_left_an_owner() {
    let mut clipboard = FakeClipboard::holding(text("kept"), Some(text("picked")));
    assert_eq!(clipboard.read().copied.as_deref(), Some("picked"));
    clipboard.source = Source::Unowned;
    clipboard.copies = Some(text("482913"));
    assert_eq!(clipboard.ask(), (copied(None, Some("482913")), true));
    assert_eq!((clipboard.now, clipboard.restored), (text("482913"), 1));
}

#[test]
fn a_program_that_never_left_an_owner_is_read_and_the_old_clipboard_put_back_every_time() {
    let mut clipboard = FakeClipboard { has_left_owner: false, ..unowned(text("picked")) };
    for restored in 1..=3 {
        let asked_at = clipboard.clock.now();
        clipboard.arrives_at = asked_at + POLL * 2;
        clipboard.copies = Some(text("picked"));
        assert_eq!(clipboard.ask(), (copied(Some("kept"), Some("picked")), true));
        assert_eq!((clipboard.now.clone(), clipboard.restored, clipboard.answered_at), (text("kept"), restored, asked_at + POLL * 2));
    }
}

#[test]
fn a_second_request_after_a_copy_nobody_signed_puts_that_copy_back() {
    let mut clipboard = unowned(text("482913"));
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    let resumed = clipboard.resume(left);
    clipboard.source = Source::Target;
    clipboard.copies = Some(text("second"));
    let (answer, _, _) = clipboard.start(resumed);
    assert_eq!(answer, copied(Some("482913"), Some("second")));
    assert_eq!((clipboard.now, clipboard.restored), (text("482913"), 1));
}

#[test]
fn what_the_user_copies_before_the_selection_arrives_is_left_on_the_clipboard() {
    let mut clipboard = FakeClipboard { acted_at: Some(POLL * 2), arrives_at: POLL * 3, ..FakeClipboard::holding(text("kept"), Some(text("mine"))) };
    assert_eq!(clipboard.read().copied.as_deref(), Some("mine"));
    assert_eq!((clipboard.now, clipboard.restored), (text("mine"), 0));
}

#[test]
fn a_clipboard_in_use_is_restored_after_the_answer() {
    let mut clipboard = FakeClipboard { busy_until: PUT_BACK_LIMIT / 2, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
    let (answer, _, unfinished) = clipboard.start(None);
    assert_eq!(answer, copied(Some("kept"), Some("picked")));
    assert_eq!((clipboard.clock.now(), clipboard.now.clone()), (Duration::ZERO, text("picked")));
    assert!(clipboard.finish(unfinished.unwrap(), false).is_none());
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

#[test]
fn something_copied_while_the_restore_waits_is_not_replaced_unless_the_same_program_added_to_its_copy() {
    for (source, now, restored) in [(Source::Other, "newer", 0), (Source::Unknown, "newer", 0), (Source::Target, "kept", 1)] {
        let then = Some((POLL * 3, text("newer"), source));
        let mut clipboard = FakeClipboard { busy_until: POLL * 5, then, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
        assert_eq!(clipboard.read().copied.as_deref(), Some("picked"));
        assert_eq!((clipboard.now, clipboard.restored), (text(now), restored), "{source:?}");
    }
}

#[test]
fn a_new_request_during_the_restore_keeps_the_old_clipboard_and_not_the_first_selection() {
    let mut clipboard = FakeClipboard { busy_until: POLL, ..FakeClipboard::holding(text("kept"), Some(text("first"))) };
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    let resumed = resume(&mut Sent { clipboard: &mut clipboard, copies: &Cell::new(false) }, left);
    clipboard.clock.pause(POLL);
    clipboard.copies = Some(text("second"));
    let (answer, _, unfinished) = clipboard.start(resumed);
    assert_eq!(answer, copied(Some("kept"), Some("second")));
    assert!(unfinished.is_none());
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

fn late(arrives_at: Duration) -> FakeClipboard {
    FakeClipboard { arrives_at, ..FakeClipboard::holding(text("kept"), Some(text("late"))) }
}

#[test]
fn a_selection_that_arrives_after_the_answer_does_not_replace_the_old_clipboard() {
    for arrives_at in [LIMIT + POLL, CAPTURE_SUSPEND + POLL, LATE_COPY_LIMIT] {
        let mut clipboard = late(arrives_at);
        let copied = clipboard.read();
        assert_eq!((copied.original.as_deref(), copied.copied, clipboard.answered_at), (Some("kept"), None, LIMIT));
        assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1), "{arrives_at:?}");
    }
}

#[test]
fn a_late_copy_that_may_be_the_users_own_is_left_on_the_clipboard() {
    let arrives_at = LIMIT + POLL * 5;
    let acted = FakeClipboard { acted_at: Some(LIMIT + POLL), ..late(arrives_at) };
    let unknown = FakeClipboard { source: Source::Unknown, ..late(arrives_at) };
    let other = FakeClipboard { source: Source::Other, ..late(arrives_at) };
    for mut clipboard in [acted, unknown, other] {
        assert_eq!(clipboard.read().copied, None);
        assert_eq!((clipboard.now, clipboard.restored), (text("late"), 0));
    }
}

#[test]
fn a_new_request_does_not_take_a_late_selection_for_the_old_clipboard() {
    let mut clipboard = late(LIMIT + POLL);
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    assert_eq!(clipboard.clock.now(), LIMIT);
    clipboard.clock.pause(POLL);
    let resumed = resume(&mut Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }, left);
    clipboard.copies = Some(text("second"));
    let (answer, _, unfinished) = clipboard.start(resumed);
    assert_eq!(answer, copied(Some("kept"), Some("second")));
    assert!(unfinished.is_none());
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

fn pressed_twice(arrives_at: Duration, again_at: Duration, acted_at: Option<Duration>) -> FakeClipboard {
    let mut clipboard = FakeClipboard { acted_at, then: Some((again_at, text("late again"), Source::Target)), ..late(arrives_at) };
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    clipboard.clock.pause(POLL);
    let resumed = resume(&mut Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }, left);
    let (_, is_sent, unfinished) = clipboard.start(resumed);
    assert!(is_sent);
    if let Some(unfinished) = unfinished {
        assert!(clipboard.finish(unfinished, false).is_none());
    }
    clipboard.clock.pause(LATE_COPY_LIMIT);
    Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }.version();
    clipboard
}

#[test]
fn when_a_slow_program_answers_both_of_two_requests_late_the_old_clipboard_is_still_put_back() {
    let taken_over = LIMIT + POLL;
    let answered = taken_over + LIMIT;
    for (arrives_at, again_at) in [(taken_over, answered + POLL * 9), (taken_over + POLL * 3, answered + POLL * 9), (answered + POLL * 3, answered + POLL * 9)] {
        let clipboard = pressed_twice(arrives_at, again_at, None);
        assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 2), "{arrives_at:?} {again_at:?}");
    }
}

#[test]
fn something_the_user_copies_between_two_late_answers_is_left_on_the_clipboard() {
    let arrives_at = LIMIT + POLL * 4;
    let clipboard = pressed_twice(arrives_at, arrives_at + LIMIT * 3, Some(arrives_at + LIMIT * 2));
    assert_eq!((clipboard.now, clipboard.restored), (text("late again"), 1));
}

#[test]
fn a_third_request_after_the_first_restore_still_waits_for_the_second_answer() {
    let mut clipboard = late(LIMIT + POLL * 3);
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    let (_, _, unfinished) = clipboard.start(Some(left));
    assert_eq!((clipboard.now.clone(), clipboard.restored), (text("kept"), 1));
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    clipboard.then = Some((clipboard.clock.now() + LIMIT * 2, text("late again"), Source::Target));
    let resumed = resume(&mut Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }, left);
    let (_, _, unfinished) = clipboard.start(resumed);
    assert!(clipboard.finish(unfinished.unwrap(), false).is_none());
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 2));
}

fn pressed_as_a_copy_arrives(source: Source, is_first_copy: bool) -> (FakeClipboard, Option<Unfinished<Content>>) {
    let arrives_at = if is_first_copy { LIMIT + POLL * 5 / 2 } else { POLL * 5 / 2 };
    let pressed_at = arrives_at - POLL / 4;
    let first = if is_first_copy { None } else { Some(text("picked")) };
    let then = Some((arrives_at, text("late"), source));
    let mut clipboard = FakeClipboard { busy_until: LIMIT * 2, acted_at: Some(pressed_at), then, ..FakeClipboard::holding(text("kept"), first) };
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish_until(unfinished.unwrap(), pressed_at);
    assert!(clipboard.then.is_none());
    let resumed = left.and_then(|left| clipboard.resume(left));
    (clipboard, resumed)
}

#[test]
fn a_new_request_pressed_just_as_a_late_copy_arrives_keeps_the_old_clipboard() {
    for is_first_copy in [true, false] {
        let (mut clipboard, resumed) = pressed_as_a_copy_arrives(Source::Target, is_first_copy);
        assert!(resumed.is_some(), "{is_first_copy}");
        clipboard.acted_at = None;
        clipboard.busy_until = Duration::ZERO;
        clipboard.copies = Some(text("second"));
        let (answer, _, unfinished) = clipboard.start(resumed);
        assert_eq!(answer, copied(Some("kept"), Some("second")));
        assert!(unfinished.is_none());
        assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1), "{is_first_copy}");
    }
}

#[test]
fn a_new_request_pressed_just_as_another_program_copies_starts_from_that_copy() {
    for source in [Source::Other, Source::Unknown] {
        for is_first_copy in [true, false] {
            let (clipboard, resumed) = pressed_as_a_copy_arrives(source, is_first_copy);
            assert!(resumed.is_none(), "{source:?} {is_first_copy}");
            assert_eq!((clipboard.now, clipboard.restored), (text("late"), 0));
        }
    }
}

#[test]
fn a_late_copy_stays_out_of_the_history_while_the_second_hotkey_is_held() {
    let mut clipboard = late(LIMIT * 20);
    let (_, _, unfinished) = clipboard.start(None);
    clipboard.finish_until(unfinished.unwrap(), CAPTURE_SUSPEND).unwrap();
    let mut clock = clipboard.clock.clone();
    let paused_until = clipboard.history_paused_until.clone();
    pause_history_during(&mut Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }, || {
        clock.pause(MODIFIER_RELEASE_WAIT);
        assert!(clock.now() < paused_until.get(), "the selection was recorded in the history");
    });
    assert_eq!(paused_until.get(), clock.now() + CAPTURE_SUSPEND);
}

fn cleared_first(then: (Duration, Content, Source)) -> FakeClipboard {
    FakeClipboard { source: Source::Cleared, arrives_at: LIMIT - POLL, then: Some(then), ..FakeClipboard::holding(text("kept"), Some(Content::default())) }
}

#[test]
fn a_selection_that_arrives_after_its_program_cleared_the_clipboard_does_not_replace_the_old_one() {
    let arrives_at = LIMIT + POLL * 3;
    let mut clipboard = cleared_first((arrives_at, text("late"), Source::Target));
    assert_eq!(clipboard.ask(), (copied(None, None), true));
    assert_eq!((clipboard.answered_at, clipboard.now, clipboard.restored), (LIMIT, text("kept"), 1));

    let other = cleared_first((arrives_at, text("late"), Source::Other));
    let acted = FakeClipboard { acted_at: Some(LIMIT + POLL), ..cleared_first((arrives_at, text("late"), Source::Target)) };
    for mut clipboard in [other, acted] {
        assert_eq!(clipboard.ask(), (copied(None, None), true));
        assert_eq!((clipboard.now, clipboard.restored), (text("late"), 0));
    }
}

#[test]
fn a_new_request_while_the_clipboard_is_cleared_keeps_the_old_one() {
    let mut clipboard = cleared_first((LIMIT * 100, text("never"), Source::Other));
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    let resumed = clipboard.resume(left);
    clipboard.source = Source::Target;
    clipboard.copies = Some(text("second"));
    let (answer, _, unfinished) = clipboard.start(resumed);
    assert_eq!(answer, copied(Some("kept"), Some("second")));
    assert!(clipboard.finish(unfinished.unwrap(), false).is_none());
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

#[test]
fn a_new_request_after_the_clipboard_was_cleared_late_does_not_wait_for_the_time_limit() {
    let mut clipboard = FakeClipboard { source: Source::Cleared, arrives_at: LIMIT + POLL * 2, ..FakeClipboard::holding(text("kept"), Some(Content::default())) };
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish_until(unfinished.unwrap(), LIMIT + POLL * 5).unwrap();
    assert!(clipboard.clock.now() <= LIMIT + POLL * 7);
    let resumed = clipboard.resume(left);
    clipboard.source = Source::Target;
    clipboard.copies = Some(text("second"));
    let (answer, _, _) = clipboard.start(resumed);
    assert_eq!(answer, copied(Some("kept"), Some("second")));
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

#[test]
fn private_content_that_was_cleared_is_never_put_back() {
    let arrives_at = LIMIT + POLL * 6;
    for cleared_at in [POLL * 2, LIMIT - POLL, LIMIT + POLL * 2] {
        for (before, now, restored) in [(private("482913"), "late", 0), (text("kept"), "kept", 1)] {
            let then = Some((arrives_at, text("late"), Source::Target));
            let mut clipboard = FakeClipboard { source: Source::Cleared, arrives_at: cleared_at, then, ..FakeClipboard::holding(before, Some(Content::default())) };
            clipboard.ask();
            clipboard.clock.pause(POLL * 6);
            Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }.version();
            assert_eq!((clipboard.now, clipboard.restored), (text(now), restored), "{cleared_at:?}");
        }
    }
}

#[test]
fn private_content_cleared_just_before_the_selection_arrives_is_not_put_back() {
    let then = Some((POLL * 4, text("picked"), Source::Target));
    let mut clipboard = FakeClipboard { source: Source::Cleared, arrives_at: POLL * 2, then, ..FakeClipboard::holding(private("482913"), Some(Content::default())) };
    assert_eq!(clipboard.read().copied.as_deref(), Some("picked"));
    assert_eq!((clipboard.now, clipboard.restored), (text("picked"), 0));
}

#[test]
fn private_content_cleared_while_the_restore_waits_is_let_go() {
    for (before, is_kept) in [(private("482913"), false), (text("kept"), true)] {
        let mut clipboard = FakeClipboard { busy_until: LIMIT * 2, ..FakeClipboard::holding(before, Some(text("picked"))) };
        let (_, _, unfinished) = clipboard.start(None);
        clipboard.then = Some((POLL * 3, Content::default(), Source::Cleared));
        assert_eq!(clipboard.finish_until(unfinished.unwrap(), LIMIT).is_some(), is_kept);
        assert_eq!((clipboard.now, clipboard.restored), (Content::default(), 0));
    }
}

#[test]
fn a_copy_marked_private_is_not_used_and_the_old_clipboard_is_put_back() {
    for is_counted in [true, false] {
        let mut clipboard = FakeClipboard { is_counted, ..FakeClipboard::holding(text("kept"), Some(private("482913"))) };
        assert_eq!(clipboard.read(), CopiedSelection::default());
        assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
    }

    let mut clipboard = FakeClipboard { acted_at: Some(POLL), arrives_at: POLL * 2, ..FakeClipboard::holding(text("kept"), Some(private("482913"))) };
    assert_eq!(clipboard.read(), CopiedSelection::default());
    assert_eq!((clipboard.now, clipboard.restored), (private("482913"), 0));
}

#[test]
fn a_selection_a_browser_only_keeps_out_of_the_history_is_still_used() {
    let mut clipboard = FakeClipboard { is_browser_in_front: true, ..FakeClipboard::holding(text("kept"), Some(unrecorded("picked"))) };
    assert_eq!(clipboard.ask(), (copied(Some("kept"), Some("picked")), true));
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));

    for (is_browser_in_front, copy) in [(true, private("482913")), (false, unrecorded("482913"))] {
        let mut clipboard = FakeClipboard { is_browser_in_front, ..FakeClipboard::holding(text("kept"), Some(copy)) };
        assert_eq!(clipboard.read(), CopiedSelection::default(), "{is_browser_in_front}");
        assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
    }
}

#[test]
fn what_a_browser_kept_out_of_the_history_earlier_is_not_taken_for_the_selection() {
    let mut clipboard = FakeClipboard { is_browser_in_front: true, ..FakeClipboard::holding(unrecorded("482913"), None) };
    let CopiedSelection { original, original_private, copied } = clipboard.read();
    assert_eq!(chosen_text(fallback_original(original, original_private), copied), None);
}

#[test]
fn private_content_is_put_back_with_its_mark() {
    let mut clipboard = FakeClipboard::holding(private("482913"), Some(text("picked")));
    assert_eq!(clipboard.read().copied.as_deref(), Some("picked"));
    assert_eq!((clipboard.now, clipboard.restored), (private("482913"), 1));
}

#[test]
fn nothing_is_read_from_a_program_that_keeps_secrets() {
    let untouched = || -> Captured { panic!("the program was read") };
    assert_eq!(unless_sensitive(true, untouched), Captured::Nothing);
    assert_eq!(unless_sensitive(false, || Captured::Text("picked".to_string())), Captured::Text("picked".to_string()));
}

#[test]
fn a_new_request_that_is_refused_still_puts_the_old_clipboard_back() {
    let mut clipboard = late(LIMIT + POLL);
    let (_, _, unfinished) = clipboard.start(None);
    let left = clipboard.finish(unfinished.unwrap(), true).unwrap();
    clipboard.clock.pause(POLL);
    let resumed = resume(&mut Sent { clipboard: &mut clipboard, copies: &Cell::new(true) }, left);
    clipboard.is_front_kept = false;
    let (answer, is_sent, unfinished) = clipboard.start(resumed);
    assert_eq!((answer, is_sent), (Copied::Dropped, false));
    assert!(clipboard.finish(unfinished.unwrap(), false).is_none());
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_never_replaced() {
    let mut clipboard = FakeClipboard { is_locked: true, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
    assert_eq!(clipboard.ask(), (Copied::Unsaved, false));
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 0));
}

#[test]
fn a_selection_copied_after_a_slow_save_stays_out_of_the_history() {
    let mut clipboard = FakeClipboard { slow_save: SEND_LIMIT, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
    assert_eq!(clipboard.read().copied.as_deref(), Some("picked"));
    assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 1));
}

#[test]
fn no_keys_are_sent_when_saving_took_too_long_or_another_window_came_to_the_front() {
    let slow = FakeClipboard { slow_save: SEND_LIMIT + POLL, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
    let moved = FakeClipboard { is_front_kept: false, ..FakeClipboard::holding(text("kept"), Some(text("picked"))) };
    for (mut clipboard, answer) in [(slow, Copied::Unsaved), (moved, Copied::Dropped)] {
        assert_eq!(clipboard.ask(), (answer, false));
        assert_eq!((clipboard.now, clipboard.restored), (text("kept"), 0));
    }
}

#[test]
fn an_app_that_must_not_be_read_or_reached_is_checked_again_before_the_keys() {
    assert_eq!(refusal(SEND_LIMIT, true, Reach::Open, true), None);
    assert_eq!(refusal(SEND_LIMIT, true, Reach::Unsure, true), None);
    assert_eq!(refusal(SEND_LIMIT, true, Reach::Open, false), Some(Copied::Dropped));
    assert_eq!(refusal(SEND_LIMIT, true, Reach::Elevated, true), Some(Copied::Dropped));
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
    let copied = clipboard.read();
    assert_eq!(copied.copied, None);
    assert_eq!(chosen_text(copied.original, copied.copied).as_deref(), Some("kept"));
    assert_eq!((clipboard.now, clipboard.restored, clipboard.answered_at), (text("kept"), 0, LIMIT));
}

#[test]
fn a_terminal_with_nothing_selected_gets_no_keys_and_gives_no_text() {
    let untouched = || -> Copied { panic!("the terminal was sent keys") };
    assert_eq!(from_terminal(AccessibleSelection::Empty, untouched), copied(None, None));
    assert_eq!(from_terminal(AccessibleSelection::Text("picked".to_string()), untouched), copied(None, Some("picked")));
}

#[test]
fn a_terminal_that_cannot_be_read_is_copied_from_but_never_answers_with_the_old_clipboard() {
    assert_eq!(from_terminal(AccessibleSelection::Missing, || copied(Some("old"), Some("picked"))), copied(None, Some("picked")));
    assert_eq!(from_terminal(AccessibleSelection::Missing, || copied(Some("old"), None)), copied(None, None));
    assert_eq!(from_terminal(AccessibleSelection::Missing, || Copied::Busy), Copied::Busy);
}

fn copied(original: Option<&str>, copied: Option<&str>) -> Copied {
    Copied::Done(CopiedSelection { original: original.map(str::to_owned), original_private: false, copied: copied.map(str::to_owned) })
}

#[test]
fn a_window_that_runs_as_administrator_never_gets_the_old_clipboard_translated() {
    let untouched = || -> Copied { panic!("the window was sent keys") };
    assert_eq!(within_reach(Reach::Elevated, untouched), Captured::Elevated);
    assert_eq!(within_reach(Reach::Unsure, || copied(Some("old"), None)), Captured::Elevated);
    assert_eq!(within_reach(Reach::Unsure, || copied(Some("old"), Some("picked"))), Captured::Text("picked".to_string()));
}

#[test]
fn an_ordinary_window_with_nothing_selected_still_gives_the_clipboard_text() {
    assert_eq!(within_reach(Reach::Open, || copied(Some("old"), None)), Captured::Text("old".to_string()));
    assert_eq!(within_reach(Reach::Open, || copied(None, None)), Captured::Nothing);
    let private = CopiedSelection { original: Some("482913".to_string()), original_private: true, copied: None };
    assert_eq!(within_reach(Reach::Open, || Copied::Done(private)), Captured::Nothing);
    assert_eq!(within_reach(Reach::Open, || Copied::Dropped), Captured::Nothing);
    assert_eq!(within_reach(Reach::Open, || Copied::Unsaved), Captured::Unsaved);
    assert_eq!(within_reach(Reach::Unsure, || Copied::Unsaved), Captured::Unsaved);
    assert_eq!(within_reach(Reach::Open, || Copied::Busy), Captured::Busy);
    assert_eq!(Captured::Elevated.into_text(), "");
}

#[test]
fn a_selection_that_cannot_be_copied_is_read_directly_while_its_window_stays_in_front() {
    let picked = || AccessibleSelection::Text("picked".to_string());
    assert_eq!(or_accessible(Captured::Unsaved, || true, picked), Captured::Text("picked".to_string()));
    assert_eq!(or_accessible(Captured::Unsaved, || true, || AccessibleSelection::Missing), Captured::Unsaved);
    assert_eq!(or_accessible(Captured::Unsaved, || true, || AccessibleSelection::Protected), Captured::Unsaved);
    let untouched = || -> AccessibleSelection { panic!("another window was read") };
    assert_eq!(or_accessible(Captured::Unsaved, || false, untouched), Captured::Unsaved);
    let checks = Cell::new(0);
    let is_left_meanwhile = || checks.replace(checks.get() + 1) == 0;
    assert_eq!(or_accessible(Captured::Unsaved, is_left_meanwhile, picked), Captured::Unsaved);
    for captured in [Captured::Nothing, Captured::Elevated, Captured::Busy] {
        let expected = format!("{captured:?}");
        assert_eq!(format!("{:?}", or_accessible(captured, || true, untouched)), expected);
    }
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
