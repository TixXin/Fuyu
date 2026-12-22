use std::{borrow::Cow, thread, time::Duration};

use arboard::{Clipboard, ImageData};

use crate::clipboard_history::suspend_clipboard_capture;
#[cfg(target_os = "macos")]
use crate::macos::{input::send_copy_shortcut, pasteboard::empty as empty_clipboard};
#[cfg(windows)]
use crate::win32::{clipboard::empty as empty_clipboard, input::send_copy_shortcut};

const SELECTION_WAIT: Duration = Duration::from_millis(450);
const SELECTION_POLL: Duration = Duration::from_millis(40);
const CAPTURE_SUSPEND: Duration = Duration::from_millis(1_200);
#[cfg(windows)]
const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(1_000);
#[cfg(windows)]
const MODIFIER_POLL: Duration = Duration::from_millis(10);

pub(crate) struct SavedClipboard {
    pub(crate) text: Option<String>,
    pub(crate) image: Option<(usize, usize, Vec<u8>)>,
    pub(crate) private: bool,
}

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

pub(crate) enum SelectionRead {
    Text(String, SelectionOrigin),
    Nothing,
    Protected,
}

enum AccessibleSelection {
    Text(String),
    #[cfg_attr(not(windows), allow(dead_code))]
    Protected,
    Missing,
}

pub(crate) trait ClipboardPort {
    fn snapshot(&mut self) -> SavedClipboard;
    fn text(&mut self) -> Option<String>;
    fn put_back(&mut self, saved: &SavedClipboard) -> Result<(), String>;
}

pub(crate) struct CopiedSelection {
    pub(crate) original: Option<String>,
    pub(crate) original_private: bool,
    pub(crate) copied: Option<String>,
}

pub(crate) fn capture_selection_text() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        if let Some(text) = crate::macos::accessibility::selected_text().filter(|text| meaningful(text)) {
            return Some(text);
        }
        if !crate::macos::input::can_post_keys() {
            crate::macos::input::ask_to_post_keys();
            return None;
        }
    }
    let copied = copy_selection();
    chosen_text(fallback_original(copied.original, copied.original_private), copied.copied)
}

pub(crate) fn read_selection(fallback: bool) -> SelectionRead {
    match accessible_selection() {
        AccessibleSelection::Text(text) => return SelectionRead::Text(text, SelectionOrigin::Accessibility),
        AccessibleSelection::Protected => return SelectionRead::Protected,
        AccessibleSelection::Missing => {}
    }
    if !fallback || !can_copy() {
        return SelectionRead::Nothing;
    }
    match copy_selection().copied {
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
            FocusedSelection::Missing => AccessibleSelection::Missing,
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        AccessibleSelection::Missing
    }
}

fn copy_selection() -> CopiedSelection {
    #[cfg(windows)]
    {
        use crate::win32::input::{is_copy_blocking_modifier_down, release_copy_blocking_modifiers};
        if !wait_for_release(is_copy_blocking_modifier_down, thread::sleep, MODIFIER_RELEASE_WAIT, MODIFIER_POLL) {
            release_copy_blocking_modifiers();
        }
    }
    suspend_clipboard_capture(CAPTURE_SUSPEND);
    copy_through(&mut SystemClipboard, send_copy_shortcut, thread::sleep, SELECTION_WAIT, SELECTION_POLL)
}

pub(crate) fn copy_through(
    port: &mut impl ClipboardPort,
    send_copy: impl FnOnce(),
    mut pause: impl FnMut(Duration),
    wait: Duration,
    poll: Duration,
) -> CopiedSelection {
    let saved = port.snapshot();
    send_copy();
    let mut waited = Duration::ZERO;
    let mut after = port.text();
    while waited < wait && !clipboard_changed(&saved, after.as_deref()) {
        pause(poll);
        waited += poll;
        after = port.text();
    }
    let changed = clipboard_changed(&saved, after.as_deref());
    if changed {
        if let Err(error) = port.put_back(&saved) {
            eprintln!("failed to restore the clipboard after copying a selection: {error}");
        }
    }
    CopiedSelection {
        original: saved.text,
        original_private: saved.private,
        copied: after.filter(|_| changed),
    }
}

fn clipboard_changed(saved: &SavedClipboard, after: Option<&str>) -> bool {
    match (&saved.text, after) {
        (_, Some(after)) if meaningful(after) => saved.text.as_deref().map(str::trim) != Some(after.trim()),
        _ => false,
    }
}

