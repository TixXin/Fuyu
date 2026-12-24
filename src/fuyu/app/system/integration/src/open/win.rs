use std::thread;

use app_system_base::{Error, Result, os_error};
use windows::{
    Win32::{
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, PCWSTR},
};

use super::Target;

pub fn launch(target: &Target) -> Result<()> {
    let what = match target {
        Target::Address(address) => HSTRING::from(address.as_str()),
        Target::File(path) => HSTRING::from(path.as_os_str()),
    };
    let worker = thread::Builder::new()
        .name("fuyu-open".into())
        .spawn(move || execute(&what))
        .map_err(|error| Error::failed(error.to_string()))?;
    worker
        .join()
        .map_err(|_| Error::failed("opening stopped unexpectedly"))?
}

fn execute(what: &HSTRING) -> Result<()> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(what.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let done = unsafe { ShellExecuteExW(&mut info) };
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    done.map_err(os_error)
}
