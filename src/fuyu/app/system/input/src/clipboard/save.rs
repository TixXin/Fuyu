use super::{
    board::{Dialect, Items},
    content::{WIN_DIB, WIN_DIBV5, WIN_FILES, WIN_HTML, WIN_PNG, WIN_TEXT},
    marks,
};

const ANSI_TEXT: [&str; 2] = ["CF_TEXT", "CF_OEMTEXT"];
const FIRST: [&str; 4] = [WIN_TEXT, WIN_FILES, WIN_DIB, WIN_DIBV5];
const NOT_MEMORY: [&str; 8] = [
    "CF_BITMAP",
    "CF_METAFILEPICT",
    "CF_PALETTE",
    "CF_ENHMETAFILE",
    "CF_OWNERDISPLAY",
    "CF_DSPBITMAP",
    "CF_DSPMETAFILEPICT",
    "CF_DSPENHMETAFILE",
];
const OWNER_ONLY: std::ops::RangeInclusive<u32> = 0x200..=0x3FF;
const LIVE_OBJECTS: [&str; 2] = ["DataObject", "Ole Private Data"];
const VIRTUAL_FILES: [&str; 3] = [
    "FileGroupDescriptorW",
    "FileGroupDescriptor",
    "FileContents",
];
const LINKS: [&str; 2] = ["UniformResourceLocatorW", "text/x-moz-url"];
const FILE_CONTENTS: &str = "FileContents";
const MAIN_NAMES: [&str; 8] = [
    WIN_HTML,
    WIN_PNG,
    "CF_TEXT",
    "CF_OEMTEXT",
    WIN_TEXT,
    WIN_DIB,
    WIN_DIBV5,
    WIN_FILES,
];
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
const DETAILS: [&str; 6] = [
    "CF_LOCALE",
    "Preferred DropEffect",
    "Shell Object Offsets",
    "Object Descriptor",
    "Link Source Descriptor",
    "DropDescription",
];

fn is_one_of(kind: &str, names: &[&str]) -> bool {
    names.iter().any(|name| name.eq_ignore_ascii_case(kind))
}

fn is_extra(kind: &str) -> bool {
    is_one_of(kind, &EMBEDDED) || is_one_of(kind, &VIRTUAL_FILES)
}

fn is_detail(kind: &str) -> bool {
    is_one_of(kind, &DETAILS) || marks::is_mark(Dialect::Windows, kind)
}

fn is_owner_only(kind: &str) -> bool {
    kind.strip_prefix('#')
        .and_then(|number| number.parse().ok())
        .is_some_and(|number: u32| OWNER_ONLY.contains(&number))
}

fn worth_saving(kinds: &[String]) -> Vec<&str> {
    let kinds = kinds.iter().map(String::as_str);
    let has_unicode = kinds.clone().any(|kind| kind == WIN_TEXT);
    let picture = kinds
        .clone()
        .find(|kind| *kind == WIN_DIB || *kind == WIN_DIBV5);
    kinds
        .filter(|kind| match *kind {
            kind if ANSI_TEXT.contains(&kind) => !has_unicode,
            WIN_DIB | WIN_DIBV5 => picture == Some(*kind),
            kind => {
                !is_one_of(kind, &NOT_MEMORY)
                    && !is_owner_only(kind)
                    && !is_one_of(kind, &LIVE_OBJECTS)
            }
        })
        .collect()
}

pub fn collect(
    dialect: Dialect,
    items: &[Vec<String>],
    read: impl FnMut(usize, &str) -> Option<Vec<u8>>,
    is_late: impl FnMut() -> bool,
) -> Option<Items> {
    match dialect {
        Dialect::Windows => {
            let kinds: Vec<String> = items.iter().flatten().cloned().collect();
            windows(&kinds, read, is_late).map(|saved| {
                if saved.is_empty() {
                    Items::new()
                } else {
                    vec![saved]
                }
            })
        }
        Dialect::Mac => mac(items, read, is_late),
    }
}