struct SystemClipboard;

impl ClipboardPort for SystemClipboard {
    fn snapshot(&mut self) -> SavedClipboard {
        let Ok(mut clipboard) = Clipboard::new() else {
            return SavedClipboard { text: None, image: None, private: false };
        };
        let private = crate::clipboard_history::clipboard_marked_private();
        let text = clipboard.get_text().ok().filter(|text| meaningful(text));
        let image = if text.is_some() {
            None
        } else {
            clipboard.get_image().ok().map(|image| (image.width, image.height, image.bytes.into_owned()))
        };
        SavedClipboard { text, image, private }
    }

    fn text(&mut self) -> Option<String> {
        Clipboard::new().ok().and_then(|mut clipboard| clipboard.get_text().ok()).filter(|text| meaningful(text))
    }

    fn put_back(&mut self, saved: &SavedClipboard) -> Result<(), String> {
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
mod tests {
    use std::{cell::Cell, time::Duration};

    use super::{chosen_text, copy_through, fallback_original, wait_for_release, ClipboardPort, SavedClipboard};

    struct FakeClipboard {
        text: Option<String>,
        image: Option<(usize, usize, Vec<u8>)>,
        copies: Option<String>,
        restored: usize,
    }

    impl FakeClipboard {
        fn holding(text: Option<&str>, image: Option<(usize, usize, Vec<u8>)>, copies: Option<&str>) -> Self {
            Self { text: text.map(str::to_owned), image, copies: copies.map(str::to_owned), restored: 0 }
        }
    }

    impl ClipboardPort for FakeClipboard {
        fn snapshot(&mut self) -> SavedClipboard {
            SavedClipboard { text: self.text.clone(), image: self.image.clone(), private: false }
        }

        fn text(&mut self) -> Option<String> {
            if let Some(copied) = self.copies.take() {
                self.text = Some(copied);
                self.image = None;
            }
            self.text.clone()
        }

        fn put_back(&mut self, saved: &SavedClipboard) -> Result<(), String> {
            self.restored += 1;
            self.text.clone_from(&saved.text);
            self.image.clone_from(&saved.image);
            Ok(())
        }
    }

    #[test]
    fn copying_a_selection_puts_the_old_clipboard_back() {
        let mut clipboard = FakeClipboard::holding(Some("kept"), None, Some("picked"));
        let copied = copy_through(&mut clipboard, || {}, |_| {}, LIMIT, POLL);
        assert_eq!(copied.copied.as_deref(), Some("picked"));
        assert_eq!(copied.original.as_deref(), Some("kept"));
        assert_eq!((clipboard.text.as_deref(), clipboard.restored), (Some("kept"), 1));

        let picture = (2, 1, vec![0; 8]);
        let mut clipboard = FakeClipboard::holding(None, Some(picture.clone()), Some("picked"));
        let copied = copy_through(&mut clipboard, || {}, |_| {}, LIMIT, POLL);
        assert_eq!(copied.copied.as_deref(), Some("picked"));
        assert_eq!((clipboard.text, clipboard.image, clipboard.restored), (None, Some(picture), 1));
    }

    #[test]
    fn copying_nothing_leaves_the_clipboard_alone_and_reports_no_selection() {
        let mut clipboard = FakeClipboard::holding(Some("kept"), None, None);
        let mut pauses = 0;
        let copied = copy_through(&mut clipboard, || {}, |_| pauses += 1, LIMIT, POLL);
        assert_eq!(copied.copied, None);
        assert_eq!(chosen_text(copied.original, copied.copied).as_deref(), Some("kept"));
        assert_eq!((clipboard.text.as_deref(), clipboard.restored, pauses), (Some("kept"), 0, 10));
    }

    #[test]
    fn with_nothing_selected_a_private_or_secret_clipboard_is_never_used_as_the_selection() {
        assert_eq!(chosen_text(fallback_original(Some("482913".into()), true), None), None);
        assert_eq!(chosen_text(fallback_original(Some("ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345".into()), false), None), None);
        assert_eq!(chosen_text(fallback_original(Some("hello".into()), false), None).as_deref(), Some("hello"));
        assert_eq!(chosen_text(fallback_original(Some("482913".into()), true), Some("picked".into())).as_deref(), Some("picked"));
    }

    const LIMIT: Duration = Duration::from_millis(100);
    const POLL: Duration = Duration::from_millis(10);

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
}
