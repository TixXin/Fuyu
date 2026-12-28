use std::{
    ffi::OsString,
    mem::ManuallyDrop,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{E_OUTOFMEMORY, HGLOBAL, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{
            Com::{
                DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::{CF_HDROP, DROPEFFECT_COPY, IDropSource},
            Threading::GetCurrentProcessId,
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, GetCapture, VK_LBUTTON, VK_RBUTTON},
            Shell::{
                DROPFILES, DefSubclassProc, RemoveWindowSubclass, SHCreateDataObject, SHDoDragDrop,
                SetWindowSubclass,
            },
            WindowsAndMessaging::{
                GA_ROOT, GetAncestor, GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId,
                PostMessageW, SM_SWAPBUTTON, WM_APP, WM_NCDESTROY, WindowFromPoint,
            },
        },
    },
    core::Owned,
};

use super::Done;

const CARRY: u32 = WM_APP + 0x0D47;

struct Job {
    files: Vec<PathBuf>,
    done: Done,
}

fn handle(window: &impl HasWindowHandle) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(HWND(handle.hwnd.get() as *mut _))
}

fn held() -> bool {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let primary = if swapped { VK_RBUTTON } else { VK_LBUTTON };
    unsafe { GetAsyncKeyState(i32::from(primary.0)) < 0 }
}

fn under_pointer() -> Option<HWND> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    let window = unsafe { WindowFromPoint(at) };
    (!window.is_invalid()).then_some(window)
}

fn over_own_window() -> bool {
    under_pointer().is_some_and(|window| {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        process == unsafe { GetCurrentProcessId() }
    })
}

pub fn is_held_over(window: &impl HasWindowHandle) -> bool {
    let Some(window) = handle(window) else {
        return false;
    };
    held()
        && (unsafe { GetCapture() } == window
            || under_pointer().is_some_and(|under| unsafe { GetAncestor(under, GA_ROOT) } == window))
}

pub fn start(window: &impl HasWindowHandle, files: Vec<PathBuf>, done: Done) -> bool {
    let Some(window) = handle(window) else {
        return false;
    };
    if files.is_empty() || !held() {
        return false;
    }
    let id = Box::into_raw(Box::new(Job { files, done })) as usize;
    if !unsafe { SetWindowSubclass(window, Some(carry), id, 0) }.as_bool() {
        drop(unsafe { Box::from_raw(id as *mut Job) });
        return false;
    }
    if unsafe { PostMessageW(Some(window), CARRY, WPARAM(id), LPARAM(0)) }.is_err() {
        drop(unsafe { take(window, id) });
        return false;
    }
    true
}

unsafe fn take(window: HWND, id: usize) -> Box<Job> {
    unsafe {
        let _ = RemoveWindowSubclass(window, Some(carry), id);
        Box::from_raw(id as *mut Job)
    }
}

unsafe extern "system" fn carry(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if message == CARRY && wparam.0 == id {
        let job = unsafe { take(window, id) };
        let taken = deliver(window, &job.files).unwrap_or(false);
        (job.done)(taken);
        return LRESULT(0);
    }
    if message == WM_NCDESTROY {
        drop(unsafe { take(window, id) });
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

fn deliver(window: HWND, files: &[PathBuf]) -> windows::core::Result<bool> {
    if !held() {
        return Ok(false);
    }
    let names = names(files)?;
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: *names },
        pUnkForRelease: ManuallyDrop::new(None),
    };
    unsafe {
        let data: IDataObject = SHCreateDataObject(None, None, None::<&IDataObject>)?;
        data.SetData(&format, &medium, true)?;
        std::mem::forget(names);
        let effect = SHDoDragDrop(Some(window), &data, None::<&IDropSource>, DROPEFFECT_COPY)?;
        Ok(effect.0 & DROPEFFECT_COPY.0 != 0 && !over_own_window())
    }
}

fn shell_path(path: &Path) -> OsString {
    let text = path.as_os_str().to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}").into();
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => rest.into(),
        None => path.as_os_str().to_owned(),
    }
}

fn names(files: &[PathBuf]) -> windows::core::Result<Owned<HGLOBAL>> {
    let mut wide = Vec::<u16>::new();
    for file in files {
        wide.extend(shell_path(file).encode_wide());
        wide.push(0);
    }
    wide.push(0);
    let header = size_of::<DROPFILES>();
    unsafe {
        let global = Owned::new(GlobalAlloc(GMEM_MOVEABLE, header + size_of_val(wide.as_slice()))?);
        let start = GlobalLock(*global);
        if start.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        start.cast::<DROPFILES>().write(DROPFILES {
            pFiles: header as u32,
            pt: POINT::default(),
            fNC: false.into(),
            fWide: true.into(),
        });
        std::ptr::copy_nonoverlapping(
            wide.as_ptr(),
            start.cast::<u8>().add(header).cast::<u16>(),
            wide.len(),
        );
        let _ = GlobalUnlock(*global);
        Ok(global)
    }
}
