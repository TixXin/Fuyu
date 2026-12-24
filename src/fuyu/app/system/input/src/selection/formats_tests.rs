use super::*;

fn plain(id: u32) -> Format {
    Format { id, name: None }
}

fn named(id: u32, name: &str) -> Format {
    Format {
        id,
        name: Some(name.to_string()),
    }
}

fn ids(saved: Option<Saved>) -> Option<Vec<u32>> {
    saved.map(|saved| saved.into_iter().map(|(id, _)| id).collect())
}

#[test]
fn copied_files_and_formatted_text_are_kept_whole_and_in_order() {
    let files = [
        named(0xC001, "Shell IDList Array"),
        named(0xC002, "DataObject"),
        plain(CF_HDROP),
        named(0xC003, "Preferred DropEffect"),
    ];
    assert_eq!(
        ids(collect(&files, |id| Some(vec![id as u8]), |_| false)),
        Some(vec![0xC001, CF_HDROP, 0xC003])
    );
    let rich = [
        named(0xC010, "HTML Format"),
        plain(CF_UNICODETEXT),
        named(0xC011, "Rich Text Format"),
        plain(16),
        plain(CF_TEXT),
        plain(CF_OEMTEXT),
    ];
    assert_eq!(
        ids(collect(&rich, |id| Some(vec![id as u8]), |_| false)),
        Some(vec![0xC010, CF_UNICODETEXT, 0xC011, 16])
    );
}

#[test]
fn a_picture_is_saved_once_and_never_as_a_drawing_handle() {
    let picture = [
        plain(2),
        plain(CF_DIBV5),
        named(0xC020, "PNG"),
        plain(CF_DIB),
        plain(14),
        plain(0x301),
    ];
    assert_eq!(
        ids(collect(&picture, |_| Some(vec![1]), |_| false)),
        Some(vec![CF_DIBV5, 0xC020])
    );
}

#[test]
fn a_private_mark_survives_even_without_data() {
    let secret = [
        plain(CF_UNICODETEXT),
        named(0xC030, "Clipboard Viewer Ignore"),
        named(0xC031, "CanIncludeInClipboardHistory"),
    ];
    let read = |id| (id == CF_UNICODETEXT).then(|| vec![65, 0, 0, 0]);
    assert_eq!(
        collect(&secret, read, |_| false),
        Some(vec![
            (CF_UNICODETEXT, vec![65, 0, 0, 0]),
            (0xC030, vec![0; 4]),
            (0xC031, vec![0; 4])
        ])
    );
}

#[test]
fn a_clipboard_that_is_too_slow_to_read_in_full_is_not_saved_in_part() {
    let formats = [
        named(0xC040, "Slow"),
        named(0xC041, "Slower"),
        plain(CF_UNICODETEXT),
    ];
    let reads = std::cell::Cell::new(0);
    let read = |_| {
        reads.set(reads.get() + 1);
        Some(vec![1])
    };
    assert_eq!(ids(collect(&formats, read, |_| reads.get() > 0)), None);
}

#[test]
fn one_format_that_cannot_be_read_does_not_stop_the_rest_from_being_saved() {
    let cells = [
        plain(CF_UNICODETEXT),
        named(0xC042, "Biff12"),
        named(0xC010, "HTML Format"),
    ];
    assert_eq!(
        ids(collect(
            &cells,
            |id| (id != 0xC042).then(|| vec![1]),
            |_| false
        )),
        Some(vec![CF_UNICODETEXT, 0xC010])
    );
}

