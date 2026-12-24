use std::{
    ffi::{c_char, c_int, c_void},
    ptr, thread,
    time::{Duration, Instant},
};

use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions};
use objc2_foundation::{NSArray, NSData, NSString};

use super::{
    Accessible, Desk, Hush,
    items::{Items, TEXT_TYPE, collect, is_private_type, write_until_kept},
    port::{Before, CAPTURE_HUSH, ClipboardPort, LATE_COPY_HUSH, Source},
    target::{CopyKeys, Front, Program, Reach},
};

const TAKE_ATTEMPTS: usize = 3;
const READ_BUDGET: Duration = Duration::from_millis(400);
const WRITE_PAUSE: Duration = Duration::from_millis(40);
const KEY_HOLD: Duration = Duration::from_millis(12);
const AX_TIMEOUT: f32 = 1.0;
const KEY_C: u16 = 8;
const COMMAND: u64 = 0x0010_0008;
const SESSION_TAP: u32 = 1;
const PATH_BYTES: usize = 4096;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateSystemWide() -> *const c_void;
    fn AXUIElementSetMessagingTimeout(element: *const c_void, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *mut *const c_void,
    ) -> i32;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *const c_void;
    fn CGEventSetFlags(event: *const c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *const c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
    fn CFGetTypeID(value: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
}

unsafe extern "C" {
    fn proc_pidpath(process: c_int, buffer: *mut c_void, size: u32) -> c_int;
}

pub struct System {
    hush: Hush,
}

impl System {
    pub fn new(hush: Hush) -> Self {
        Self { hush }
    }
}

impl Desk for System {
    type Clipboard = SystemClipboard;

    fn front(&self) -> Front {
        Front {
            window: 0,
            process: front_process().unwrap_or(0),
        }
    }

    fn program(&self, front: Front) -> Program {
        Program {
            path: path_of(front.process).unwrap_or_default(),
            class: String::new(),
        }
    }

    fn reach(&self, _: Front) -> Reach {
        Reach::Open
    }

    fn accessible(&self) -> Accessible {
        autoreleasepool(|_| read_focused())
    }

    fn clipboard(&self, _: Front, _: bool) -> SystemClipboard {
        SystemClipboard {
            board: Board::general(),
            hush: self.hush.clone(),
        }
    }

    fn may_send_keys(&self) -> bool {
        if unsafe { CGPreflightPostEventAccess() } {
            return true;
        }
        unsafe { CGRequestPostEventAccess() };
        false
    }

    fn send_copy(&self, _: CopyKeys) {
        for down in [true, false] {
            if !down {
                thread::sleep(KEY_HOLD);
            }
            let event = unsafe { CGEventCreateKeyboardEvent(ptr::null(), KEY_C, down) };
            if event.is_null() {
                return;
            }
            unsafe {
                CGEventSetFlags(event, COMMAND);
                CGEventPost(SESSION_TAP, event);
                CFRelease(event);
            }
        }
    }
}

fn front_process() -> Option<u32> {
    autoreleasepool(|_| {
        let class = AnyClass::get(c"NSWorkspace")?;
        let workspace: Option<Retained<AnyObject>> = unsafe { msg_send![class, sharedWorkspace] };
        let front: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*workspace?, frontmostApplication] };
        let process: c_int = unsafe { msg_send![&*front?, processIdentifier] };
        u32::try_from(process).ok()
    })
}

fn path_of(process: u32) -> Option<String> {
    let mut path = [0 as c_char; PATH_BYTES];
    let written = unsafe {
        proc_pidpath(
            c_int::try_from(process).ok()?,
            path.as_mut_ptr().cast(),
            PATH_BYTES as u32,
        )
    };
    let written = usize::try_from(written)
        .ok()
        .filter(|written| *written > 0)?;
    let bytes: Vec<u8> = path[..written].iter().map(|byte| *byte as u8).collect();
    let path = String::from_utf8_lossy(&bytes).into_owned();
    Some(match path.find(".app/") {
        Some(end) => path[..end + 4].to_owned(),
        None => path,
    })
}

struct Held(*const c_void);

