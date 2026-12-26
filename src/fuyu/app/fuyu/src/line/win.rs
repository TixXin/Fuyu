use std::{
    fs::{File, OpenOptions},
    io::{Error, Result},
    os::windows::{fs::OpenOptionsExt, io::{AsRawHandle, FromRawHandle, OwnedHandle}},
    sync::{Arc, mpsc},
};

use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_CLASS_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION},
        System::DataExchange::COPYDATASTRUCT,
        System::LibraryLoader::GetModuleHandleW,
        System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT},
        System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
        UI::WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, MSG, RegisterClassW,
            SetWindowLongPtrW, WM_CLOSE, WM_COPYDATA, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR},
};

use super::{Handed, asks_of_the_old};
use crate::{places::Places, start::Asks};

const ROOM: u32 = 64 * 1024;
const OLD_SPEAKS: usize = 1542;

pub type OldName = String;

pub fn old_name(identity: &str) -> OldName {
    identity.to_owned()
}

pub fn is_free(name: &str) -> Result<bool> {
    let mutex = HSTRING::from(format!("{name}-sim"));
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &mutex) } {
        Ok(handle) => {
            drop(unsafe { OwnedHandle::from_raw_handle(handle.0) });
            Ok(false)
        }
        Err(error) if error.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => Ok(true),
        Err(error) => Err(error.into()),
    }
}

fn claim(name: &str) -> Result<Option<OwnedHandle>> {
    let mutex = HSTRING::from(format!("{name}-sim"));
    let (made, said) = unsafe { (CreateMutexW(None, false, &mutex), GetLastError()) };
    let made = unsafe { OwnedHandle::from_raw_handle(made?.0) };
    Ok((said != ERROR_ALREADY_EXISTS).then_some(made))
}

fn window_of(name: &str) -> (HSTRING, HSTRING) {
    (HSTRING::from(format!("{name}-sic")), HSTRING::from(format!("{name}-siw")))
}

fn asks_in(said: &[u8]) -> Option<Asks> {
    let said = String::from_utf8_lossy(said);
    let (from, words) = said.split('\0').next()?.split_once('|')?;
    asks_of_the_old(from, words.split('|'))
}

unsafe extern "system" fn hear_one(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_CLOSE => LRESULT(0),
        WM_COPYDATA => {
            let handed = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Handed).as_ref() };
            let said = unsafe { (l.0 as *const COPYDATASTRUCT).as_ref() };
            if let (Some(handed), Some(said)) = (handed, said)
                && said.dwData == OLD_SPEAKS
                && !said.lpData.is_null()
                && u64::from(said.cbData) <= super::LONGEST
                && let Some(asks) = asks_in(unsafe { std::slice::from_raw_parts(said.lpData.cast::<u8>(), said.cbData as usize) })
            {
                handed(asks);
            }
            LRESULT(1)
        }
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

fn open_window(name: &str, handed: &Handed) -> Result<Option<OwnedHandle>> {
    let (class, title) = window_of(name);
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let registered = RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear_one), hInstance: instance.into(), lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() });
        if registered == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::last_os_error());
        }
        let window = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, &class, &title, WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        let address = std::ptr::from_ref(handed) as isize;
        SetWindowLongPtrW(window, GWLP_USERDATA, address);
        if GetWindowLongPtrW(window, GWLP_USERDATA) != address {
            return Err(Error::other("the old window could not be initialized"));
        }
    }
    claim(name)
}

pub fn listen(name: &str, handed: &Handed) -> Result<bool> {
    if !is_free(name)? {
        return Ok(false);
    }
    let (ready, hear) = mpsc::channel();
    let (name, handed) = (name.to_owned(), Arc::clone(handed));
    std::thread::Builder::new().name("old-door".into()).spawn(move || {
        let _mutex = match open_window(&name, &handed) {
            Ok(Some(mutex)) => mutex,
            other => return drop(ready.send(other.map(|_| false))),
        };
        if ready.send(Ok(true)).is_err() {
            return;
        }
        let mut message = MSG::default();
        unsafe {
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
        }
        log::error!("the old window stopped answering: {}", Error::last_os_error());
    })?;
    hear.recv().map_err(Error::other)?
}

#[cfg(test)]
#[path = "win/old_tests.rs"]
mod old_tests;

pub struct Door {
    name: HSTRING,
    next: Option<File>,
}

fn name(places: &Places) -> String {
    format!(r"\\.\pipe\{}", places.door())
}

fn pipe(name: &HSTRING, first: bool) -> Result<File> {
    let access = if first { PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_INBOUND };
    let kind = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    let made = unsafe { CreateNamedPipeW(name, access, kind, PIPE_UNLIMITED_INSTANCES, 0, ROOM, 0, None) };
    if made.is_invalid() {
        return Err(Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_handle(made.0) })
}

impl Door {
    pub fn open(places: &Places) -> Result<Self> {
        let name = HSTRING::from(name(places));
        let next = pipe(&name, true)?;
        Ok(Self { name, next: Some(next) })
    }

    pub fn next(&mut self) -> Result<File> {
        let here = match self.next.take() {
            Some(here) => here,
            None => pipe(&self.name, false)?,
        };
        if let Err(error) = unsafe { ConnectNamedPipe(HANDLE(here.as_raw_handle()), None) } {
            let came = [ERROR_PIPE_CONNECTED, ERROR_NO_DATA].map(|code| HRESULT::from_win32(code.0));
            if !came.contains(&error.code()) {
                return Err(error.into());
            }
        }
        self.next = pipe(&self.name, false).ok();
        Ok(here)
    }
}

pub fn call(places: &Places) -> Result<File> {
    let line = OpenOptions::new().write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name(places))?;
    drop(unsafe { AllowSetForegroundWindow(ASFW_ANY) });
    Ok(line)
}