fn windows(
    kinds: &[String],
    mut read: impl FnMut(usize, &str) -> Option<Vec<u8>>,
    mut is_late: impl FnMut() -> bool,
) -> Option<Vec<(String, Vec<u8>)>> {
    if kinds.iter().all(|kind| is_one_of(kind, &LIVE_OBJECTS)) {
        return Some(Vec::new());
    }
    let has_file_list = kinds.iter().any(|kind| is_one_of(kind, &VIRTUAL_FILES));
    let has_real_files = kinds
        .iter()
        .any(|kind| kind == WIN_FILES || is_one_of(kind, &LINKS));
    if has_file_list && !has_real_files {
        return None;
    }
    let wanted = worth_saving(kinds);
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by_key(|&index| match wanted[index] {
        kind if FIRST.contains(&kind) || marks::is_mark(Dialect::Windows, kind) => 0,
        kind if is_extra(kind) => 2,
        _ => 1,
    });
    let mut saved: Vec<(usize, Vec<u8>)> = Vec::new();
    for index in order {
        let kind = wanted[index];
        let is_mark = marks::is_mark(Dialect::Windows, kind);
        if !is_mark && is_late() {
            let has_main = saved
                .iter()
                .any(|(index, _)| is_one_of(wanted[*index], &MAIN_NAMES));
            if is_extra(kind) && has_main {
                break;
            }
            return None;
        }
        let data = read(0, kind).filter(|data| !data.is_empty());
        if let Some(data) = data.or_else(|| is_mark.then(|| vec![0; 4])) {
            saved.push((index, data));
        }
    }
    let has_main = saved
        .iter()
        .any(|(index, _)| is_one_of(wanted[*index], &MAIN_NAMES));
    if has_file_list && !has_main {
        return None;
    }
    let is_contents = |kind: &str| kind.eq_ignore_ascii_case(FILE_CONTENTS);
    let has_contents = saved.iter().any(|(index, _)| is_contents(wanted[*index]));
    if !has_contents && kinds.iter().any(|kind| is_contents(kind)) {
        saved.retain(|(index, _)| !is_one_of(wanted[*index], &VIRTUAL_FILES));
    }
    saved.sort_by_key(|(index, _)| *index);
    let has_content = saved.iter().any(|(index, _)| !is_detail(wanted[*index]));
    (has_content || kinds.iter().all(|kind| is_detail(kind))).then(|| {
        saved
            .into_iter()
            .map(|(index, data)| (wanted[index].to_owned(), data))
            .collect()
    })
}

