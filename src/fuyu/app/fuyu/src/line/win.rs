use std::{
    fs::{File, OpenOptions},
    io::{Error, Result},
    os::windows::{fs::OpenOptionsExt, io::{AsRawHandle, FromRawHandle}},
};

use windows::{
    Win32::{
        Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED, HANDLE},
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION},
        System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT},
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    },
    core::{HRESULT, HSTRING},
};

use crate::places::Places;

const ROOM: u32 = 64 * 1024;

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
