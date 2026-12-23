use std::time::{Duration, Instant};

use clipboard_win::raw;

use super::{
    selection::{read_text, Before, ClipboardPort, Front, Source, CAPTURE_SUSPEND},
    selection_keys::{KeyState, KeyWatch},
};
use crate::{
    clipboard_history::suspend_clipboard_capture,
    win32::{
        clipboard::{is_empty, is_only_kept_out_of_history, open_patiently, owner_answers, owner_window},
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
const LINKS: [&str; 2] = ["UniformResourceLocatorW", "text/x-moz-url"];
const FILE_CONTENTS: &str = "FileContents";
const MAIN_NAMES: [&str; 2] = ["HTML Format", "PNG"];
const EMBEDDED: [&str; 10] = [
    "Embed Source",
    "Embedded Object",
    "Link Source",
    "Custom Link Source",
    "Object Descriptor",
    "Link Source Descriptor",
    "Link",
    "Native",
    "OwnerLink",
    "ObjectLink",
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

    fn is_main(&self) -> bool {
        matches!(self.id, CF_TEXT | CF_OEMTEXT | CF_UNICODETEXT | CF_DIB | CF_DIBV5 | CF_HDROP) || self.is(&MAIN_NAMES)
    }

    fn is_extra(&self) -> bool {
        self.is(&EMBEDDED) || self.is(&VIRTUAL_FILES)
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
    if formats.iter().all(|format| format.is(&LIVE_OBJECTS)) {
        return Some(Saved::new());
    }
    let has_file_list = formats.iter().any(|format| format.is(&VIRTUAL_FILES));
    if has_file_list && !formats.iter().any(|format| format.id == CF_HDROP || format.is(&LINKS)) {
        return None;
    }
    let wanted = worth_saving(formats);
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by_key(|&index| match wanted[index] {
        format if FIRST.contains(&format.id) || format.is(&PRIVACY_MARKS) => 0,
        format if format.is_extra() => 2,
        _ => 1,
    });
    let mut saved: Vec<(usize, (u32, Vec<u8>))> = Vec::new();
    for index in order {
        let format = wanted[index];
        let is_mark = format.is(&PRIVACY_MARKS);
        if !is_mark && is_late(format.id) {
            if format.is_extra() && saved.iter().any(|(index, _)| wanted[*index].is_main()) {
                eprintln!("embedded objects on the clipboard took too long and were left out before copying a selection");
                break;
            }
            return None;
        }
        let data = read(format.id).filter(|data| !data.is_empty());
        if let Some(data) = data.or_else(|| is_mark.then(|| vec![0; 4])) {
            saved.push((index, (format.id, data)));
        }
    }
    if has_file_list && !saved.iter().any(|(index, _)| wanted[*index].is_main()) {
        return None;
    }
    let has_contents = saved.iter().any(|(index, _)| wanted[*index].is(&[FILE_CONTENTS]));
    if !has_contents && formats.iter().any(|format| format.is(&[FILE_CONTENTS])) {
        saved.retain(|(index, _)| !wanted[*index].is(&VIRTUAL_FILES));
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
    takes_unrecorded: bool,
    keys: Option<KeyWatch>,
    has_left: bool,
}

impl SystemClipboard {
    pub(super) fn new(front: Front, takes_unrecorded: bool) -> Self {
        Self { front, takes_unrecorded, keys: None, has_left: false }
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

    fn may_use_unrecorded(&mut self) -> bool {
        self.takes_unrecorded && self.source() == Source::Target && is_only_kept_out_of_history()
    }

    fn source(&mut self) -> Source {
        if is_empty() {
            return Source::Cleared;
        }
        match owner_window().map(window_process_id) {
            None | Some(0) => Source::Unowned,
            Some(process) if self.front.owns(process) => Source::Target,
            Some(_) => Source::Other,
        }
    }

    fn target_left_owner(&mut self) {
        self.front.remember_owner();
    }

    fn has_target_left_owner(&mut self) -> bool {
        self.front.has_left_owner()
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
#[path = "selection_clipboard_tests.rs"]
mod tests;
