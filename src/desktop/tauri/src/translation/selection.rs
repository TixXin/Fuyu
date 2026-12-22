#[cfg(not(windows))]
use std::borrow::Cow;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use arboard::Clipboard;
#[cfg(not(windows))]
use arboard::ImageData;

pub(crate) use super::selection_target::Front;
use super::{
    selection_lane::Lane,
    selection_target::{copy_keys, is_browser, reach, CopyKeys, Reach},
};
use crate::{clipboard_history::suspend_clipboard_capture, plugin_kernel::selection::is_sensitive_app_in_front};
#[cfg(target_os = "macos")]
use crate::macos::{input::send_copy_shortcut, pasteboard::empty as empty_clipboard};
#[cfg(windows)]
use super::selection_clipboard::SystemClipboard;
#[cfg(windows)]
use crate::win32::input::{send_copy_shortcut, send_ctrl_insert, send_ctrl_shift_c};

const SELECTION_WAIT: Duration = Duration::from_millis(450);
const SELECTION_POLL: Duration = Duration::from_millis(40);
pub(super) const CAPTURE_SUSPEND: Duration = Duration::from_millis(1_200);
const SEND_LIMIT: Duration = Duration::from_millis(800);
const ANSWER_LIMIT: Duration = Duration::from_millis(3_000);
#[cfg(any(windows, test))]
const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(1_000);
#[cfg(windows)]
const MODIFIER_POLL: Duration = Duration::from_millis(10);

const PUT_BACK_LIMIT: Duration = Duration::from_millis(1_500);
const LATE_COPY_LIMIT: Duration = Duration::from_millis(1_750);
const LATE_COPY_SUSPEND: Duration = Duration::from_millis(300);

type Left = Unfinished<<SystemClipboard as ClipboardPort>::Saved>;
type Resting = (SystemClipboard, Left);

static COPYING: Lane<Resting> = Lane::new();

pub(super) fn fallback_original(original: Option<String>, private: bool) -> Option<String> {
    original.filter(|text| !private && !fuyu_kernel::clipboard_history::secrets::looks_like_secret(text))
}

pub(super) fn chosen_text(original: Option<String>, after: Option<String>) -> Option<String> {
    let changed = match (&original, &after) {
        (_, Some(after)) if meaningful(after) => original.as_deref().map(str::trim) != Some(after.trim()),
        _ => false,
    };
    if changed {
        return after.filter(|text| meaningful(text));
    }
    original.filter(|text| meaningful(text))
}

#[cfg(any(windows, test))]
fn wait_for_release(mut held: impl FnMut() -> bool, mut pause: impl FnMut(Duration), limit: Duration, poll: Duration) -> bool {
    let mut waited = Duration::ZERO;
    while held() {
        if waited >= limit {
            return false;
        }
        pause(poll);
        waited += poll;
    }
    true
}

