use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_input::clipboard::Program;
use objc2::{
    ClassType, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions};
use objc2_foundation::{NSArray, NSData, NSString};

use super::{
    board::{Access, Changed, Dialect, Items, Pasteboard, Session},
    content::{MAC_FILE, MAC_TIFF},
    marks,
};

const POLL: Duration = Duration::from_millis(400);
const SOURCE: &str = "org.nspasteboard.source";
const PNG_FILE_TYPE: usize = 4;

#[derive(Default)]
pub struct System {
    one_at_a_time: Arc<Mutex<()>>,
}

struct MacSession {
    board: Retained<NSPasteboard>,
    items: Vec<Retained<AnyObject>>,
}

fn general() -> Option<Retained<NSPasteboard>> {
    unsafe { msg_send![NSPasteboard::class(), generalPasteboard] }
}

fn change_count(gate: &Mutex<()>) -> u64 {
    let _one: MutexGuard<'_, ()> = gate.lock().unwrap_or_else(PoisonError::into_inner);
    autoreleasepool(|_| general().map_or(0, |board| board.changeCount() as u64))
}

fn text_of(string: Option<Retained<NSString>>) -> Option<String> {
    string
        .map(|string| string.to_string())
        .filter(|text| !text.is_empty())
}

fn data_of(item: &AnyObject, kind: &str) -> Option<Vec<u8>> {
    let data: Option<Retained<NSData>> =
        unsafe { msg_send![item, dataForType: &*NSString::from_str(kind)] };
    data.map(|data| data.to_vec())
}

fn resolved(url: Vec<u8>) -> Option<Vec<u8>> {
    let class = AnyClass::get(c"NSURL")?;
    let text = NSString::from_str(std::str::from_utf8(&url).ok()?);
    let parsed: Option<Retained<AnyObject>> = unsafe { msg_send![class, URLWithString: &*text] };
    let file: Option<Retained<AnyObject>> = unsafe { msg_send![&*parsed?, filePathURL] };
    let whole: Option<Retained<NSString>> = unsafe { msg_send![&*file?, absoluteString] };
    Some(whole?.to_string().into_bytes())
}

fn front_program() -> Option<Program> {
    let class = AnyClass::get(c"NSWorkspace")?;
    let workspace: Option<Retained<AnyObject>> = unsafe { msg_send![class, sharedWorkspace] };
    let app: Option<Retained<AnyObject>> = unsafe { msg_send![&*workspace?, frontmostApplication] };
    let app = app?;
    let id: Option<Retained<NSString>> = unsafe { msg_send![&*app, bundleIdentifier] };
    let url: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, bundleURL] };
    let path: Option<Retained<NSString>> = url.and_then(|url| unsafe { msg_send![&*url, path] });
    Some(Program {
        name: text_of(id)?,
        path: text_of(path).unwrap_or_default(),
        guessed: true,
    })
}

fn item_with(entries: &[(String, Vec<u8>)]) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSPasteboardItem")?;
    let item: Retained<AnyObject> = unsafe { msg_send![class, new] };
    for (kind, data) in entries {
        let set: bool = unsafe {
            msg_send![&*item, setData: &*NSData::with_bytes(data), forType: &*NSString::from_str(kind)]
        };
        if !set {
            return None;
        }
    }
    Some(item)
}

impl Session for MacSession {
    fn version(&self) -> u64 {
        self.board.changeCount() as u64
    }

    fn kinds(&self) -> Vec<Vec<String>> {
        self.items
            .iter()
            .map(|item| {
                let kinds: Option<Retained<NSArray<NSString>>> =
                    unsafe { msg_send![&**item, types] };
                kinds
                    .map(|kinds| kinds.iter().map(|kind| kind.to_string()).collect())
                    .unwrap_or_default()
            })
            .collect()
    }

    fn data(&mut self, item: usize, kind: &str) -> Option<Vec<u8>> {
        let data = data_of(self.items.get(item)?, kind)?;
        if kind == MAC_FILE {
            return Some(resolved(data.clone()).unwrap_or(data));
        }
        Some(data)
    }

    fn program(&self) -> Option<Program> {
        let source = text_of(self.board.stringForType(&NSString::from_str(SOURCE)));
        match source {
            Some(name) => Some(Program {
                name,
                path: String::new(),
                guessed: false,
            }),
            None => front_program(),
        }
    }

    fn converted_png(&mut self, item: usize) -> Option<Vec<u8>> {
        let tiff = data_of(self.items.get(item)?, MAC_TIFF)?;
        let class = AnyClass::get(c"NSBitmapImageRep")?;
        let empty = AnyClass::get(c"NSDictionary")?;
        let image: Option<Retained<AnyObject>> =
            unsafe { msg_send![class, imageRepWithData: &*NSData::with_bytes(&tiff)] };
        let properties: Retained<AnyObject> = unsafe { msg_send![empty, dictionary] };
        let png: Option<Retained<NSData>> = unsafe {
            msg_send![&*image?, representationUsingType: PNG_FILE_TYPE, properties: &*properties]
        };
        png.map(|png| png.to_vec())
    }

    fn replace(&mut self, items: &Items) -> Result<()> {
        let objects = items
            .iter()
            .map(|entries| item_with(entries))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Error::failed("the pasteboard items could not be made"))?;
        let private = items
            .iter()
            .flatten()
            .any(|(kind, _)| marks::is_mark(Dialect::Mac, kind));
        if private {
            self.board
                .prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        } else {
            self.board.clearContents();
        }
        if objects.is_empty() {
            return Ok(());
        }
        let objects = NSArray::from_retained_slice(&objects);
        let written: bool = unsafe { msg_send![&*self.board, writeObjects: &*objects] };
        if !written {
            self.board.clearContents();
            return Err(Error::failed("the pasteboard refused the content"));
        }
        Ok(())
    }
}

impl Pasteboard for System {
    fn dialect(&self) -> Dialect {
        Dialect::Mac
    }

    fn version(&self) -> u64 {
        change_count(&self.one_at_a_time)
    }

    fn with_open(&self, _access: Access, work: &mut dyn FnMut(&mut dyn Session)) -> Result<()> {
        let _one = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        autoreleasepool(|_| {
            let board = general().ok_or_else(|| Error::failed("there is no pasteboard"))?;
            let items: Option<Retained<NSArray<AnyObject>>> =
                unsafe { msg_send![&*board, pasteboardItems] };
            let items = items
                .map(|items| items.iter().collect())
                .unwrap_or_default();
            work(&mut MacSession { board, items });
            Ok(())
        })
    }

    fn watch(&self, changed: Changed) -> Result<Subscription> {
        let gate = Arc::clone(&self.one_at_a_time);
        let (stop, stopped) = mpsc::channel::<()>();
        let mut seen = change_count(&gate);
        thread::Builder::new()
            .name("fuyu-pasteboard".into())
            .spawn(move || {
                while stopped.recv_timeout(POLL) == Err(mpsc::RecvTimeoutError::Timeout) {
                    let count = change_count(&gate);
                    if count != seen {
                        seen = count;
                        changed();
                    }
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(Subscription::new(move || drop(stop)))
    }
}
