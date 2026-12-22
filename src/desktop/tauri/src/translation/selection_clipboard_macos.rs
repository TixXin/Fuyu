use std::time::{Duration, Instant};

use super::selection::{Before, ClipboardPort, Source, CAPTURE_SUSPEND};
use crate::{
    clipboard_history::suspend_clipboard_capture,
    macos::pasteboard::{Board, SavedContents},
};

const TAKE_ATTEMPTS: usize = 3;
const READ_BUDGET: Duration = Duration::from_millis(400);

pub(super) struct SystemClipboard {
    board: Board,
}

impl SystemClipboard {
    pub(super) fn new() -> Self {
        Self { board: Board::general() }
    }

    fn take(&mut self, mut is_late: impl FnMut() -> bool) -> Option<Before<SavedContents>> {
        let version = self.version()?;
        let private = self.is_private();
        let saved = self.board.save(&mut is_late)?;
        let original = self.text();
        Some(Before { original, private, saved: Some(saved), version: Some(version) })
    }

    fn settled(&mut self, mut is_late: impl FnMut() -> bool) -> Before<SavedContents> {
        for _ in 0..TAKE_ATTEMPTS {
            let Some(taken) = self.take(&mut is_late) else { break };
            if taken.version == self.version() {
                return taken;
            }
        }
        Before { original: None, private: true, saved: None, version: None }
    }
}

impl ClipboardPort for SystemClipboard {
    type Saved = SavedContents;

    fn before(&mut self) -> Before<SavedContents> {
        let started = Instant::now();
        self.settled(|| started.elapsed() > READ_BUDGET)
    }

    fn snapshot(&mut self) -> Option<SavedContents> {
        self.before().saved
    }

    fn text(&mut self) -> Option<String> {
        self.board.text().filter(|text| !text.trim().is_empty())
    }

    fn put_back(&mut self, saved: &SavedContents) -> Result<(), String> {
        suspend_clipboard_capture(CAPTURE_SUSPEND);
        let is_back = self.board.restore(saved) || self.board.restore(saved);
        is_back.then_some(()).ok_or_else(|| "The pasteboard did not take its old contents back.".to_string())
    }

    fn version(&mut self) -> Option<u32> {
        self.board.version()
    }

    fn is_private(&mut self) -> bool {
        self.board.is_private()
    }

