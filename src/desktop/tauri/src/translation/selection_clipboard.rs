use std::time::{Duration, Instant};

use clipboard_win::raw;

use super::{
    selection::{read_text, Before, ClipboardPort, Front, Source, CAPTURE_SUSPEND},
    selection_keys::{KeyState, KeyWatch},
};
use crate::{
    clipboard_history::suspend_clipboard_capture,
    win32::{
        clipboard::{is_empty, open_patiently, owner_answers, owner_window},
        input::key_state,
        process::window_process_id,
    },
};

const TAKE_ATTEMPTS: usize = 3;
const READ_BUDGET: Duration = Duration::from_millis(400);

const CF_TEXT: u32 = 1;
const CF_OEMTEXT: u32 = 7;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_LOCALE: u32 = 16;
const CF_DIBV5: u32 = 17;
const FIRST: [u32; 4] = [CF_UNICODETEXT, CF_HDROP, CF_DIB, CF_DIBV5];
const NOT_MEMORY: [u32; 8] = [2, 3, 9, 14, 0x80, 0x82, 0x83, 0x8E];
const OWNER_ONLY: std::ops::RangeInclusive<u32> = 0x200..=0x3FF;
const LIVE_OBJECTS: [&str; 2] = ["DataObject", "Ole Private Data"];
const PRIVACY_MARKS: [&str; 4] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "Clipboard Viewer Ignore",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];
const HIDDEN_MARKS: [&str; 2] = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];
const HISTORY_MARK: &str = "CanIncludeInClipboardHistory";
const VIRTUAL_FILES: [&str; 3] = ["FileGroupDescriptorW", "FileGroupDescriptor", "FileContents"];
const DETAILS: [&str; 5] = ["Preferred DropEffect", "Shell Object Offsets", "Object Descriptor", "Link Source Descriptor", "DropDescription"];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Format {
    id: u32,
    name: Option<String>,
}

impl Format {
    fn is(&self, names: &[&str]) -> bool {
        self.name.as_deref().is_some_and(|name| names.iter().any(|known| known.eq_ignore_ascii_case(name)))
    }

    fn is_detail(&self) -> bool {
        self.id == CF_LOCALE || self.is(&PRIVACY_MARKS) || self.is(&DETAILS)
    }
}

pub(super) type Saved = Vec<(u32, Vec<u8>)>;

fn worth_saving(formats: &[Format]) -> Vec<&Format> {
    let has_unicode = formats.iter().any(|format| format.id == CF_UNICODETEXT);
    let picture = formats.iter().find(|format| matches!(format.id, CF_DIB | CF_DIBV5)).map(|format| format.id);
    formats
        .iter()
        .filter(|format| match format.id {
            CF_TEXT | CF_OEMTEXT => !has_unicode,
            CF_DIB | CF_DIBV5 => picture == Some(format.id),
            id => !NOT_MEMORY.contains(&id) && !OWNER_ONLY.contains(&id) && !format.is(&LIVE_OBJECTS),
        })
        .collect()
}

fn collect(formats: &[Format], mut read: impl FnMut(u32) -> Option<Vec<u8>>, mut is_late: impl FnMut(u32) -> bool) -> Option<Saved> {
    if formats.iter().any(|format| format.is(&VIRTUAL_FILES)) && !formats.iter().any(|format| format.id == CF_HDROP) {
        return None;
    }
    let wanted = worth_saving(formats);
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by_key(|&index| !(FIRST.contains(&wanted[index].id) || wanted[index].is(&PRIVACY_MARKS)));
    let mut saved = Vec::new();
    for index in order {
        let format = wanted[index];
        let is_mark = format.is(&PRIVACY_MARKS);
        if !is_mark && is_late(format.id) {
            return None;
        }
        let data = read(format.id).filter(|data| !data.is_empty());
        if let Some(data) = data.or_else(|| is_mark.then(|| vec![0; 4])) {
            saved.push((index, (format.id, data)));
        }
    }
    saved.sort_by_key(|(index, _)| *index);
    let has_content = saved.iter().any(|(index, _)| !wanted[*index].is_detail());
    (has_content || formats.iter().all(Format::is_detail)).then(|| saved.into_iter().map(|(_, item)| item).collect())
}

