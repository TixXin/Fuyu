use objc2::{
    msg_send,
    rc::{autoreleasepool, Retained},
    runtime::{AnyClass, AnyObject, ProtocolObject},
    ClassType,
};
use objc2_app_kit::{NSPasteboard, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString, NSURL};

use crate::pasteboard_items::{FILE_URL_TYPE, PRIVATE_TYPES, TEXT_TYPE};

pub use super::pasteboard_contents::{restore_contents, save_contents, Board, SavedContents};

const SOURCE_TYPE: &str = "org.nspasteboard.source";
const REMOTE_TYPE: &str = "com.apple.is-remote-clipboard";

pub(super) fn general_pasteboard() -> Option<Retained<NSPasteboard>> {
    unsafe { msg_send![NSPasteboard::class(), generalPasteboard] }
}

pub fn change_count() -> isize {
    autoreleasepool(|_| general_pasteboard().map_or(0, |board| board.changeCount()))
}

pub fn access_behavior() -> Option<isize> {
    objc2::MainThreadMarker::new()?;
    autoreleasepool(|_| {
        let board = general_pasteboard()?;
        let known: bool = unsafe { msg_send![&*board, respondsToSelector: objc2::sel!(accessBehavior)] };
        known.then(|| board.accessBehavior().0)
    })
}

pub fn types() -> Vec<String> {
    autoreleasepool(|_| {
        general_pasteboard()
            .and_then(|board| board.types())
            .map(|types| types.iter().map(|kind| kind.to_string()).collect())
            .unwrap_or_default()
    })
}

pub fn is_private_type(kind: &str) -> bool {
    crate::pasteboard_items::is_private_type(kind)
}

pub fn is_remote_type(kind: &str) -> bool {
    kind == REMOTE_TYPE
}

pub fn source_bundle_id() -> Option<String> {
    let id = autoreleasepool(|_| {
        Some(general_pasteboard()?.stringForType(&NSString::from_str(SOURCE_TYPE))?.to_string())
    })?;
    let id = id.trim().to_string();
    (!id.is_empty()).then_some(id)
}

pub fn write_files(paths: &[String]) -> bool {
    autoreleasepool(|_| {
        let Some(board) = general_pasteboard() else {
            return false;
        };
        let writers: Vec<_> = paths
            .iter()
            .map(|path| ProtocolObject::<dyn NSPasteboardWriting>::from_retained(NSURL::fileURLWithPath(&NSString::from_str(path))))
            .collect();
        board.clearContents();
        board.writeObjects(&NSArray::from_retained_slice(&writers))
    })
}

const PNG_TYPE: &str = "public.png";

fn file_url(path: &str) -> Option<Retained<NSString>> {
    NSURL::fileURLWithPath(&NSString::from_str(path)).absoluteString()
}

pub fn write_image(png: &[u8], file: Option<&str>) -> bool {
    autoreleasepool(|_| {
        let Some(board) = general_pasteboard() else {
            return false;
        };
        board.clearContents();
        let mut written = board.setData_forType(Some(&NSData::with_bytes(png)), &NSString::from_str(PNG_TYPE));
        if let Some(url) = file.and_then(file_url) {
            written &= board.setString_forType(&url, &NSString::from_str(FILE_URL_TYPE));
        }
        written
    })
}

pub fn write_file_with_text(path: &str, text: &str) -> bool {
    autoreleasepool(|_| {
        let Some(board) = general_pasteboard() else {
            return false;
        };
        board.clearContents();
        let Some(url) = file_url(path) else {
            return false;
        };
        board.setString_forType(&url, &NSString::from_str(FILE_URL_TYPE))
            && board.setString_forType(&NSString::from_str(text), &NSString::from_str(TEXT_TYPE))
    })
}

pub fn write_text(text: &str) -> bool {
    autoreleasepool(|_| {
        let Some(board) = general_pasteboard() else {
            return false;
        };
        board.clearContents();
        board.setString_forType(&NSString::from_str(text), &NSString::from_str(TEXT_TYPE))
    })
}