#[test]
fn files_that_exist_only_as_a_list_are_not_saved() {
    let attachment = [
        named(0xC060, "FileGroupDescriptorW"),
        named(0xC061, "FileContents"),
        named(0xC062, "RenPrivateItem"),
    ];
    assert_eq!(collect(&attachment, |_| Some(vec![1]), |_| false), None);
    let on_disk = [plain(CF_HDROP), named(0xC060, "filegroupdescriptorw")];
    assert_eq!(
        ids(collect(&on_disk, |_| Some(vec![1]), |_| false)),
        Some(vec![CF_HDROP, 0xC060])
    );
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_told_apart_from_an_empty_one() {
    assert_eq!(collect(&[], |_| None, |_| false), Some(Vec::new()));
    assert_eq!(collect(&[plain(14)], |_| Some(vec![1]), |_| false), None);
    assert_eq!(
        collect(
            &[plain(CF_DIB), named(0xC030, "Clipboard Viewer Ignore")],
            |_| None,
            |_| false
        ),
        None
    );
}

#[test]
fn a_clipboard_cleared_with_an_empty_data_object_is_saved_as_an_empty_one() {
    let cleared = [
        named(0xC002, "DataObject"),
        named(0xC003, "Ole Private Data"),
    ];
    for formats in [&cleared[..], &cleared[..1]] {
        assert_eq!(
            collect(formats, |_| Some(vec![1]), |_| false),
            Some(Vec::new())
        );
    }
    let unreadable = [
        cleared[0].clone(),
        plain(CF_UNICODETEXT),
        cleared[1].clone(),
    ];
    assert_eq!(collect(&unreadable, |_| None, |_| false), None);
}

#[test]
fn a_private_mark_is_known_however_its_name_is_spelled() {
    let secret = [
        plain(CF_UNICODETEXT),
        named(0xC030, "clipboard viewer ignore"),
        named(0xC032, "dataobject"),
    ];
    let read = |id| (id != 0xC030).then(|| vec![65, 0]);
    assert_eq!(
        collect(&secret, read, |_| false),
        Some(vec![(CF_UNICODETEXT, vec![65, 0]), (0xC030, vec![0; 4])])
    );
}

#[test]
fn a_clipboard_whose_content_cannot_be_read_is_not_saved_as_its_leftover_details() {
    let text = [
        plain(CF_UNICODETEXT),
        plain(CF_LOCALE),
        named(0xC050, "Preferred DropEffect"),
    ];
    assert_eq!(
        collect(
            &text,
            |id| (id != CF_UNICODETEXT).then(|| vec![1]),
            |_| false
        ),
        None
    );
    assert_eq!(
        ids(collect(&[plain(CF_LOCALE)], |_| Some(vec![1]), |_| false)),
        Some(vec![CF_LOCALE])
    );
}

#[test]
fn a_history_mark_that_cannot_be_read_counts_as_private() {
    let marked = [
        plain(CF_UNICODETEXT),
        named(0xC031, "CanIncludeInClipboardHistory"),
    ];
    for (mark, private) in [
        (Some(vec![1, 0, 0, 0]), false),
        (Some(vec![0; 4]), true),
        (Some(vec![1]), true),
        (None, true),
    ] {
        assert_eq!(
            marked_private(&marked, |_| mark.clone()),
            private,
            "{mark:?}"
        );
    }
    assert!(marked_private(
        &[named(0xC030, "clipboard viewer ignore")],
        |_| None
    ));
    assert!(!marked_private(&[plain(CF_UNICODETEXT)], |_| None));
}

fn taken(text: &str, private: bool, version: u32) -> Before<Saved> {
    Before {
        original: Some(text.to_string()),
        private,
        saved: Some(Vec::new()),
        version: Some(version),
    }
}

#[test]
fn a_clipboard_that_changes_while_it_is_read_is_read_again() {
    let mut takes = vec![taken("482913", true, 2), taken("hello", false, 1)];
    let before = settled(|| takes.pop(), || Some(2));
    assert_eq!(
        (before.original.as_deref(), before.private, before.version),
        (Some("482913"), true, Some(2))
    );
}

#[test]
fn a_clipboard_that_cannot_be_read_in_one_go_is_private_and_not_saved() {
    let mut now = 0;
    let restless = settled(
        || Some(taken("482913", false, 0)),
        || {
            now += 1;
            Some(now)
        },
    );
    assert_eq!(
        (restless.original, restless.private, restless.saved),
        (None, true, None)
    );
    assert_eq!(now, TAKE_ATTEMPTS as u32);
    let busy = settled(|| None, || Some(1));
    assert_eq!(
        (busy.original, busy.private, busy.saved),
        (None, true, None)
    );
}

fn link(contents: u32) -> [Format; 6] {
    [
        named(0xC070, "text/x-moz-url"),
        named(0xC060, "FileGroupDescriptorW"),
        named(contents, "FileContents"),
        named(0xC071, "UniformResourceLocatorW"),
        plain(CF_UNICODETEXT),
        named(0xC010, "HTML Format"),
    ]
}

#[test]
fn a_link_copied_in_a_browser_is_saved_although_it_also_offers_a_shortcut_file() {
    assert_eq!(
        ids(collect(&link(0xC061), |_| Some(vec![1]), |_| false)),
        Some(vec![0xC070, 0xC060, 0xC061, 0xC071, CF_UNICODETEXT, 0xC010])
    );
}

#[test]
fn copied_mail_is_not_saved_as_the_text_that_comes_with_it() {
    let mail = [
        named(0xC060, "FileGroupDescriptorW"),
        named(0xC061, "FileContents"),
        plain(CF_UNICODETEXT),
        named(0xC010, "HTML Format"),
    ];
    assert_eq!(collect(&mail, |_| Some(vec![1]), |_| false), None);
    assert_eq!(
        collect(&mail, |id| (id != 0xC061).then(|| vec![1]), |_| false),
        None
    );
    let on_disk = [
        plain(CF_HDROP),
        named(0xC060, "FileGroupDescriptorW"),
        plain(CF_UNICODETEXT),
    ];
    assert_eq!(
        ids(collect(&on_disk, |_| Some(vec![1]), |_| false)),
        Some(vec![CF_HDROP, 0xC060, CF_UNICODETEXT])
    );
}

#[test]
fn a_file_list_whose_files_cannot_be_saved_is_left_out_and_never_saved_alone() {
    assert_eq!(
        ids(collect(&link(0xC061), |_| Some(vec![1]), |id| id == 0xC061)),
        Some(vec![0xC070, 0xC071, CF_UNICODETEXT, 0xC010])
    );
    assert_eq!(
        ids(collect(
            &link(0xC061),
            |id| (id != 0xC061).then(|| vec![1]),
            |_| false
        )),
        Some(vec![0xC070, 0xC071, CF_UNICODETEXT, 0xC010])
    );
    let is_main = |id| matches!(id, CF_UNICODETEXT | 0xC010);
    assert_eq!(
        collect(
            &link(0xC061),
            |id| (!is_main(id)).then(|| vec![1]),
            |_| false
        ),
        None
    );
}

#[test]
fn an_embedded_object_that_takes_too_long_does_not_stop_the_copy() {
    let cells = [
        named(0xC080, "Embed Source"),
        named(0xC081, "Link Source"),
        plain(CF_UNICODETEXT),
        named(0xC042, "Biff12"),
        named(0xC082, "Embedded Object"),
    ];
    let reads = std::cell::Cell::new(0);
    let read = |_| {
        reads.set(reads.get() + 1);
        Some(vec![1])
    };
    assert_eq!(
        ids(collect(&cells, read, |_| reads.get() >= 2)),
        Some(vec![CF_UNICODETEXT, 0xC042])
    );
    reads.set(0);
    assert_eq!(ids(collect(&cells, read, |_| reads.get() >= 1)), None);
}

#[test]
fn an_embedded_object_that_takes_too_long_and_is_all_there_is_is_not_given_up() {
    let drawing = [named(0xC080, "Embed Source"), named(0xC083, "Drawing")];
    assert_eq!(
        ids(collect(&drawing, |_| Some(vec![1]), |id| id == 0xC080)),
        None
    );
    assert_eq!(
        ids(collect(&drawing, |_| Some(vec![1]), |_| false)),
        Some(vec![0xC080, 0xC083])
    );
}