fn marked_private(formats: &[Format], mut read: impl FnMut(u32) -> Option<Vec<u8>>) -> bool {
    formats.iter().any(|format| {
        format.is(&HIDDEN_MARKS) || (format.is(&[HISTORY_MARK]) && !allows_history(read(format.id).as_deref()))
    })
}

fn allows_history(mark: Option<&[u8]>) -> bool {
    mark.and_then(|data| data.first_chunk::<4>()).is_some_and(|value| *value != [0; 4])
}

fn settled(mut take: impl FnMut() -> Option<Before<Saved>>, mut version: impl FnMut() -> Option<u32>) -> Before<Saved> {
    for _ in 0..TAKE_ATTEMPTS {
        let Some(taken) = take() else { break };
        if taken.version == version() {
            return taken;
        }
    }
    Before { original: None, private: true, saved: None, version: None }
}

fn read_format(id: u32) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    raw::get_vec(id, &mut data).ok().map(|_| data)
}

fn read_open_text() -> Option<String> {
    let mut data = Vec::new();
    raw::get_string(&mut data).ok()?;
    String::from_utf8(data).ok().filter(|text| !text.trim().is_empty())
}

fn sequence_number() -> Option<u32> {
    raw::seq_num().map(std::num::NonZeroU32::get)
}

#[derive(Default)]
struct Reading {
    started: Option<Instant>,
}

impl Reading {
    fn take(&mut self) -> Option<Before<Saved>> {
        let _open = open_patiently()?;
        let started = *self.started.get_or_insert_with(Instant::now);
        let is_late = || !owner_answers(READ_BUDGET.saturating_sub(started.elapsed()));
        if is_late() {
            return None;
        }
        let formats: Vec<Format> = raw::EnumFormats::new().map(|id| Format { id, name: raw::format_name_big(id) }).collect();
        let private = marked_private(&formats, read_format);
        if is_late() {
            return None;
        }
        let original = read_open_text();
        let saved = collect(&formats, read_format, |_| is_late());
        Some(Before { original, private, saved, version: sequence_number() })
    }
}

fn read_key(key: u8) -> KeyState {
    let (is_down, was_pressed) = key_state(key);
    KeyState { is_down, was_pressed }
}

pub(super) struct SystemClipboard {
    front: Front,
    keys: Option<KeyWatch>,
    has_left: bool,
}

impl SystemClipboard {
    pub(super) fn new(front: Front) -> Self {
        Self { front, keys: None, has_left: false }
    }
}

impl ClipboardPort for SystemClipboard {
    type Saved = Saved;

    fn before(&mut self) -> Before<Saved> {
        let mut reading = Reading::default();
        settled(|| reading.take(), sequence_number)
    }

    fn snapshot(&mut self) -> Option<Saved> {
        self.before().saved
    }

    fn text(&mut self) -> Option<String> {
        read_text()
    }

    fn is_private(&mut self) -> bool {
        crate::clipboard_history::clipboard_marked_private()
    }

    fn source(&mut self) -> Source {
        if is_empty() {
            return Source::Cleared;
        }
        match owner_window().map(window_process_id) {
            None | Some(0) => Source::Unknown,
            Some(process) if self.front.owns(process) => Source::Target,
            Some(_) => Source::Other,
        }
    }

    fn keys_sent(&mut self) {
        self.keys = Some(KeyWatch::start(read_key));
    }

    fn user_acted(&mut self) -> Option<bool> {
        let has_pressed = self.keys.as_mut()?.has_pressed(read_key);
        let has_left = self.front.has_been_left();
        self.has_left |= has_left == Some(true);
        if has_pressed || self.has_left {
            return Some(true);
        }
        has_left
    }

