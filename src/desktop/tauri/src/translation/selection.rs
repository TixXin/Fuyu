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
    selection_target::{copy_keys, reach, CopyKeys, Reach},
};
use crate::clipboard_history::suspend_clipboard_capture;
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
#[cfg(windows)]
const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(1_000);
#[cfg(windows)]
const MODIFIER_POLL: Duration = Duration::from_millis(10);

static COPYING: Lane = Lane::new();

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

    fn before(&mut self) -> Before<Self::Saved> {
        let private = self.is_private();
        let original = self.text();
        let saved = self.snapshot();
        Before { original, private, saved, version: self.version() }
    }

    fn keep_out_of_history(&mut self) {
        suspend_clipboard_capture(CAPTURE_SUSPEND);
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
    within_reach(reach(front), || {
        let copy = || copy_selection(front, keys, || true);
        if keys == CopyKeys::Standard { copy() } else { from_terminal(accessible_selection(), copy) }
    })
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
    match copy_selection(front, keys, is_allowed) {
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

fn copy_selection(front: Front, keys: CopyKeys, is_allowed: fn() -> bool) -> Copied {
    let Some(turn) = COPYING.claim() else {
        return Copied::Busy;
    };
    let (answer, answered) = mpsc::channel();
    let worker = thread::Builder::new().name("selection-copy".into()).spawn(move || {
        let _turn = turn;
        let _ = answer.send(copy_now(front, keys, is_allowed));
    });
    if let Err(error) = worker {
        eprintln!("failed to start copying a selection: {error}");
        return Copied::Dropped;
    }
    answered.recv_timeout(ANSWER_LIMIT).unwrap_or(Copied::Unsaved)
}

fn copy_now(front: Front, keys: CopyKeys, is_allowed: fn() -> bool) -> Copied {
    #[cfg(windows)]
    {
        use crate::win32::input::{is_copy_blocking_modifier_down, release_copy_blocking_modifiers};
        if !wait_for_release(is_copy_blocking_modifier_down, thread::sleep, MODIFIER_RELEASE_WAIT, MODIFIER_POLL) {
            release_copy_blocking_modifiers();
        }
    }
    suspend_clipboard_capture(CAPTURE_SUSPEND);
    let refused = |taken| refusal(taken, front.is_in_front(), reach(front), is_allowed());
    copy_through(&mut SystemClipboard, &mut SystemClock(Instant::now()), refused, || send_copy(keys), SELECTION_WAIT, SELECTION_POLL)
}

pub(crate) fn copy_through(
    port: &mut impl ClipboardPort,
    clock: &mut impl Clock,
    refused: impl FnOnce(Duration) -> Option<Copied>,
    send_copy: impl FnOnce(),
    wait: Duration,
    poll: Duration,
) -> Copied {
    let started = clock.now();
    let Before { original, private: original_private, saved, version } = port.before();
    let Some(saved) = saved else {
        eprintln!("the clipboard could not be saved, so the selection was not copied");
        return Copied::Unsaved;
    };
    if let Some(refusal) = refused(clock.now().saturating_sub(started)) {
        eprintln!("the window in front changed or the clipboard took too long to save, so the selection was not copied");
        return refusal;
    }
    port.keep_out_of_history();
    send_copy();
    let mut waited = Duration::ZERO;
    let (after, replaced) = loop {
        let replaced = version.is_some() && port.version() != version;
        let after = port.text();
        let changed = text_changed(original.as_deref(), after.as_deref()) && (version.is_none() || port.version() != version);
        if waited >= wait || changed || (replaced && after.is_some()) {
            break (after, replaced || changed);
        }
        clock.pause(poll);
        waited += poll;
    };
    if replaced {
        if let Err(error) = port.put_back(&saved) {
            eprintln!("failed to restore the clipboard after copying a selection: {error}");
        }
    }
    Copied::Done(CopiedSelection { original, original_private, copied: after.filter(|_| replaced) })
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