impl Drop for Held {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn attribute(element: &Held, name: &str) -> Option<Held> {
    let name = NSString::from_str(name);
    let mut value = ptr::null();
    let error = unsafe {
        AXUIElementCopyAttributeValue(element.0, Retained::as_ptr(&name).cast(), &mut value)
    };
    (error == 0 && !value.is_null()).then_some(Held(value))
}

fn text_of(value: &Held) -> Option<String> {
    if unsafe { CFGetTypeID(value.0) != CFStringGetTypeID() } {
        return None;
    }
    let text = unsafe { &*value.0.cast::<NSString>() };
    Some(text.to_string())
}

fn read_focused() -> Accessible {
    if unsafe { AXIsProcessTrusted() } == 0 {
        return Accessible::Missing;
    }
    let system = unsafe { AXUIElementCreateSystemWide() };
    if system.is_null() {
        return Accessible::Missing;
    }
    let system = Held(system);
    unsafe { AXUIElementSetMessagingTimeout(system.0, AX_TIMEOUT) };
    let Some(focused) = attribute(&system, "AXFocusedUIElement") else {
        return Accessible::Missing;
    };
    let subrole = attribute(&focused, "AXSubrole").and_then(|value| text_of(&value));
    if subrole.as_deref() == Some("AXSecureTextField") {
        return Accessible::Protected;
    }
    attribute(&focused, "AXSelectedText")
        .and_then(|value| text_of(&value))
        .filter(|text| !text.trim().is_empty())
        .map_or(Accessible::Missing, Accessible::Text)
}

#[derive(Clone, Debug)]
pub struct Board {
    name: Option<String>,
}

impl Board {
    pub fn general() -> Self {
        Self { name: None }
    }

    fn open(&self) -> Option<Retained<NSPasteboard>> {
        match &self.name {
            Some(name) => Some(NSPasteboard::pasteboardWithName(&NSString::from_str(name))),
            None => unsafe { msg_send![AnyClass::get(c"NSPasteboard")?, generalPasteboard] },
        }
    }

    fn on<T>(&self, work: impl FnOnce(&NSPasteboard) -> T) -> Option<T> {
        autoreleasepool(|_| self.open().map(|board| work(&board)))
    }

    fn kinds(&self) -> Option<Vec<String>> {
        self.on(|board| {
            board
                .types()
                .map(|kinds| kinds.iter().map(|kind| kind.to_string()).collect())
                .unwrap_or_default()
        })
    }

    pub fn is_empty(&self) -> bool {
        self.kinds().is_some_and(|kinds| kinds.is_empty())
    }

    fn is_private(&self) -> bool {
        self.kinds()
            .is_none_or(|kinds| kinds.iter().any(|kind| is_private_type(kind)))
    }

    fn version(&self) -> Option<u32> {
        let count = self.on(|board| board.changeCount())?;
        let is_filled = u32::from(!self.is_empty());
        u32::try_from(count)
            .ok()?
            .checked_mul(2)?
            .checked_add(is_filled)
    }

    fn text(&self) -> Option<String> {
        self.on(|board| {
            items_of(board).iter().find_map(|item| {
                let kind = NSString::from_str(TEXT_TYPE);
                let text: Option<Retained<NSString>> =
                    unsafe { msg_send![&**item, stringForType: &*kind] };
                text.map(|text| text.to_string())
            })
        })
        .flatten()
    }

    pub fn save(&self, is_late: impl FnMut() -> bool) -> Option<Items> {
        self.on(|board| {
            let items = items_of(board);
            let kinds: Vec<Vec<String>> = items.iter().map(|item| kinds_of(item)).collect();
            collect(&kinds, |item, kind| data_of(&items[item], kind), is_late)
        })
        .flatten()
    }

