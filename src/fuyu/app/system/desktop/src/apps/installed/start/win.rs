use app_system_base::{Error, OsResultExt, Result, os_error};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_NOT_FOUND, HANDLE},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Com::{
                CLSCTX_ALL, CLSCTX_LOCAL_SERVER, CoAllowSetForegroundWindow, CoCreateInstance,
                IDispatch, IServiceProvider,
            },
            Threading::{GetCurrentProcess, OpenProcessToken},
            Variant::VARIANT,
        },
        UI::{
            Shell::{
                AO_NONE, ApplicationActivationManager, IApplicationActivationManager,
                IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows,
                SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SID_STopLevelBrowser,
                SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellExecuteExW, ShellWindows,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL,
            },
        },
    },
    core::{BSTR, HRESULT, HSTRING, Interface, PCWSTR},
};

use super::{Order, Ways};

pub struct System;

impl Ways for System {
    fn is_elevated(&self) -> Result<bool> {
        let mut token = HANDLE::default();
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.os()?;
        let mut found = TOKEN_ELEVATION::default();
        let mut size = size_of::<TOKEN_ELEVATION>() as u32;
        let asked = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                Some((&raw mut found).cast()),
                size,
                &mut size,
            )
        };
        let _ = unsafe { CloseHandle(token) };
        asked.os()?;
        Ok(found.TokenIsElevated != 0)
    }

    fn directly(&self, order: &Order) -> Result<()> {
        match &order.package {
            Some(id) => activate(id),
            None => execute(order),
        }
    }

    fn through_desktop(&self, order: &Order) -> Result<()> {
        let shell = desktop_shell().map_err(|error| {
            let why = error.message();
            Error::failed(format!(
                "Fuyu runs as administrator and the desktop is not there to start this: {why}"
            ))
        })?;
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut process)) };
        let _ = unsafe { AllowSetForegroundWindow(process) };
        let what = order.what.to_string_lossy();
        let folder = order
            .folder
            .as_ref()
            .map_or_else(VARIANT::default, |folder| {
                VARIANT::from(folder.to_string_lossy().as_ref())
            });
        let nothing = VARIANT::default();
        let shown = VARIANT::from(SW_SHOWNORMAL.0);
        unsafe {
            shell.ShellExecute(
                &BSTR::from(what.as_ref()),
                &nothing,
                &folder,
                &nothing,
                &shown,
            )
        }
        .os()
    }
}

fn desktop_shell() -> windows::core::Result<IShellDispatch2> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let nowhere = VARIANT::default();
        let mut window = 0;
        let desktop = windows.FindWindowSW(
            &nowhere,
            &nowhere,
            SWC_DESKTOP,
            &mut window,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let background: IDispatch = browser
            .QueryActiveShellView()?
            .GetItemObject(SVGIO_BACKGROUND)?;
        background
            .cast::<IShellFolderViewDual>()?
            .Application()?
            .cast()
    }
}

fn activate(id: &str) -> Result<()> {
    let manager: IApplicationActivationManager =
        unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL) }.os()?;
    let _ = unsafe { CoAllowSetForegroundWindow(&manager, None) };
    let started =
        unsafe { manager.ActivateApplication(&HSTRING::from(id), PCWSTR::null(), AO_NONE) };
    started.map(drop).map_err(|error| {
        if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
            Error::not_found(format!("{id} is not installed"))
        } else {
            os_error(error)
        }
    })
}

fn execute(order: &Order) -> Result<()> {
    let what = HSTRING::from(order.what.as_os_str());
    let folder = order
        .folder
        .as_ref()
        .map(|folder| HSTRING::from(folder.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(what.as_ptr()),
        lpDirectory: folder
            .as_ref()
            .map_or(PCWSTR::null(), |folder| PCWSTR(folder.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.os()
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

    use super::*;

    #[test]
    fn it_is_known_whether_this_process_is_elevated() {
        assert!(System.is_elevated().is_ok());
    }

    #[test]
    #[ignore = "needs a signed in desktop; reaches its shell and starts nothing"]
    fn the_shell_of_the_desktop_can_be_reached() {
        std::thread::spawn(|| {
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
            assert!(desktop_shell().is_ok());
            unsafe { CoUninitialize() };
        })
        .join()
        .unwrap();
    }
}