    fn put_back(&mut self, saved: &Saved) -> Result<(), String> {
        self.put_back_over(saved, None).map(|_| ())
    }

    fn put_back_over(&mut self, saved: &Saved, version: Option<u32>) -> Result<bool, String> {
        let _open = open_patiently().ok_or_else(|| "The clipboard is in use.".to_string())?;
        if version.is_some() && sequence_number() != version {
            return Ok(false);
        }
        suspend_clipboard_capture(CAPTURE_SUSPEND);
        raw::empty().map_err(|error| error.to_string())?;
        for (id, data) in saved {
            if let Err(error) = raw::set_without_clear(*id, data) {
                eprintln!("failed to restore clipboard format {id} after copying a selection: {error}");
            }
        }
        Ok(true)
    }

    fn version(&mut self) -> Option<u32> {
        sequence_number()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(id: u32) -> Format {
        Format { id, name: None }
    }

    fn named(id: u32, name: &str) -> Format {
        Format { id, name: Some(name.to_string()) }
    }

    fn ids(saved: Option<Saved>) -> Option<Vec<u32>> {
        saved.map(|saved| saved.into_iter().map(|(id, _)| id).collect())
    }

    #[test]
    fn copied_files_and_formatted_text_are_kept_whole_and_in_order() {
        let files = [named(0xC001, "Shell IDList Array"), named(0xC002, "DataObject"), plain(CF_HDROP), named(0xC003, "Preferred DropEffect")];
        assert_eq!(ids(collect(&files, |id| Some(vec![id as u8]), |_| false)), Some(vec![0xC001, CF_HDROP, 0xC003]));
        let rich = [named(0xC010, "HTML Format"), plain(CF_UNICODETEXT), named(0xC011, "Rich Text Format"), plain(16), plain(CF_TEXT), plain(CF_OEMTEXT)];
        assert_eq!(ids(collect(&rich, |id| Some(vec![id as u8]), |_| false)), Some(vec![0xC010, CF_UNICODETEXT, 0xC011, 16]));
    }

    #[test]
    fn a_picture_is_saved_once_and_never_as_a_drawing_handle() {
        let picture = [plain(2), plain(CF_DIBV5), named(0xC020, "PNG"), plain(CF_DIB), plain(14), plain(0x301)];
        assert_eq!(ids(collect(&picture, |_| Some(vec![1]), |_| false)), Some(vec![CF_DIBV5, 0xC020]));
    }

    #[test]
    fn a_private_mark_survives_even_without_data() {
        let secret = [plain(CF_UNICODETEXT), named(0xC030, "Clipboard Viewer Ignore"), named(0xC031, "CanIncludeInClipboardHistory")];
        let read = |id| (id == CF_UNICODETEXT).then(|| vec![65, 0, 0, 0]);
        assert_eq!(collect(&secret, read, |_| false), Some(vec![(CF_UNICODETEXT, vec![65, 0, 0, 0]), (0xC030, vec![0; 4]), (0xC031, vec![0; 4])]));
    }

    #[test]
    fn a_clipboard_that_is_too_slow_to_read_in_full_is_not_saved_in_part() {
        let formats = [named(0xC040, "Slow"), named(0xC041, "Slower"), plain(CF_UNICODETEXT)];
        let reads = std::cell::Cell::new(0);
        let read = |_| {
            reads.set(reads.get() + 1);
            Some(vec![1])
        };
        assert_eq!(ids(collect(&formats, read, |_| reads.get() > 0)), None);
    }

    #[test]
    fn one_format_that_cannot_be_read_does_not_stop_the_rest_from_being_saved() {
        let cells = [plain(CF_UNICODETEXT), named(0xC042, "Biff12"), named(0xC010, "HTML Format")];
        assert_eq!(ids(collect(&cells, |id| (id != 0xC042).then(|| vec![1]), |_| false)), Some(vec![CF_UNICODETEXT, 0xC010]));
    }

    #[test]
    fn files_that_exist_only_as_a_list_are_not_saved() {
        let attachment = [named(0xC060, "FileGroupDescriptorW"), named(0xC061, "FileContents"), named(0xC062, "RenPrivateItem")];
        assert_eq!(collect(&attachment, |_| Some(vec![1]), |_| false), None);
        let on_disk = [plain(CF_HDROP), named(0xC060, "filegroupdescriptorw")];
        assert_eq!(ids(collect(&on_disk, |_| Some(vec![1]), |_| false)), Some(vec![CF_HDROP, 0xC060]));
    }

    #[test]
    fn a_clipboard_that_cannot_be_saved_is_told_apart_from_an_empty_one() {
        assert_eq!(collect(&[], |_| None, |_| false), Some(Vec::new()));
        assert_eq!(collect(&[plain(14)], |_| Some(vec![1]), |_| false), None);
        assert_eq!(collect(&[plain(CF_DIB), named(0xC030, "Clipboard Viewer Ignore")], |_| None, |_| false), None);
    }

    #[test]
    fn a_private_mark_is_known_however_its_name_is_spelled() {
        let secret = [plain(CF_UNICODETEXT), named(0xC030, "clipboard viewer ignore"), named(0xC032, "dataobject")];
        let read = |id| (id != 0xC030).then(|| vec![65, 0]);
        assert_eq!(collect(&secret, read, |_| false), Some(vec![(CF_UNICODETEXT, vec![65, 0]), (0xC030, vec![0; 4])]));
    }

    #[test]
    fn a_clipboard_whose_content_cannot_be_read_is_not_saved_as_its_leftover_details() {
        let text = [plain(CF_UNICODETEXT), plain(CF_LOCALE), named(0xC050, "Preferred DropEffect")];
        assert_eq!(collect(&text, |id| (id != CF_UNICODETEXT).then(|| vec![1]), |_| false), None);
        assert_eq!(ids(collect(&[plain(CF_LOCALE)], |_| Some(vec![1]), |_| false)), Some(vec![CF_LOCALE]));
    }

    #[test]
    fn a_history_mark_that_cannot_be_read_counts_as_private() {
        let marked = [plain(CF_UNICODETEXT), named(0xC031, "CanIncludeInClipboardHistory")];
        for (mark, private) in [(Some(vec![1, 0, 0, 0]), false), (Some(vec![0; 4]), true), (Some(vec![1]), true), (None, true)] {
            assert_eq!(marked_private(&marked, |_| mark.clone()), private, "{mark:?}");
        }
        assert!(marked_private(&[named(0xC030, "clipboard viewer ignore")], |_| None));
        assert!(!marked_private(&[plain(CF_UNICODETEXT)], |_| None));
    }

    fn taken(text: &str, private: bool, version: u32) -> Before<Saved> {
        Before { original: Some(text.to_string()), private, saved: Some(Vec::new()), version: Some(version) }
    }

    #[test]
    fn a_clipboard_that_changes_while_it_is_read_is_read_again() {
        let mut takes = vec![taken("482913", true, 2), taken("hello", false, 1)];
        let before = settled(|| takes.pop(), || Some(2));
        assert_eq!((before.original.as_deref(), before.private, before.version), (Some("482913"), true, Some(2)));
    }

    #[test]
    fn a_clipboard_that_cannot_be_read_in_one_go_is_private_and_not_saved() {
        let mut now = 0;
        let restless = settled(|| Some(taken("482913", false, 0)), || {
            now += 1;
            Some(now)
        });
        assert_eq!((restless.original, restless.private, restless.saved), (None, true, None));
        assert_eq!(now, TAKE_ATTEMPTS as u32);
        let busy = settled(|| None, || Some(1));
        assert_eq!((busy.original, busy.private, busy.saved), (None, true, None));
    }
}