    pub fn restore(&self, saved: &Items) -> bool {
        let write = || self.on(|board| put(board, saved)).unwrap_or(false);
        write_until_kept(write, || self.version(), || thread::sleep(WRITE_PAUSE))
    }
}

fn items_of(board: &NSPasteboard) -> Vec<Retained<AnyObject>> {
    let items: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![board, pasteboardItems] };
    items
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn kinds_of(item: &AnyObject) -> Vec<String> {
    let kinds: Option<Retained<NSArray<NSString>>> = unsafe { msg_send![item, types] };
    kinds
        .map(|kinds| kinds.iter().map(|kind| kind.to_string()).collect())
        .unwrap_or_default()
}

fn data_of(item: &AnyObject, kind: &str) -> Option<Vec<u8>> {
    let kind = NSString::from_str(kind);
    let data: Option<Retained<NSData>> = unsafe { msg_send![item, dataForType: &*kind] };
    data.map(|data| data.to_vec())
}

fn item_with(entries: &[(String, Vec<u8>)]) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSPasteboardItem")?;
    let item: Retained<AnyObject> = unsafe { msg_send![class, new] };
    for (kind, data) in entries {
        let data = NSData::with_bytes(data);
        let kind = NSString::from_str(kind);
        let _: bool = unsafe { msg_send![&*item, setData: &*data, forType: &*kind] };
    }
    Some(item)
}

fn put(board: &NSPasteboard, saved: &Items) -> bool {
    let objects = saved.iter().map(|entries| item_with(entries));
    let Some(objects) = objects.collect::<Option<Vec<_>>>() else {
        return false;
    };
    if saved
        .iter()
        .flatten()
        .any(|(kind, _)| is_private_type(kind))
    {
        board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
    } else {
        board.clearContents();
    }
    objects.is_empty()
        || unsafe { msg_send![board, writeObjects: &*NSArray::from_retained_slice(&objects)] }
}

pub struct SystemClipboard {
    board: Board,
    hush: Hush,
}

impl SystemClipboard {
    fn take(&mut self, is_late: impl FnMut() -> bool) -> Option<Before<Items>> {
        let version = self.board.version()?;
        let private = self.board.is_private();
        let saved = self.board.save(is_late)?;
        Some(Before {
            original: self.text(),
            private,
            saved: Some(saved),
            version: Some(version),
        })
    }
}

impl ClipboardPort for SystemClipboard {
    type Saved = Items;

    fn before(&mut self) -> Before<Items> {
        let started = Instant::now();
        for _ in 0..TAKE_ATTEMPTS {
            let Some(taken) = self.take(|| started.elapsed() > READ_BUDGET) else {
                break;
            };
            if taken.version == self.board.version() {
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

    fn snapshot(&mut self) -> Option<Items> {
        self.before().saved
    }

    fn text(&mut self) -> Option<String> {
        self.board.text().filter(|text| !text.trim().is_empty())
    }

    fn put_back(&mut self, saved: &Items) -> Result<(), String> {
        (self.hush)(CAPTURE_HUSH);
        self.board
            .restore(saved)
            .then_some(())
            .ok_or_else(|| "the pasteboard did not take its old contents back".to_owned())
    }

    fn version(&mut self) -> Option<u32> {
        self.board.version()
    }

    fn is_private(&mut self) -> bool {
        self.board.is_private()
    }

    fn source(&mut self) -> Source {
        if self.board.is_empty() {
            Source::Cleared
        } else {
            Source::Unknown
        }
    }

    fn keep_out_of_history(&mut self) {
        (self.hush)(CAPTURE_HUSH);
    }

    fn keep_late_copy_out_of_history(&mut self) {
        (self.hush)(LATE_COPY_HUSH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasteboard_of_its_own_is_saved_and_put_back_whole() {
        let name = autoreleasepool(|_| NSPasteboard::pasteboardWithUniqueName().name().to_string());
        let board = Board { name: Some(name) };
        let contents: Items = vec![
            vec![
                (TEXT_TYPE.into(), b"a.txt".to_vec()),
                ("public.html".into(), b"<b>".to_vec()),
            ],
            vec![(TEXT_TYPE.into(), b"b.txt".to_vec())],
        ];
        assert!(board.restore(&contents));
        let saved = board.save(|| false);
        assert!(board.restore(&Items::new()) && board.is_empty());
        let released = board.on(|board| {
            let _: () = unsafe { msg_send![board, releaseGlobally] };
        });
        assert!(released.is_some());
        assert_eq!(saved.map(|saved| saved.len()), Some(contents.len()));
    }
}