pub fn write_transient_text(text: &str) -> bool {
    autoreleasepool(|_| {
        let Some(board) = general_pasteboard() else {
            return false;
        };
        board.clearContents();
        board.setString_forType(&NSString::from_str(text), &NSString::from_str(TEXT_TYPE))
            && board.setData_forType(Some(&NSData::new()), &NSString::from_str(PRIVATE_TYPES[1]))
    })
}

fn concealed_item(text: &str) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSPasteboardItem")?;
    let item: Retained<AnyObject> = unsafe { msg_send![class, new] };
    let empty = NSData::new();
    let marked = PRIVATE_TYPES[..2].iter().all(|kind| unsafe { msg_send![&*item, setData: &*empty, forType: &*NSString::from_str(kind)] });
    let filled: bool = marked && unsafe { msg_send![&*item, setString: &*NSString::from_str(text), forType: &*NSString::from_str(TEXT_TYPE)] };
    filled.then_some(item)
}

fn replace_or_clear(clear: impl Fn(), write: impl FnOnce() -> bool) -> bool {
    clear();
    let written = write();
    if !written {
        clear();
    }
    written
}

fn write_concealed_to(board: &NSPasteboard, text: &str) -> bool {
    let Some(item) = concealed_item(text) else {
        return false;
    };
    let items = NSArray::from_retained_slice(&[item]);
    replace_or_clear(
        || {
            board.clearContents();
        },
        || unsafe { msg_send![board, writeObjects: &*items] },
    )
}

pub fn write_concealed_text(text: &str) -> bool {
    autoreleasepool(|_| general_pasteboard().is_some_and(|board| write_concealed_to(&board, text)))
}

pub fn transform(text: &str, transform: &str) -> Option<String> {
    autoreleasepool(|_| {
        NSString::from_str(text)
            .stringByApplyingTransform_reverse(&NSString::from_str(transform), false)
            .map(|converted| converted.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::{change_count, replace_or_clear, transform, types, write_concealed_to, PRIVATE_TYPES, TEXT_TYPE};
    use objc2::{msg_send, rc::Retained, runtime::AnyObject, ClassType};
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::{NSArray, NSString};
    use std::cell::RefCell;

    #[test]
    fn concealed_text_and_its_markers_land_together_on_one_item() {
        let board: Retained<NSPasteboard> = unsafe { msg_send![NSPasteboard::class(), pasteboardWithUniqueName] };
        assert!(write_concealed_to(&board, "482913"));
        let items: Retained<NSArray<AnyObject>> = unsafe { msg_send![&*board, pasteboardItems] };
        assert_eq!(items.len(), 1);
        let kinds: Retained<NSArray<NSString>> = unsafe { msg_send![&*items.objectAtIndex(0), types] };
        let kinds: Vec<String> = kinds.iter().map(|kind| kind.to_string()).collect();
        for kind in [TEXT_TYPE, PRIVATE_TYPES[0], PRIVATE_TYPES[1]] {
            assert!(kinds.iter().any(|seen| seen == kind), "{kind} is missing from {kinds:?}");
        }
        let text = board.stringForType(&NSString::from_str(TEXT_TYPE)).map(|text| text.to_string());
        let _: () = unsafe { msg_send![&*board, releaseGlobally] };
        assert_eq!(text.as_deref(), Some("482913"));
    }

    #[test]
    fn a_failed_concealed_write_leaves_nothing_on_the_board() {
        let board = RefCell::new("old".to_string());
        let written = replace_or_clear(
            || board.borrow_mut().clear(),
            || {
                board.borrow_mut().push_str("482913");
                false
            },
        );
        assert!(!written);
        assert_eq!(*board.borrow(), "");
    }

    #[test]
    fn pasteboard_reads_and_transform_work_off_main_thread() {
        let handle = std::thread::spawn(|| {
            let _ = change_count();
            let _ = types();
            transform("繁體", "Hant-Hans")
        });
        assert_eq!(handle.join().ok(), Some(Some("繁体".to_string())));
    }
}
