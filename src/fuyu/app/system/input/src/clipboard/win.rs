use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use app_system_base::{
    Error, OsResultExt, Result,
    path::to_slash,
    subscription::Subscription,
    window::{Messages, Window},
};
use fuyu_system_input::clipboard::Program;
use windows::{
    Win32::{
        Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, WPARAM},
        Storage::FileSystem::GetDriveTypeW,
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, EnumClipboardFormats,
                GetClipboardData, GetClipboardFormatNameW, GetClipboardOwner,
                GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
                RemoveClipboardFormatListener, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
            WM_CLIPBOARDUPDATE, WM_NULL,
        },
    },
    core::{HSTRING, PWSTR},
};

use super::{
    board::{Access, Changed, Dialect, Items, Pasteboard, Session},
    payload::is_unc,
};

const DRIVE_REMOTE: u32 = 4;

const OPEN_ATTEMPTS: usize = 10;
const OPEN_PAUSE: Duration = Duration::from_millis(10);
const OWNER_PATIENCE_MS: u32 = 400;
const MAX_BYTES: usize = 256 << 20;
const FIRST_REGISTERED: u32 = 0xC000;
const STANDARD: [(u32, &str); 22] = [
    (1, "CF_TEXT"),
    (2, "CF_BITMAP"),
    (3, "CF_METAFILEPICT"),
    (4, "CF_SYLK"),
    (5, "CF_DIF"),
    (6, "CF_TIFF"),
    (7, "CF_OEMTEXT"),
    (8, "CF_DIB"),
    (9, "CF_PALETTE"),
    (10, "CF_PENDATA"),
    (11, "CF_RIFF"),
    (12, "CF_WAVE"),
    (13, "CF_UNICODETEXT"),
    (14, "CF_ENHMETAFILE"),
    (15, "CF_HDROP"),
    (16, "CF_LOCALE"),
    (17, "CF_DIBV5"),
    (0x80, "CF_OWNERDISPLAY"),
    (0x81, "CF_DSPTEXT"),
    (0x82, "CF_DSPBITMAP"),
    (0x83, "CF_DSPMETAFILEPICT"),
    (0x8E, "CF_DSPENHMETAFILE"),
];
const NOT_MEMORY: [u32; 8] = [2, 3, 9, 14, 0x80, 0x82, 0x83, 0x8E];
const GDI_OR_PRIVATE: std::ops::RangeInclusive<u32> = 0x200..=0x3FF;

#[derive(Default)]
pub struct System {
    messages: Messages,
    one_at_a_time: Mutex<()>,
}

struct Open;

impl Open {
    fn new(window: Option<HWND>) -> Result<Self> {
        let mut attempt = 1;
        loop {
            match unsafe { OpenClipboard(window) } {
                Ok(()) => return Ok(Self),
                Err(_) if attempt >= OPEN_ATTEMPTS => {
                    return Err(Error::busy("the clipboard is in use by another program"));
                }
                Err(_) => thread::sleep(OPEN_PAUSE),
            }
            attempt += 1;
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

struct WinSession {
    can_write: bool,
    answers: Option<bool>,
}

fn id_of(kind: &str) -> u32 {
    if let Some((id, _)) = STANDARD.iter().find(|(_, name)| *name == kind) {
        return *id;
    }
    if let Some(id) = kind
        .strip_prefix('#')
        .and_then(|number| number.parse().ok())
    {
        return id;
    }
    unsafe { RegisterClipboardFormatW(&HSTRING::from(kind)) }
}

fn name_of(id: u32) -> String {
    if let Some((_, name)) = STANDARD.iter().find(|(known, _)| *known == id) {
        return (*name).to_owned();
    }
    if id >= FIRST_REGISTERED {
        let mut buffer = [0u16; 256];
        let length = unsafe { GetClipboardFormatNameW(id, &mut buffer) };
        if length > 0 {
            return String::from_utf16_lossy(&buffer[..length as usize]);
        }
    }
    format!("#{id}")
}

fn owner_window() -> Option<HWND> {
    unsafe { GetClipboardOwner() }
        .ok()
        .filter(|window| !window.is_invalid())
}

fn answers(window: HWND) -> bool {
    let answered = unsafe {
        SendMessageTimeoutW(
            window,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            OWNER_PATIENCE_MS,
            None,
        )
    };
    answered.0 != 0
}

fn program_path(window: HWND) -> Option<String> {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    if process == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let asked = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    let _ = unsafe { CloseHandle(handle) };
    asked.ok()?;
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    Some(to_slash(std::path::Path::new(&path)))
}

fn bytes_of(handle: HANDLE) -> Option<Vec<u8>> {
    let global = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(global) };
    if size == 0 || size > MAX_BYTES {
        return None;
    }
    let pointer = unsafe { GlobalLock(global) };
    if pointer.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), size) }.to_vec();
    let _ = unsafe { GlobalUnlock(global) };
    Some(bytes)
}