fn mac(
    items: &[Vec<String>],
    mut read: impl FnMut(usize, &str) -> Option<Vec<u8>>,
    mut is_late: impl FnMut() -> bool,
) -> Option<Items> {
    let is_mark = |kind: &str| marks::is_mark(Dialect::Mac, kind);
    let mut saved = Items::new();
    for (index, kinds) in items.iter().enumerate() {
        let mut entries = Vec::new();
        for kind in kinds {
            let data = if is_mark(kind) {
                Some(read(index, kind).unwrap_or_default())
            } else if is_late() {
                return None;
            } else {
                read(index, kind)
            };
            entries.extend(data.map(|data| (kind.clone(), data)));
        }
        if kinds.iter().any(|kind| !is_mark(kind))
            && !entries.iter().any(|(kind, _)| !is_mark(kind))
        {
            return None;
        }
        if !entries.is_empty() {
            saved.push(entries);
        }
    }
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RICH: &str = "Rich Text Format";

    fn win(
        kinds: &[&str],
        read: impl FnMut(&str) -> Option<Vec<u8>>,
        is_late: impl FnMut() -> bool,
    ) -> Option<Vec<String>> {
        let items = vec![kinds.iter().map(|kind| kind.to_string()).collect()];
        let mut read = read;
        let saved = collect(Dialect::Windows, &items, |_, kind| read(kind), is_late)?;
        Some(saved.into_iter().flatten().map(|(kind, _)| kind).collect())
    }

    fn all(_: &str) -> Option<Vec<u8>> {
        Some(vec![1])
    }

    fn never() -> bool {
        false
    }

    #[test]
    fn everything_in_memory_is_kept_in_its_order_and_handles_are_not() {
        let board = [
            WIN_HTML,
            WIN_TEXT,
            RICH,
            "CF_LOCALE",
            "CF_TEXT",
            "CF_BITMAP",
            "#769",
            "DataObject",
        ];
        assert_eq!(
            win(&board, all, never),
            Some(vec![
                WIN_HTML.into(),
                WIN_TEXT.into(),
                RICH.into(),
                "CF_LOCALE".into()
            ])
        );
        let picture = ["CF_BITMAP", WIN_DIBV5, WIN_PNG, WIN_DIB];
        assert_eq!(
            win(&picture, all, never),
            Some(vec![WIN_DIBV5.into(), WIN_PNG.into()])
        );
    }

    #[test]
    fn a_clipboard_that_cannot_be_saved_is_told_apart_from_an_empty_one() {
        assert_eq!(win(&[], |_| None, never), Some(Vec::new()));
        assert_eq!(
            win(&["DataObject", "Ole Private Data"], all, never),
            Some(Vec::new())
        );
        assert_eq!(win(&["CF_ENHMETAFILE"], all, never), None);
        assert_eq!(
            win(
                &[WIN_TEXT, "CF_LOCALE"],
                |kind| (kind != WIN_TEXT).then(|| vec![1]),
                never
            ),
            None
        );
        assert_eq!(win(&[WIN_TEXT, "Slow"], all, || true), None);
    }

    #[test]
    fn privacy_marks_are_kept_even_without_data() {
        let board = [
            WIN_TEXT,
            "clipboard viewer ignore",
            "CanIncludeInClipboardHistory",
        ];
        let read = |kind: &str| (kind == WIN_TEXT).then(|| vec![65, 0]);
        assert_eq!(win(&board, read, never).map(|kept| kept.len()), Some(3));
    }

    #[test]
    fn files_that_exist_only_as_a_list_are_not_saved() {
        let attachment = ["FileGroupDescriptorW", "FileContents", "RenPrivateItem"];
        assert_eq!(win(&attachment, all, never), None);
        let mail = ["FileGroupDescriptorW", "FileContents", WIN_TEXT];
        assert_eq!(win(&mail, all, never), None);
        let on_disk = [WIN_FILES, "filegroupdescriptorw"];
        assert_eq!(win(&on_disk, all, never).map(|kept| kept.len()), Some(2));
    }

    #[test]
    fn an_embedded_object_that_takes_too_long_is_left_out() {
        let cells = ["Embed Source", WIN_TEXT, "Biff12"];
        let mut asked = 0;
        let late_after_two = || {
            asked += 1;
            asked > 2
        };
        assert_eq!(
            win(&cells, all, late_after_two),
            Some(vec![WIN_TEXT.into(), "Biff12".into()])
        );
    }

    #[test]
    fn a_mac_clipboard_keeps_every_item_or_nothing() {
        let kinds = |kinds: &[&str]| {
            kinds
                .iter()
                .map(|kind| kind.to_string())
                .collect::<Vec<_>>()
        };
        let items = vec![
            kinds(&["public.utf8-plain-text", marks::CONCEALED]),
            kinds(&["public.tiff"]),
        ];
        let read = |_: usize, kind: &str| (kind != marks::CONCEALED).then(|| vec![7]);
        let saved = collect(Dialect::Mac, &items, read, never).expect("saved");
        assert_eq!(
            (saved.len(), saved[0][1].clone()),
            (2, (marks::CONCEALED.to_owned(), Vec::new()))
        );
        let lost = |item: usize, _: &str| (item == 0).then(|| vec![7]);
        assert_eq!(collect(Dialect::Mac, &items, lost, never), None);
        assert_eq!(collect(Dialect::Mac, &items, read, || true), None);
        assert_eq!(
            collect(Dialect::Mac, &[], read, || true),
            Some(Items::new())
        );
    }
}
