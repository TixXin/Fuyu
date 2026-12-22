#[cfg(not(windows))]
use std::borrow::Cow;
use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use arboard::Clipboard;
#[cfg(not(windows))]
use arboard::ImageData;

use super::selection_target::{copy_keys, reach, CopyKeys, Reach};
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
#[cfg(windows)]
const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(1_000);
#[cfg(windows)]
const MODIFIER_POLL: Duration = Duration::from_millis(10);

static COPYING: Mutex<()> = Mutex::new(());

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
}

impl Captured {
    fn from_text(text: Option<String>) -> Self {
        text.map_or(Self::Nothing, Self::Text)
    }

    pub(crate) fn into_text(self) -> String {
        match self {
            Self::Text(text) => text,
            Self::Nothing | Self::Elevated => String::new(),
        }
    }
}

pub(crate) enum SelectionRead {
    Text(String, SelectionOrigin),
    Nothing,
    Protected,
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

pub(crate) struct CopiedSelection {
    pub(crate) original: Option<String>,
    pub(crate) original_private: bool,
    pub(crate) copied: Option<String>,
}

pub(crate) fn capture_selection() -> Captured {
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
    let keys = copy_keys();
    within_reach(reach(), || {
        if keys != CopyKeys::Standard {
            let text = terminal_text(accessible_selection(), || copy_selection(keys).copied);
            return CopiedSelection { original: None, original_private: false, copied: text };
        }
        copy_selection(keys)
    })
}

fn within_reach(reach: Reach, copy: impl FnOnce() -> CopiedSelection) -> Captured {
    if reach == Reach::Elevated {
        return Captured::Elevated;
    }
    let CopiedSelection { original, original_private, copied } = copy();
    if reach == Reach::Unsure {
        return copied.filter(|text| meaningful(text)).map_or(Captured::Elevated, Captured::Text);
    }
    Captured::from_text(chosen_text(fallback_original(original, original_private), copied))
}

fn terminal_text(seen: AccessibleSelection, copy: impl FnOnce() -> Option<String>) -> Option<String> {
    match seen {
        AccessibleSelection::Text(text) => Some(text),
        AccessibleSelection::Protected | AccessibleSelection::Empty => None,
        AccessibleSelection::Missing => copy().filter(|text| meaningful(text)),
    }
}

pub(crate) fn read_selection(fallback: bool) -> SelectionRead {
    let keys = copy_keys();
    match accessible_selection() {
        AccessibleSelection::Text(text) => return SelectionRead::Text(text, SelectionOrigin::Accessibility),
        AccessibleSelection::Protected => return SelectionRead::Protected,
        AccessibleSelection::Empty if keys != CopyKeys::Standard => return SelectionRead::Nothing,
        AccessibleSelection::Empty | AccessibleSelection::Missing => {}
    }
    if !fallback || !can_copy() || reach() == Reach::Elevated {
        return SelectionRead::Nothing;
    }
    match copy_selection(keys).copied {
        Some(text) => SelectionRead::Text(text, SelectionOrigin::Clipboard),
        None => SelectionRead::Nothing,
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

fn copy_selection(keys: CopyKeys) -> CopiedSelection {
    let _copying = COPYING.lock().unwrap_or_else(PoisonError::into_inner);
    #[cfg(windows)]
    {
        use crate::win32::input::{is_copy_blocking_modifier_down, release_copy_blocking_modifiers};
        if !wait_for_release(is_copy_blocking_modifier_down, thread::sleep, MODIFIER_RELEASE_WAIT, MODIFIER_POLL) {
            release_copy_blocking_modifiers();
        }
    }
    suspend_clipboard_capture(CAPTURE_SUSPEND);
    copy_through(&mut SystemClipboard, || send_copy(keys), thread::sleep, SELECTION_WAIT, SELECTION_POLL)
}

pub(crate) fn copy_through(
    port: &mut impl ClipboardPort,
    send_copy: impl FnOnce(),
    mut pause: impl FnMut(Duration),
    wait: Duration,
    poll: Duration,
) -> CopiedSelection {
    let Before { original, private: original_private, saved, version } = port.before();
    let Some(saved) = saved else {
        eprintln!("the clipboard could not be saved, so the selection was not copied");
        return CopiedSelection { original, original_private, copied: None };
    };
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
        pause(poll);
        waited += poll;
    };
    if replaced {
        if let Err(error) = port.put_back(&saved) {
            eprintln!("failed to restore the clipboard after copying a selection: {error}");
        }
    }
    CopiedSelection { original, original_private, copied: after.filter(|_| replaced) }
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
