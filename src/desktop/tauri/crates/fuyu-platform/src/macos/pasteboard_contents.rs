use objc2::{
    msg_send,
    rc::{autoreleasepool, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions};
use objc2_foundation::{NSArray, NSData, NSString};

use super::pasteboard::general_pasteboard;
use crate::pasteboard_items::{collect, is_private_type, Items, TEXT_TYPE};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedContents {
    items: Items,
}

impl SavedContents {
    #[doc(hidden)]
    pub fn of(items: Items) -> Self {
        Self { items }
    }

    #[doc(hidden)]
    pub fn items(&self) -> &Items {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn is_private(&self) -> bool {
        self.items.iter().flatten().any(|(kind, _)| is_private_type(kind))
    }
}

fn items_of(board: &NSPasteboard) -> Vec<Retained<AnyObject>> {
    let items: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![board, pasteboardItems] };
    items.map(|items| items.iter().collect()).unwrap_or_default()
}

fn kinds_of(item: &AnyObject) -> Vec<String> {
    let kinds: Option<Retained<NSArray<NSString>>> = unsafe { msg_send![item, types] };
    kinds.map(|kinds| kinds.iter().map(|kind| kind.to_string()).collect()).unwrap_or_default()
}

fn data_of(item: &AnyObject, kind: &str) -> Option<Vec<u8>> {
    let data: Option<Retained<NSData>> = unsafe { msg_send![item, dataForType: &*NSString::from_str(kind)] };
    data.map(|data| data.to_vec())
}

fn item_with(entries: &[(String, Vec<u8>)]) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSPasteboardItem")?;
    let item: Retained<AnyObject> = unsafe { msg_send![class, new] };
    for (kind, data) in entries {
        let _: bool = unsafe { msg_send![&*item, setData: &*NSData::with_bytes(data), forType: &*NSString::from_str(kind)] };
    }
    Some(item)
}

fn put(board: &NSPasteboard, saved: &SavedContents) -> bool {
    let Some(objects) = saved.items.iter().map(|entries| item_with(entries)).collect::<Option<Vec<_>>>() else {
        return false;
    };
    if saved.is_private() {
        board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
    } else {
        board.clearContents();
    }
    objects.is_empty() || unsafe { msg_send![board, writeObjects: &*NSArray::from_retained_slice(&objects)] }
}

pub fn save_contents() -> SavedContents {
    autoreleasepool(|_| {
        let items = general_pasteboard().map(|board| items_of(&board)).unwrap_or_default();
        let read = |item: &Retained<AnyObject>| -> Vec<(String, Vec<u8>)> {
            kinds_of(item).into_iter().filter_map(|kind| data_of(item, &kind).map(|data| (kind, data))).collect()
        };
        SavedContents { items: items.iter().map(read).filter(|entries| !entries.is_empty()).collect() }
    })
}

pub fn restore_contents(saved: &SavedContents) -> bool {
    autoreleasepool(|_| general_pasteboard().is_some_and(|board| put(&board, saved)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    name: Option<String>,
}

impl Board {
    pub fn general() -> Self {
        Self { name: None }
    }

    #[doc(hidden)]
    pub fn unique() -> Self {
        autoreleasepool(|_| Self { name: Some(NSPasteboard::pasteboardWithUniqueName().name().to_string()) })
    }

    #[doc(hidden)]
    pub fn release(self) {
        autoreleasepool(|_| {
            if let Some(board) = self.name.is_some().then(|| self.open()).flatten() {
                let _: () = unsafe { msg_send![&*board, releaseGlobally] };
            }
        });
    }

    fn open(&self) -> Option<Retained<NSPasteboard>> {
        match &self.name {
            Some(name) => Some(NSPasteboard::pasteboardWithName(&NSString::from_str(name))),
            None => general_pasteboard(),
        }
    }

    fn kinds(&self) -> Vec<String> {
        autoreleasepool(|_| {
            let kinds = self.open().and_then(|board| board.types());
            kinds.map(|kinds| kinds.iter().map(|kind| kind.to_string()).collect()).unwrap_or_default()
        })
    }

    pub fn is_empty(&self) -> bool {
        self.kinds().is_empty()
    }

    pub fn is_private(&self) -> bool {
        self.kinds().iter().any(|kind| is_private_type(kind))
    }

    pub fn version(&self) -> Option<u32> {
        let count = autoreleasepool(|_| self.open().map(|board| board.changeCount()))?;
        let is_filled = u32::from(!self.is_empty());
        u32::try_from(count).ok()?.checked_mul(2)?.checked_add(is_filled)
    }

    pub fn text(&self) -> Option<String> {
        autoreleasepool(|_| {
            items_of(&*self.open()?).iter().find_map(|item| {
                let text: Option<Retained<NSString>> = unsafe { msg_send![&**item, stringForType: &*NSString::from_str(TEXT_TYPE)] };
                text.map(|text| text.to_string())
            })
        })
    }

    pub fn save(&self, is_late: impl FnMut() -> bool) -> Option<SavedContents> {
        autoreleasepool(|_| {
            let items = items_of(&*self.open()?);
            let kinds: Vec<Vec<String>> = items.iter().map(|item| kinds_of(item)).collect();
            collect(&kinds, |item, kind| data_of(&items[item], kind), is_late).map(|items| SavedContents { items })
        })
    }

    pub fn restore(&self, saved: &SavedContents) -> bool {
        autoreleasepool(|_| self.open().is_some_and(|board| put(&board, saved)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Board, SavedContents};

    #[test]
    fn clearing_and_filling_a_pasteboard_are_told_apart() {
        let board = Board::unique();
        assert!(board.restore(&SavedContents::default()));
        let cleared = board.version();
        assert!(board.is_empty());
        assert!(board.restore(&SavedContents::of(vec![vec![("public.utf8-plain-text".into(), b"new".to_vec())]])));
        let filled = board.version();
        let again = board.version();
        let is_empty = board.is_empty();
        board.release();
        assert!(!is_empty);
        assert_eq!(filled, again);
        assert!(cleared.is_some() && cleared != filled);
        assert_eq!(filled.map(|version| version % 2), Some(1));
    }
}