fn put(id: u32, bytes: &[u8]) -> Result<()> {
    let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }.os()?;
    let pointer = unsafe { GlobalLock(global) };
    let set = if pointer.is_null() {
        Err(Error::failed("no memory for the clipboard"))
    } else {
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(global);
            SetClipboardData(id, Some(HANDLE(global.0))).os().map(drop)
        }
    };
    if set.is_err() {
        let _ = unsafe { GlobalFree(Some(global)) };
    }
    set
}

impl Session for WinSession {
    fn version(&self) -> u64 {
        u64::from(unsafe { GetClipboardSequenceNumber() })
    }

    fn kinds(&self) -> Vec<Vec<String>> {
        let mut names = Vec::new();
        let mut id = 0;
        loop {
            id = unsafe { EnumClipboardFormats(id) };
            if id == 0 {
                break;
            }
            names.push(name_of(id));
        }
        vec![names]
    }

    fn data(&mut self, _item: usize, kind: &str) -> Option<Vec<u8>> {
        let id = id_of(kind);
        if id == 0 || NOT_MEMORY.contains(&id) || GDI_OR_PRIVATE.contains(&id) {
            return None;
        }
        if !*self
            .answers
            .get_or_insert_with(|| owner_window().is_none_or(answers))
        {
            return None;
        }
        bytes_of(unsafe { GetClipboardData(id) }.ok()?)
    }

    fn program(&self) -> Option<Program> {
        let owner = owner_window().and_then(program_path);
        let guessed = owner.is_none();
        let path = owner.or_else(|| {
            let front = unsafe { GetForegroundWindow() };
            (!front.is_invalid()).then(|| program_path(front)).flatten()
        })?;
        let name = path.rsplit('/').next().unwrap_or_default().to_owned();
        Some(Program {
            name,
            path,
            guessed,
        })
    }

    fn replace(&mut self, items: &Items) -> Result<()> {
        if !self.can_write {
            return Err(Error::failed("the clipboard was opened for reading"));
        }
        unsafe { EmptyClipboard() }.os()?;
        let mut outcome = Ok(());
        for (kind, bytes) in items.iter().flatten() {
            let id = id_of(kind);
            if id != 0
                && let Err(error) = put(id, bytes)
            {
                outcome = Err(error);
            }
        }
        outcome
    }
}

impl Pasteboard for System {
    fn dialect(&self) -> Dialect {
        Dialect::Windows
    }

    fn version(&self) -> u64 {
        u64::from(unsafe { GetClipboardSequenceNumber() })
    }

    fn is_network(&self, path: &str) -> bool {
        let local = path.strip_prefix("//?/").unwrap_or(path);
        if local.as_bytes().get(1) != Some(&b':') {
            return is_unc(path);
        }
        let root = HSTRING::from(format!("{}:\\", &local[..1]));
        unsafe { GetDriveTypeW(&root) == DRIVE_REMOTE }
    }

    fn with_open(&self, access: Access, work: &mut dyn FnMut(&mut dyn Session)) -> Result<()> {
        let _one = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let can_write = access == Access::Write;
        let window = can_write.then(|| self.messages.open()).transpose()?;
        let _open = Open::new(window.as_ref().map(Window::handle))?;
        work(&mut WinSession {
            can_write,
            answers: None,
        });
        Ok(())
    }

    fn watch(&self, changed: Changed) -> Result<Subscription> {
        let window = self.messages.open()?;
        let heard = window.listen(WM_CLIPBOARDUPDATE, move |_| {
            changed();
            None
        });
        window.run(|window| unsafe { AddClipboardFormatListener(window) }.os())??;
        Ok(Subscription::new(move || {
            let _ = window.run(|window| unsafe { RemoveClipboardFormatListener(window) }.is_ok());
            drop(heard);
            drop(window);
        }))
    }
}