fn meaningful(text: &str) -> bool {
    !text.trim().is_empty()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectionOrigin {
    Accessibility,
    Clipboard,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Captured {
    Text(String),
    Nothing,
    Elevated,
    Unsaved,
    Busy,
}

impl Captured {
    fn from_text(text: Option<String>) -> Self {
        text.map_or(Self::Nothing, Self::Text)
    }

    pub(crate) fn into_text(self) -> String {
        match self {
            Self::Text(text) => text,
            Self::Nothing | Self::Elevated | Self::Unsaved | Self::Busy => String::new(),
        }
    }
}

pub(crate) enum SelectionRead {
    Text(String, SelectionOrigin),
    Nothing,
    Protected,
    Unsaved,
    Busy,
}

enum AccessibleSelection {
    Text(String),
    #[cfg_attr(not(windows), allow(dead_code))]
    Protected,
    #[cfg_attr(not(windows), allow(dead_code))]
    Empty,
    Missing,
}

pub(crate) struct Before<Saved> {
    pub(crate) original: Option<String>,
    pub(crate) private: bool,
    pub(crate) saved: Option<Saved>,
    pub(crate) version: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Source {
    Target,
    Unknown,
    Other,
    Cleared,
}

pub(crate) struct Unfinished<Saved> {
    before: Before<Saved>,
    has_arrived: bool,
    is_more_due: bool,
}

pub(crate) trait ClipboardPort {
    type Saved;

    fn snapshot(&mut self) -> Option<Self::Saved>;
    fn text(&mut self) -> Option<String>;
    fn put_back(&mut self, saved: &Self::Saved) -> Result<(), String>;

    fn version(&mut self) -> Option<u32> {
        None
    }

    fn is_private(&mut self) -> bool {
        false
    }

    fn may_use_unrecorded(&mut self) -> bool {
        false
    }

    fn source(&mut self) -> Source {
        Source::Unknown
    }

    fn keys_sent(&mut self) {}

    fn user_acted(&mut self) -> Option<bool> {
        None
    }

    fn put_back_over(&mut self, saved: &Self::Saved, version: Option<u32>) -> Result<bool, String> {
        if version.is_some() && self.version() != version {
            return Ok(false);
        }
        self.put_back(saved).map(|()| true)
    }

    fn before(&mut self) -> Before<Self::Saved> {
        let private = self.is_private();
        let original = self.text();
        let saved = self.snapshot();
        Before { original, private, saved, version: self.version() }
    }

    fn keep_out_of_history(&mut self) {
        suspend_clipboard_capture(CAPTURE_SUSPEND);
    }

    fn keep_late_copy_out_of_history(&mut self) {
        suspend_clipboard_capture(LATE_COPY_SUSPEND);
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CopiedSelection {
    pub(crate) original: Option<String>,
    pub(crate) original_private: bool,
    pub(crate) copied: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Copied {
    Done(CopiedSelection),
    Dropped,
    Unsaved,
    Busy,
}

pub(crate) trait Clock {
    fn now(&self) -> Duration;
    fn pause(&mut self, duration: Duration);
}

struct SystemClock(Instant);

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        thread::sleep(duration);
    }
}

pub(crate) fn capture_selection() -> Captured {
    let front = Front::now();
    unless_sensitive(is_sensitive_app_in_front(), || capture_from(front))
}

fn capture_from(front: Front) -> Captured {
    #[cfg(target_os = "macos")]
    {
        if let Some(text) = crate::macos::accessibility::selected_text().filter(|text| meaningful(text)) {
            return Captured::Text(text);
        }
        if !crate::macos::input::can_post_keys() {
            crate::macos::input::ask_to_post_keys();
            return Captured::Nothing;
        }
    }
    let keys = copy_keys(front);
    let captured = within_reach(reach(front), || {
        let copy = || copy_selection(front, keys, is_browser(front), || !is_sensitive_app_in_front());
        if keys == CopyKeys::Standard { copy() } else { from_terminal(accessible_selection(), copy) }
    });
    or_accessible(captured, || front.is_in_front(), accessible_selection)
}

fn unless_sensitive(is_sensitive: bool, capture: impl FnOnce() -> Captured) -> Captured {
    if is_sensitive { Captured::Nothing } else { capture() }
}

fn within_reach(reach: Reach, copy: impl FnOnce() -> Copied) -> Captured {
    if reach == Reach::Elevated {
        return Captured::Elevated;
    }
    let CopiedSelection { original, original_private, copied } = match copy() {
        Copied::Done(selection) => selection,
        Copied::Dropped => return Captured::Nothing,
        Copied::Unsaved => return Captured::Unsaved,
        Copied::Busy => return Captured::Busy,
    };
    if reach == Reach::Unsure {
        return copied.filter(|text| meaningful(text)).map_or(Captured::Elevated, Captured::Text);
    }
    Captured::from_text(chosen_text(fallback_original(original, original_private), copied))
}

fn or_accessible(captured: Captured, is_in_front: impl Fn() -> bool, read: impl FnOnce() -> AccessibleSelection) -> Captured {
    if captured != Captured::Unsaved || !is_in_front() {
        return captured;
    }
    match read() {
        AccessibleSelection::Text(text) if is_in_front() => Captured::Text(text),
        _ => captured,
    }
}

fn from_terminal(seen: AccessibleSelection, copy: impl FnOnce() -> Copied) -> Copied {
    let only = |copied| Copied::Done(CopiedSelection { copied, ..CopiedSelection::default() });
    match seen {
        AccessibleSelection::Text(text) => only(Some(text)),
        AccessibleSelection::Protected | AccessibleSelection::Empty => only(None),
        AccessibleSelection::Missing => match copy() {
            Copied::Done(selection) => only(selection.copied.filter(|text| meaningful(text))),
            unfinished => unfinished,
        },
    }
}

pub(crate) fn read_selection(front: Front, fallback: bool, is_allowed: fn() -> bool) -> SelectionRead {
    let keys = copy_keys(front);
    match accessible_selection() {
        AccessibleSelection::Text(text) => return SelectionRead::Text(text, SelectionOrigin::Accessibility),
        AccessibleSelection::Protected => return SelectionRead::Protected,
        AccessibleSelection::Empty if keys != CopyKeys::Standard => return SelectionRead::Nothing,
        AccessibleSelection::Empty | AccessibleSelection::Missing => {}
    }
    if !fallback || !can_copy() || reach(front) == Reach::Elevated {
        return SelectionRead::Nothing;
    }
    match copy_selection(front, keys, false, is_allowed) {
        Copied::Done(CopiedSelection { copied: Some(text), .. }) => SelectionRead::Text(text, SelectionOrigin::Clipboard),
        Copied::Done(_) | Copied::Dropped => SelectionRead::Nothing,
        Copied::Unsaved => SelectionRead::Unsaved,
        Copied::Busy => SelectionRead::Busy,
    }
}

pub(crate) fn can_read_selection() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::macos::accessibility::is_trusted() || crate::macos::input::can_post_keys()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

fn can_copy() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::macos::input::can_post_keys()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

fn accessible_selection() -> AccessibleSelection {
    #[cfg(target_os = "macos")]
    {
        match crate::macos::accessibility::selected_text().filter(|text| meaningful(text)) {
            Some(text) => AccessibleSelection::Text(text),
            None => AccessibleSelection::Missing,
        }
    }
    #[cfg(windows)]
    {
        use crate::win32::uia_selection::{focused_selection, FocusedSelection};
        match focused_selection() {
            FocusedSelection::Text(text) => AccessibleSelection::Text(text),
            FocusedSelection::Protected => AccessibleSelection::Protected,
            FocusedSelection::Empty => AccessibleSelection::Empty,
            FocusedSelection::Missing => AccessibleSelection::Missing,
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        AccessibleSelection::Missing
    }
}

#[cfg(windows)]
fn send_copy(keys: CopyKeys) {
    match keys {
        CopyKeys::Standard => send_copy_shortcut(),
        CopyKeys::CtrlInsert => send_ctrl_insert(),
        CopyKeys::CtrlShiftC => send_ctrl_shift_c(),
    }
}

#[cfg(not(windows))]
fn send_copy(_keys: CopyKeys) {
    send_copy_shortcut();
}

fn refusal(taken: Duration, is_in_front: bool, reach: Reach, is_allowed: bool) -> Option<Copied> {
    if !is_in_front || reach == Reach::Elevated || !is_allowed {
        return Some(Copied::Dropped);
    }
    (taken > SEND_LIMIT).then_some(Copied::Unsaved)
}

fn copy_selection(front: Front, keys: CopyKeys, takes_unrecorded: bool, is_allowed: fn() -> bool) -> Copied {
    let Some((turn, resting)) = COPYING.claim() else {
        return Copied::Busy;
    };
    let (answer, answered) = mpsc::channel();
    let worker = thread::Builder::new().name("selection-copy".into()).spawn(move || {
        let mut port = system_clipboard(front, takes_unrecorded);
        let mut clock = SystemClock(Instant::now());
        let (copied, unfinished) = copy_now(&mut port, &mut clock, resting, front, keys, is_allowed);
        turn.start_finishing();
        let _ = answer.send(copied);
        let left = unfinished.and_then(|unfinished| finish(&mut port, &mut clock, unfinished, || turn.is_wanted(), SELECTION_POLL));
        turn.end(left.map(|left| (port, left)));
    });
    if let Err(error) = worker {
        eprintln!("failed to start copying a selection: {error}");
        return Copied::Dropped;
    }
    answered.recv_timeout(ANSWER_LIMIT).unwrap_or(Copied::Unsaved)
}

#[cfg(windows)]
fn system_clipboard(front: Front, takes_unrecorded: bool) -> SystemClipboard {
    SystemClipboard::new(front, takes_unrecorded)
}

#[cfg(not(windows))]
fn system_clipboard(_front: Front, _takes_unrecorded: bool) -> SystemClipboard {
    SystemClipboard
}

fn copy_now(
    port: &mut SystemClipboard,
    clock: &mut SystemClock,
    resting: Option<Resting>,
    front: Front,
    keys: CopyKeys,
    is_allowed: fn() -> bool,
) -> (Copied, Option<Left>) {
    pause_history_during(port, || {
        #[cfg(windows)]
        {
            use crate::win32::input::{is_copy_blocking_modifier_down, release_copy_blocking_modifiers};
            if !wait_for_release(is_copy_blocking_modifier_down, thread::sleep, MODIFIER_RELEASE_WAIT, MODIFIER_POLL) {
                release_copy_blocking_modifiers();
            }
        }
    });
    let refused = |taken| refusal(taken, front.is_in_front(), reach(front), is_allowed());
    let resumed = resting.and_then(|(mut port, unfinished)| resume(&mut port, unfinished));
    copy_through(port, clock, resumed, refused, || send_copy(keys), SELECTION_WAIT, SELECTION_POLL)
}

fn pause_history_during(port: &mut impl ClipboardPort, wait: impl FnOnce()) {
    port.keep_out_of_history();
    wait();
    port.keep_out_of_history();
}

struct Seen {
    text: Option<String>,
    is_withheld: bool,
    source: Source,
    version: Option<u32>,
    is_settled: bool,
}

fn look(port: &mut impl ClipboardPort) -> Seen {
    let seen = port.version();
    let text = port.text();
    let is_withheld = port.is_private() && !port.may_use_unrecorded();
    let source = port.source();
    let version = port.version();
    Seen { text, is_withheld, source, version, is_settled: seen == version }
}

pub(crate) fn resume<P: ClipboardPort>(port: &mut P, unfinished: Unfinished<P::Saved>) -> Option<Unfinished<P::Saved>> {
    let Seen { source, version, is_settled, .. } = look(port);
    let is_same = version == unfinished.before.version;
    let is_known = is_settled && version.is_some() && (is_same || source == Source::Target);
    is_known.then(|| Unfinished { before: Before { version, ..unfinished.before }, has_arrived: unfinished.has_arrived || !is_same, ..unfinished })
}

pub(crate) fn copy_through<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    resumed: Option<Unfinished<P::Saved>>,
    refused: impl FnOnce(Duration) -> Option<Copied>,
    send_copy: impl FnOnce(),
    wait: Duration,
    poll: Duration,
) -> (Copied, Option<Unfinished<P::Saved>>) {
    let started = clock.now();
    let (before, resumed) = match resumed {
        Some(Unfinished { before, has_arrived, is_more_due }) => (before, Some((has_arrived, is_more_due))),
        None => (port.before(), None),
    };
    let is_earlier_due = resumed.is_some_and(|(has_arrived, is_more_due)| !has_arrived || is_more_due);
    if before.saved.is_none() {
        eprintln!("the clipboard could not be saved, so the selection was not copied");
        return (Copied::Unsaved, None);
    }
    if let Some(refusal) = refused(clock.now().saturating_sub(started)) {
        eprintln!("the window in front changed or the clipboard took too long to save, so the selection was not copied");
        return (refusal, resumed.map(|(has_arrived, is_more_due)| Unfinished { before, has_arrived, is_more_due }));
    }
    port.keep_out_of_history();
    send_copy();
    port.keys_sent();
    let mut waited = Duration::ZERO;
    let mut is_let_go = false;
    let seen = loop {
        let is_touched = before.version.is_none() || port.version() != before.version;
        let seen = is_touched
            .then(|| look(port))
            .filter(|seen| before.version.is_some() || text_changed(before.original.as_deref(), seen.text.as_deref()));
        is_let_go |= before.private && seen.as_ref().is_some_and(|seen| seen.source == Source::Cleared);
        if waited >= wait || seen.as_ref().is_some_and(|seen| seen.is_settled && (seen.text.is_some() || seen.source == Source::Other)) {
            break seen;
        }
        clock.pause(poll);
        waited += poll;
        port.user_acted();
    };
    let answer = |copied| Copied::Done(CopiedSelection { original: before.original.clone(), original_private: before.private, copied });
    let Some(seen) = seen else {
        let copied = answer(None);
        let is_counted = before.version.is_some();
        let has_arrived = resumed.is_some_and(|(has_arrived, _)| has_arrived);
        return (copied, is_counted.then_some(Unfinished { before, has_arrived, is_more_due: is_earlier_due || has_arrived }));
    };
    if matches!(seen.source, Source::Other | Source::Cleared) {
        let is_expected = seen.source == Source::Cleared && before.version.is_some() && !is_let_go;
        let version = if seen.is_settled { seen.version } else { before.version };
        let unfinished = Unfinished { before: Before { version, ..before }, has_arrived: false, is_more_due: is_earlier_due };
        return (Copied::Done(CopiedSelection::default()), is_expected.then_some(unfinished));
    }
    let copied = if seen.is_withheld {
        Copied::Done(CopiedSelection::default())
    } else {
        answer(seen.text.filter(|_| seen.is_settled))
    };
    if is_let_go || port.user_acted() == Some(true) {
        return (copied, None);
    }
    let unfinished = Unfinished { before: Before { version: seen.version, ..before }, has_arrived: true, is_more_due: is_earlier_due };
    (copied, put_back_once(port, unfinished))
}

fn put_back_once<P: ClipboardPort>(port: &mut P, mut unfinished: Unfinished<P::Saved>) -> Option<Unfinished<P::Saved>> {
    let version = unfinished.before.version;
    match port.put_back_over(unfinished.before.saved.as_ref()?, version) {
        Ok(true) if unfinished.is_more_due => {
            unfinished.before.version = port.version();
            unfinished.has_arrived = port.source() == Source::Target;
            Some(unfinished)
        }
        Ok(true) => None,
        Err(error) if version.is_none() => {
            eprintln!("failed to restore the clipboard after copying a selection: {error}");
            None
        }
        Ok(false) | Err(_) => Some(unfinished),
    }
}

pub(crate) fn finish<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    mut unfinished: Unfinished<P::Saved>,
    is_wanted: impl Fn() -> bool,
    poll: Duration,
) -> Option<Unfinished<P::Saved>> {
    let started = clock.now();
    loop {
        if !unfinished.has_arrived {
            unfinished = wait_for_late_copy(port, clock, unfinished, started, &is_wanted, poll)?;
        }
        if unfinished.has_arrived {
            unfinished = keep_putting_back(port, clock, unfinished, &is_wanted, poll)?;
        }
        if is_wanted() {
            return Some(unfinished);
        }
    }
}

fn keep_putting_back<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    mut unfinished: Unfinished<P::Saved>,
    is_wanted: &impl Fn() -> bool,
    poll: Duration,
) -> Option<Unfinished<P::Saved>> {
    let started = clock.now();
    while !is_wanted() {
        if clock.now().saturating_sub(started) >= PUT_BACK_LIMIT {
            eprintln!("the clipboard stayed in use, so it was not restored after copying a selection");
            return None;
        }
        clock.pause(poll);
        port.keep_out_of_history();
        if port.version() != unfinished.before.version {
            let has_acted = port.user_acted() != Some(false);
            let Seen { source, version, is_settled, .. } = look(port);
            match source {
                Source::Target if has_acted && is_wanted() => return Some(unfinished),
                Source::Target if !has_acted && is_settled => unfinished.before.version = version,
                Source::Target if !has_acted => continue,
                Source::Cleared if !unfinished.before.private => continue,
                _ => return None,
            }
        }
        unfinished = put_back_once(port, unfinished)?;
        if !unfinished.has_arrived {
            break;
        }
    }
    Some(unfinished)
}

fn wait_for_late_copy<P: ClipboardPort>(
    port: &mut P,
    clock: &mut impl Clock,
    mut unfinished: Unfinished<P::Saved>,
    started: Duration,
    is_wanted: &impl Fn() -> bool,
    poll: Duration,
) -> Option<Unfinished<P::Saved>> {
    let mut cleared = None;
    while clock.now().saturating_sub(started) < LATE_COPY_LIMIT {
        let is_touched = port.version() != unfinished.before.version;
        let has_acted = port.user_acted() != Some(false);
        if is_touched {
            let Seen { source, version, is_settled, .. } = look(port);
            match source {
                Source::Target if is_settled && (!has_acted || is_wanted()) => {
                    unfinished.before.version = version;
                    unfinished.has_arrived = true;
                    return Some(unfinished);
                }
                Source::Target if !has_acted || is_wanted() => {}
                Source::Cleared if !unfinished.before.private => {
                    if is_wanted() && is_settled && cleared == version {
                        unfinished.before.version = version;
                        return Some(unfinished);
                    }
                    cleared = version;
                }
                _ => return None,
            }
        } else if is_wanted() {
            return Some(unfinished);
        }
        if !has_acted {
            port.keep_late_copy_out_of_history();
        }
        clock.pause(poll);
    }
    None
}

fn text_changed(original: Option<&str>, after: Option<&str>) -> bool {
    after.is_some_and(|after| meaningful(after) && original.map(str::trim) != Some(after.trim()))
}

pub(super) fn read_text() -> Option<String> {
    Clipboard::new().ok().and_then(|mut clipboard| clipboard.get_text().ok()).filter(|text| meaningful(text))
}

#[cfg(not(windows))]
struct SavedClipboard {
    text: Option<String>,
    image: Option<(usize, usize, Vec<u8>)>,
    private: bool,
}

#[cfg(not(windows))]
struct SystemClipboard;

#[cfg(not(windows))]
impl ClipboardPort for SystemClipboard {
    type Saved = SavedClipboard;

    fn is_private(&mut self) -> bool {
        crate::clipboard_history::clipboard_marked_private()
    }

    fn snapshot(&mut self) -> Option<SavedClipboard> {
        let mut clipboard = Clipboard::new().ok()?;
        let private = crate::clipboard_history::clipboard_marked_private();
        let text = clipboard.get_text().ok().filter(|text| meaningful(text));
        let image = if text.is_some() {
            None
        } else {
            clipboard.get_image().ok().map(|image| (image.width, image.height, image.bytes.into_owned()))
        };
        Some(SavedClipboard { text, image, private })
    }

    fn text(&mut self) -> Option<String> {
        read_text()
    }

    fn put_back(&mut self, saved: &SavedClipboard) -> Result<(), String> {
        suspend_clipboard_capture(CAPTURE_SUSPEND);
        if let Some(text) = saved.text.as_deref().filter(|_| saved.private) {
            return crate::clipboard_history::concealed::write_concealed_text(text);
        }
        if let Some(text) = &saved.text {
            return Clipboard::new()
                .map_err(|error| error.to_string())?
                .set_text(text.clone())
                .map_err(|error| error.to_string());
        }
        if let Some((width, height, bytes)) = &saved.image {
            return Clipboard::new()
                .map_err(|error| error.to_string())?
                .set_image(ImageData {
                    width: *width,
                    height: *height,
                    bytes: Cow::Owned(bytes.clone()),
                })
                .map_err(|error| error.to_string());
        }
        empty_clipboard().map_err(|error| error.to_string())
    }
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
