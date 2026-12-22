use std::{
    thread,
    time::{Duration, Instant},
};

use clipboard_win::{raw, Clipboard as OpenClipboard};

use super::selection::{read_text, ClipboardPort, CAPTURE_SUSPEND};
use crate::clipboard_history::suspend_clipboard_capture;

const OPEN_ATTEMPTS: usize = 10;
const OPEN_PAUSE: Duration = Duration::from_millis(10);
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

fn collect(formats: &[Format], mut read: impl FnMut(u32) -> Option<Vec<u8>>, mut is_late: impl FnMut() -> bool) -> Option<Saved> {
    let wanted = worth_saving(formats);
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by_key(|&index| !(FIRST.contains(&wanted[index].id) || wanted[index].is(&PRIVACY_MARKS)));
    let mut saved = Vec::new();
    for index in order {
        let format = wanted[index];
        let is_mark = format.is(&PRIVACY_MARKS);
        let data = if is_late() && !is_mark { None } else { read(format.id).filter(|data| !data.is_empty()) };
        if let Some(data) = data.or_else(|| is_mark.then(|| vec![0; 4])) {
            saved.push((index, (format.id, data)));
        }
    }
    saved.sort_by_key(|(index, _)| *index);
    let has_content = saved.iter().any(|(index, _)| !wanted[*index].is_detail());
    (has_content || formats.iter().all(Format::is_detail)).then(|| saved.into_iter().map(|(_, item)| item).collect())
}

fn open() -> Option<OpenClipboard> {
    for _ in 0..OPEN_ATTEMPTS {
        if let Ok(clipboard) = OpenClipboard::new() {
            return Some(clipboard);
        }
        thread::sleep(OPEN_PAUSE);
    }
    None
}

pub(super) struct SystemClipboard;

impl ClipboardPort for SystemClipboard {
    type Saved = Saved;

    fn snapshot(&mut self) -> Option<Saved> {
        let _open = open()?;
        let formats: Vec<Format> = raw::EnumFormats::new().map(|id| Format { id, name: raw::format_name_big(id) }).collect();
        let started = Instant::now();
        let read = |id| {
            let mut data = Vec::new();
            raw::get_vec(id, &mut data).ok().map(|_| data)
        };
        collect(&formats, read, || started.elapsed() > READ_BUDGET)
    }

    fn text(&mut self) -> Option<String> {
        read_text()
    }

    fn is_private(&mut self) -> bool {
        crate::clipboard_history::clipboard_marked_private()
    }

    fn put_back(&mut self, saved: &Saved) -> Result<(), String> {
        suspend_clipboard_capture(CAPTURE_SUSPEND);
        let _open = open().ok_or_else(|| "The clipboard is in use.".to_string())?;
        raw::empty().map_err(|error| error.to_string())?;
        let mut failed = None;
        for (id, data) in saved {
            if let Err(error) = raw::set_without_clear(*id, data) {
                failed = Some(format!("format {id}: {error}"));
            }
        }
        failed.map_or(Ok(()), Err)
    }

    fn version(&mut self) -> Option<u32> {
        raw::seq_num().map(std::num::NonZeroU32::get)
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
        assert_eq!(ids(collect(&files, |id| Some(vec![id as u8]), || false)), Some(vec![0xC001, CF_HDROP, 0xC003]));
        let rich = [named(0xC010, "HTML Format"), plain(CF_UNICODETEXT), named(0xC011, "Rich Text Format"), plain(16), plain(CF_TEXT), plain(CF_OEMTEXT)];
        assert_eq!(ids(collect(&rich, |id| Some(vec![id as u8]), || false)), Some(vec![0xC010, CF_UNICODETEXT, 0xC011, 16]));
    }

    #[test]
    fn a_picture_is_saved_once_and_never_as_a_drawing_handle() {
        let picture = [plain(2), plain(CF_DIBV5), named(0xC020, "PNG"), plain(CF_DIB), plain(14), plain(0x301)];
        assert_eq!(ids(collect(&picture, |_| Some(vec![1]), || false)), Some(vec![CF_DIBV5, 0xC020]));
    }

    #[test]
    fn a_private_mark_survives_even_without_data() {
        let secret = [plain(CF_UNICODETEXT), named(0xC030, "Clipboard Viewer Ignore"), named(0xC031, "CanIncludeInClipboardHistory")];
        let read = |id| (id == CF_UNICODETEXT).then(|| vec![65, 0, 0, 0]);
        assert_eq!(collect(&secret, read, || false), Some(vec![(CF_UNICODETEXT, vec![65, 0, 0, 0]), (0xC030, vec![0; 4]), (0xC031, vec![0; 4])]));
    }

    #[test]
    fn slow_formats_are_left_out_but_the_text_and_files_come_first() {
        let formats = [named(0xC040, "Slow"), named(0xC041, "Slower"), plain(CF_UNICODETEXT)];
        let reads = std::cell::Cell::new(0);
        let read = |_| {
            reads.set(reads.get() + 1);
            Some(vec![1])
        };
        assert_eq!(ids(collect(&formats, read, || reads.get() > 0)), Some(vec![CF_UNICODETEXT]));
    }

    #[test]
    fn a_clipboard_that_cannot_be_saved_is_told_apart_from_an_empty_one() {
        assert_eq!(collect(&[], |_| None, || false), Some(Vec::new()));
        assert_eq!(collect(&[plain(14)], |_| Some(vec![1]), || false), None);
        assert_eq!(collect(&[plain(CF_DIB), named(0xC030, "Clipboard Viewer Ignore")], |_| None, || false), None);
    }

    #[test]
    fn a_private_mark_is_known_however_its_name_is_spelled() {
        let secret = [plain(CF_UNICODETEXT), named(0xC030, "clipboard viewer ignore"), named(0xC032, "dataobject")];
        let read = |id| (id != 0xC030).then(|| vec![65, 0]);
        assert_eq!(collect(&secret, read, || false), Some(vec![(CF_UNICODETEXT, vec![65, 0]), (0xC030, vec![0; 4])]));
    }

    #[test]
    fn a_clipboard_whose_content_cannot_be_read_is_not_saved_as_its_leftover_details() {
        let text = [plain(CF_UNICODETEXT), plain(CF_LOCALE), named(0xC050, "Preferred DropEffect")];
        assert_eq!(collect(&text, |id| (id != CF_UNICODETEXT).then(|| vec![1]), || false), None);
        assert_eq!(ids(collect(&[plain(CF_LOCALE)], |_| Some(vec![1]), || false)), Some(vec![CF_LOCALE]));
    }
}
