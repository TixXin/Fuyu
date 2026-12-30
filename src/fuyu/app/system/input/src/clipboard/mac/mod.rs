use std::{
    ffi::CString,
    path::Path,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use app_system_base::{Error, Result, apps, front, subscription::Subscription};
use fuyu_system_input::clipboard::Program;
use objc2::{
    ClassType, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions, NSRunningApplication};
use objc2_foundation::{NSArray, NSData, NSString};

use crate::selection::mac::{GatePass, PasteboardGate, general_gate, with_general_gate};

use super::{
    board::{Access, Changed, Dialect, Items, Pasteboard, Session},
    content::{MAC_FILE, MAC_TIFF},
    marks,
    payload::is_unc,
};

const POLL: Duration = Duration::from_millis(400);
const OPEN_WAIT: Duration = Duration::from_secs(1);
const GLANCE_WAIT: Duration = Duration::from_millis(250);
const PASTE_WAIT: Duration = Duration::from_millis(100);
const SOURCE: &str = "org.nspasteboard.source";
const PNG_FILE_TYPE: usize = 4;
const MAX_PIXEL_BYTES: u64 = 256 << 20;

#[derive(Clone)]
pub struct System {
    name: Option<String>,
    gate: Option<Arc<PasteboardGate>>,
    poll: Duration,
}

impl Default for System {
    fn default() -> Self {
        Self {
            name: None,
            gate: None,
            poll: POLL,
        }
    }
}

impl System {
    #[cfg(test)]
    pub(crate) fn for_unique(name: String, gate: Arc<PasteboardGate>) -> Self {
        Self {
            name: Some(name),
            gate: Some(gate),
            poll: Duration::from_millis(20),
        }
    }

    fn with_gate<T>(&self, limit: Duration, work: impl FnOnce() -> T) -> Option<T> {
        with_board_gate(self.gate.as_ref(), limit, work)
    }
}

fn with_board_gate<T>(
    gate: Option<&Arc<PasteboardGate>>,
    limit: Duration,
    work: impl FnOnce() -> T,
) -> Option<T> {
    match gate {
        Some(gate) => gate.run(limit, work),
        None => with_general_gate(limit, work),
    }
}

pub struct Turn(#[expect(dead_code, reason = "it ends when it is dropped")] GatePass<'static>);

pub fn take_turn() -> Option<Turn> {
    general_gate().enter(PASTE_WAIT).map(Turn)
}

struct MacSession {
    board: Retained<NSPasteboard>,
    items: Vec<Retained<AnyObject>>,
    is_general: bool,
}

fn open_board(name: Option<&str>) -> Option<Retained<NSPasteboard>> {
    match name {
        Some(name) => Some(NSPasteboard::pasteboardWithName(&NSString::from_str(name))),
        None => unsafe { msg_send![NSPasteboard::class(), generalPasteboard] },
    }
}

fn raw_change_count(name: Option<&str>) -> u64 {
    autoreleasepool(|_| {
        open_board(name)
            .and_then(|board| u64::try_from(board.changeCount()).ok())
            .unwrap_or(0)
    })
}

fn board_version(board: &NSPasteboard) -> u64 {
    let count = u64::try_from(board.changeCount()).unwrap_or(0);
    let filled = u64::from(board.types().is_some_and(|kinds| !kinds.is_empty()));
    count.saturating_mul(2).saturating_add(filled)
}

fn try_version_of(name: Option<&str>, gate: Option<&Arc<PasteboardGate>>) -> Option<u64> {
    with_board_gate(gate, GLANCE_WAIT, || {
        autoreleasepool(|_| open_board(name).map_or(0, |board| board_version(&board)))
    })
}

fn version_of(name: Option<&str>, gate: Option<&Arc<PasteboardGate>>) -> u64 {
    try_version_of(name, gate)
        .unwrap_or_else(|| raw_change_count(name).saturating_mul(2).saturating_add(1))
}

fn text_of(string: Option<Retained<NSString>>) -> Option<String> {
    string
        .map(|string| string.to_string())
        .filter(|text| !text.is_empty())
}

fn trimmed_text(string: Option<Retained<NSString>>) -> Option<String> {
    let text = text_of(string)?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn raw_data(item: &AnyObject, kind: &str) -> Option<Retained<NSData>> {
    unsafe { msg_send![item, dataForType: &*NSString::from_str(kind)] }
}

fn data_of(item: &AnyObject, kind: &str) -> Option<Vec<u8>> {
    raw_data(item, kind).map(|data| data.to_vec())
}

fn resolved(url: Vec<u8>) -> Option<Vec<u8>> {
    let end = url.iter().position(|byte| *byte == 0).unwrap_or(url.len());
    let raw = std::str::from_utf8(&url[..end]).ok()?.trim();
    if raw.is_empty() {
        return None;
    }
    let class = AnyClass::get(c"NSURL")?;
    let text = NSString::from_str(raw);
    let parsed: Option<Retained<AnyObject>> = unsafe { msg_send![class, URLWithString: &*text] };
    let file: Option<Retained<AnyObject>> = unsafe { msg_send![&*parsed?, filePathURL] };
    let whole: Option<Retained<NSString>> = unsafe { msg_send![&*file?, absoluteString] };
    Some(whole?.to_string().into_bytes())
}

fn front_program() -> Option<Program> {
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(front::process()?)?;
    let path = apps::path_of(&app).unwrap_or_default();
    let name = text_of(app.bundleIdentifier())
        .or_else(|| text_of(app.localizedName()))
        .or_else(|| {
            path.rsplit('/')
                .next()
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        })?;
    Some(Program::new().with_name(name).with_path(path).with_guessed(true))
}

fn item_with(entries: &[(String, Vec<u8>)]) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSPasteboardItem")?;
    let item: Retained<AnyObject> = unsafe { msg_send![class, new] };
    let mut written = 0usize;
    for (kind, data) in entries {
        let set: bool = unsafe {
            msg_send![&*item, setData: &*NSData::with_bytes(data), forType: &*NSString::from_str(kind)]
        };
        if set {
            written += 1;
        } else if marks::is_mark(Dialect::Mac, kind) {
            return None;
        }
    }
    if !entries.is_empty() && written == 0 {
        return None;
    }
    Some(item)
}

fn is_local_fs_flags(flags: u32) -> bool {
    (flags & libc::MNT_LOCAL as u32) != 0
}

fn is_network_path(path: &str) -> bool {
    if is_unc(path) {
        return true;
    }
    let mut current = Some(Path::new(path));
    while let Some(candidate) = current {
        if let Ok(cpath) = CString::new(candidate.as_os_str().as_encoded_bytes()) {
            let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::statfs(cpath.as_ptr(), &mut stat) } == 0 {
                return !is_local_fs_flags(stat.f_flags);
            }
        }
        current = candidate.parent().filter(|parent| !parent.as_os_str().is_empty());
    }
    false
}

impl Session for MacSession {
    fn version(&self) -> u64 {
        board_version(&self.board)
    }

    fn kinds(&self) -> Vec<Vec<String>> {
        self.items
            .iter()
            .map(|item| {
                let kinds: Option<Retained<NSArray<NSString>>> =
                    unsafe { msg_send![&**item, types] };
                kinds
                    .map(|kinds| {
                        kinds
                            .to_vec()
                            .into_iter()
                            .map(|kind| kind.to_string())
                            .collect()
                    })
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
        let source = trimmed_text(self.board.stringForType(&NSString::from_str(SOURCE)));
        match source {
            Some(name) => Some(Program::new()
                .with_path(apps::path_for_bundle_id(&name).unwrap_or_default())
                .with_name(name)
                .with_guessed(false)),
            None if self.is_general => front_program(),
            None => None,
        }
    }

    fn converted_png(&mut self, item: usize) -> Option<Vec<u8>> {
        let tiff = raw_data(self.items.get(item)?, MAC_TIFF)?;
        let class = AnyClass::get(c"NSBitmapImageRep")?;
        let empty = AnyClass::get(c"NSDictionary")?;
        let image: Option<Retained<AnyObject>> =
            unsafe { msg_send![class, imageRepWithData: &*tiff] };
        let image = image?;
        let wide: isize = unsafe { msg_send![&*image, pixelsWide] };
        let high: isize = unsafe { msg_send![&*image, pixelsHigh] };
        let width = u64::try_from(wide).ok().filter(|&width| width > 0)?;
        let height = u64::try_from(high).ok().filter(|&height| height > 0)?;
        if width.checked_mul(height)?.checked_mul(4)? > MAX_PIXEL_BYTES {
            return None;
        }
        let properties: Retained<AnyObject> = unsafe { msg_send![empty, dictionary] };
        let png: Option<Retained<NSData>> = unsafe {
            msg_send![&*image, representationUsingType: PNG_FILE_TYPE, properties: &*properties]
        };
        png.map(|png| png.to_vec())
    }

    fn replace(&mut self, items: &Items) -> Result<()> {
        let objects = items
            .iter()
            .filter(|entries| !entries.is_empty())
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
        version_of(self.name.as_deref(), self.gate.as_ref())
    }

    fn is_network(&self, path: &str) -> bool {
        is_network_path(path)
    }

    fn with_open(&self, _access: Access, work: &mut dyn FnMut(&mut dyn Session)) -> Result<()> {
        let name = self.name.as_deref();
        let is_general = self.name.is_none();
        self.with_gate(OPEN_WAIT, || {
            autoreleasepool(|_| {
                let board =
                    open_board(name).ok_or_else(|| Error::failed("there is no pasteboard"))?;
                let items: Option<Retained<NSArray<AnyObject>>> =
                    unsafe { msg_send![&*board, pasteboardItems] };
                let items = items.map(|items| items.to_vec()).unwrap_or_default();
                work(&mut MacSession {
                    board,
                    items,
                    is_general,
                });
                Ok(())
            })
        })
        .ok_or_else(|| Error::busy("the pasteboard is in use"))?
    }

    fn watch(&self, changed: Changed) -> Result<Subscription> {
        let name = self.name.clone();
        let gate = self.gate.clone();
        let poll = self.poll;
        let (stop, stopped) = mpsc::channel::<()>();
        let mut seen_version = try_version_of(name.as_deref(), gate.as_ref());
        thread::Builder::new()
            .name("fuyu-pasteboard".into())
            .spawn(move || {
                while stopped.recv_timeout(poll) == Err(mpsc::RecvTimeoutError::Timeout) {
                    let count = raw_change_count(name.as_deref());
                    let needs_check = seen_version
                        .is_none_or(|seen| count != seen / 2 || seen & 1 == 0);
                    if needs_check
                        && let Some(version) = try_version_of(name.as_deref(), gate.as_ref())
                    {
                        let changed_now = seen_version != Some(version);
                        seen_version = Some(version);
                        if changed_now {
                            changed();
                        }
                    }
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(Subscription::new(move || drop(stop)))
    }
}

#[cfg(test)]
pub(crate) struct UniqueBoard {
    name: String,
    gate: Arc<PasteboardGate>,
}

#[cfg(test)]
impl UniqueBoard {
    pub(crate) fn new() -> Self {
        Self {
            name: crate::selection::mac::name_for_a_test(),
            gate: Arc::new(PasteboardGate::new()),
        }
    }

    pub(crate) fn system(&self) -> System {
        System::for_unique(self.name.clone(), Arc::clone(&self.gate))
    }

    pub(crate) fn open(&self) -> Retained<NSPasteboard> {
        NSPasteboard::pasteboardWithName(&NSString::from_str(&self.name))
    }
}

#[cfg(test)]
impl Drop for UniqueBoard {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let board = self.open();
            let _: () = unsafe { msg_send![&*board, releaseGlobally] };
        });
    }
}

#[cfg(test)]
mod tests;