    fn source(&mut self) -> Source {
        if self.board.is_empty() { Source::Cleared } else { Source::Unknown }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::selection::{copy_through, Clock, Copied, CopiedSelection};

    const TEXT: &str = "public.utf8-plain-text";
    const HTML: &str = "public.html";
    const FILE: &str = "public.file-url";
    const CONCEALED: &str = "org.nspasteboard.ConcealedType";

    type Items = Vec<Vec<(String, Vec<u8>)>>;

    #[derive(Default)]
    struct Steps(Duration);

    impl Clock for Steps {
        fn now(&self) -> Duration {
            self.0
        }

        fn pause(&mut self, duration: Duration) {
            self.0 += duration;
        }
    }

    fn items(items: &[&[(&str, &[u8])]]) -> Items {
        items.iter().map(|entries| entries.iter().map(|(kind, data)| (kind.to_string(), data.to_vec())).collect()).collect()
    }

    fn fill(board: &Board, contents: &Items) {
        assert!(board.restore(&SavedContents::of(contents.clone())));
    }

    fn copy_from(old: &Items, copied: Option<&Items>, refused: Option<Copied>) -> (Copied, bool, Items) {
        let mut port = SystemClipboard { board: Board::unique() };
        fill(&port.board, old);
        let board = port.board.clone();
        let mut is_sent = false;
        let send = || {
            is_sent = true;
            if let Some(copied) = copied {
                fill(&board, copied);
            }
        };
        let poll = Duration::from_millis(40);
        let (answer, _) = copy_through(&mut port, &mut Steps::default(), None, |_| refused, send, poll * 11, poll);
        let left = board.save(|| false).map(|saved| saved.items().clone()).unwrap_or_default();
        board.release();
        (answer, is_sent, left)
    }

    fn assert_holds(left: &Items, expected: &Items) {
        assert_eq!(left.len(), expected.len(), "{left:?}");
        for (left, expected) in left.iter().zip(expected) {
            let kept: Vec<_> = left.iter().filter(|entry| expected.iter().any(|(kind, _)| *kind == entry.0)).cloned().collect();
            assert_eq!(&kept, expected);
        }
    }

    fn done(original: Option<&str>, original_private: bool, copied: Option<&str>) -> Copied {
        Copied::Done(CopiedSelection { original: original.map(str::to_owned), original_private, copied: copied.map(str::to_owned) })
    }

    #[test]
    fn copied_files_and_formatted_text_come_back_whole() {
        let picked = items(&[&[(TEXT, b"picked")]]);
        let files = items(&[&[(FILE, b"file:///tmp/a.txt"), (TEXT, b"a.txt")], &[(FILE, b"file:///tmp/b.txt"), (TEXT, b"b.txt")]]);
        let formatted = items(&[&[(HTML, b"<b>kept</b>"), ("public.rtf", b"{\\rtf1 kept}"), (TEXT, b"kept")]]);
        for (old, original) in [(files, Some("a.txt")), (formatted, Some("kept")), (Items::new(), None)] {
            let (answer, is_sent, left) = copy_from(&old, Some(&picked), None);
            assert!(is_sent);
            assert_eq!(answer, done(original, false, Some("picked")));
            assert_holds(&left, &old);
        }
    }

    #[test]
    fn copying_the_same_text_is_noticed_and_undone() {
        let old = items(&[&[(HTML, b"<b>same</b>"), (TEXT, b"same")]]);
        let (answer, _, left) = copy_from(&old, Some(&items(&[&[(TEXT, b"same")]])), None);
        assert_eq!(answer, done(Some("same"), false, Some("same")));
        assert_holds(&left, &old);
    }

    #[test]
    fn a_private_clipboard_is_not_offered_as_the_selection_and_stays_marked() {
        let old = items(&[&[(TEXT, b"482913"), (CONCEALED, b"")]]);
        let (answer, _, left) = copy_from(&old, Some(&items(&[&[(TEXT, b"picked")]])), None);
        assert_eq!(answer, done(Some("482913"), true, Some("picked")));
        assert_holds(&left, &old);
    }

    #[test]
    fn a_selection_copied_with_a_privacy_mark_is_not_used() {
        let old = items(&[&[(TEXT, b"kept")]]);
        let (answer, _, left) = copy_from(&old, Some(&items(&[&[(TEXT, b"hunter2"), (CONCEALED, b"")]])), None);
        assert_eq!(answer, Copied::Done(CopiedSelection::default()));
        assert_holds(&left, &old);
    }

    #[test]
    fn a_private_clipboard_that_its_owner_clears_is_not_put_back() {
        let old = items(&[&[(TEXT, b"482913"), (CONCEALED, b"")]]);
        let (answer, _, left) = copy_from(&old, Some(&Items::new()), None);
        assert_eq!(answer, Copied::Done(CopiedSelection::default()));
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn contents_that_take_too_long_or_a_changed_window_stop_the_copy() {
        let old = items(&[&[(HTML, b"<b>kept</b>"), (TEXT, b"kept")]]);
        let mut port = SystemClipboard { board: Board::unique() };
        fill(&port.board, &old);
        let mut asked = 0;
        let late = port.settled(|| {
            asked += 1;
            asked > 1
        });
        port.board.release();
        assert!(late.saved.is_none() && late.original.is_none() && late.private);

        let (answer, is_sent, left) = copy_from(&old, None, Some(Copied::Dropped));
        assert_eq!((answer, is_sent), (Copied::Dropped, false));
        assert_holds(&left, &old);
    }
}
