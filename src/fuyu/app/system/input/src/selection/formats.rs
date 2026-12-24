use super::port::Before;

pub const TAKE_ATTEMPTS: usize = 3;

pub const CF_TEXT: u32 = 1;
pub const CF_OEMTEXT: u32 = 7;
pub const CF_DIB: u32 = 8;
pub const CF_UNICODETEXT: u32 = 13;
pub const CF_HDROP: u32 = 15;
pub const CF_LOCALE: u32 = 16;
pub const CF_DIBV5: u32 = 17;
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
const HIDDEN_MARKS: [&str; 2] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "Clipboard Viewer Ignore",
];
const HISTORY_MARK: &str = "CanIncludeInClipboardHistory";
const VIRTUAL_FILES: [&str; 3] = [
    "FileGroupDescriptorW",
    "FileGroupDescriptor",
    "FileContents",
];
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
const DETAILS: [&str; 5] = [
    "Preferred DropEffect",
    "Shell Object Offsets",
    "Object Descriptor",
    "Link Source Descriptor",
    "DropDescription",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    pub id: u32,
    pub name: Option<String>,
}

impl Format {
    fn is(&self, names: &[&str]) -> bool {
        self.name
            .as_deref()
            .is_some_and(|name| names.iter().any(|known| known.eq_ignore_ascii_case(name)))
    }

    fn is_main(&self) -> bool {
        matches!(
            self.id,
            CF_TEXT | CF_OEMTEXT | CF_UNICODETEXT | CF_DIB | CF_DIBV5 | CF_HDROP
        ) || self.is(&MAIN_NAMES)
    }

    fn is_extra(&self) -> bool {
        self.is(&EMBEDDED) || self.is(&VIRTUAL_FILES)
    }

    fn is_detail(&self) -> bool {
        self.id == CF_LOCALE || self.is(&PRIVACY_MARKS) || self.is(&DETAILS)
    }
}

pub type Saved = Vec<(u32, Vec<u8>)>;

fn worth_saving(formats: &[Format]) -> Vec<&Format> {
    let has_unicode = formats.iter().any(|format| format.id == CF_UNICODETEXT);
    let picture = formats
        .iter()
        .find(|format| matches!(format.id, CF_DIB | CF_DIBV5))
        .map(|format| format.id);
    formats
        .iter()
        .filter(|format| match format.id {
            CF_TEXT | CF_OEMTEXT => !has_unicode,
            CF_DIB | CF_DIBV5 => picture == Some(format.id),
            id => {
                !NOT_MEMORY.contains(&id) && !OWNER_ONLY.contains(&id) && !format.is(&LIVE_OBJECTS)
            }
        })
        .collect()
}

pub fn collect(
    formats: &[Format],
    mut read: impl FnMut(u32) -> Option<Vec<u8>>,
    mut is_late: impl FnMut(u32) -> bool,
) -> Option<Saved> {
    if formats.iter().all(|format| format.is(&LIVE_OBJECTS)) {
        return Some(Saved::new());
    }
    let has_file_list = formats.iter().any(|format| format.is(&VIRTUAL_FILES));
    if has_file_list
        && !formats
            .iter()
            .any(|format| format.id == CF_HDROP || format.is(&LINKS))
    {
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
                eprintln!(
                    "embedded objects on the clipboard took too long and were left out before copying a selection"
                );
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
    let has_contents = saved
        .iter()
        .any(|(index, _)| wanted[*index].is(&[FILE_CONTENTS]));
    if !has_contents && formats.iter().any(|format| format.is(&[FILE_CONTENTS])) {
        saved.retain(|(index, _)| !wanted[*index].is(&VIRTUAL_FILES));
    }
    saved.sort_by_key(|(index, _)| *index);
    let has_content = saved.iter().any(|(index, _)| !wanted[*index].is_detail());
    (has_content || formats.iter().all(Format::is_detail))
        .then(|| saved.into_iter().map(|(_, item)| item).collect())
}

pub fn marked_private(formats: &[Format], mut read: impl FnMut(u32) -> Option<Vec<u8>>) -> bool {
    formats.iter().any(|format| {
        format.is(&HIDDEN_MARKS)
            || (format.is(&[HISTORY_MARK]) && !allows_history(read(format.id).as_deref()))
    })
}

fn allows_history(mark: Option<&[u8]>) -> bool {
    mark.and_then(|data| data.first_chunk::<4>())
        .is_some_and(|value| *value != [0; 4])
}

pub fn settled(
    mut take: impl FnMut() -> Option<Before<Saved>>,
    mut version: impl FnMut() -> Option<u32>,
) -> Before<Saved> {
    for _ in 0..TAKE_ATTEMPTS {
        let Some(taken) = take() else { break };
        if taken.version == version() {
            return taken;
        }
    }
    Before {
        original: None,
        private: true,
        saved: None,
        version: None,
    }
}

#[cfg(test)]
#[path = "formats_tests.rs"]
mod tests;
