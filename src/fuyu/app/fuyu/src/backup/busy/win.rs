use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{LPARAM, RECT, WPARAM},
        Graphics::Gdi::{CreateFontIndirectW, DeleteObject, HGDIOBJ, UpdateWindow},
        System::SystemServices::{SS_CENTER, SS_CENTERIMAGE},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetThreadDpiAwarenessContext, SystemParametersInfoForDpi},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, NONCLIENTMETRICSW, PM_REMOVE, PeekMessageW,
                SPI_GETNONCLIENTMETRICS, SPI_GETWORKAREA, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW,
                ShowWindow, SystemParametersInfoW, TranslateMessage, WINDOW_STYLE, WM_SETFONT, WS_BORDER, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{HSTRING, w},
};

const WIDE: i32 = 340;
const TALL: i32 = 72;
const LOOK_EVERY: Duration = Duration::from_millis(30);

pub fn show(said: &str, finished: &Receiver<()>) {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dpi = unsafe { GetDpiForSystem() };
    let scaled = |length: i32| length * dpi as i32 / 96;
    let mut area = RECT::default();
    let found = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut area).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    if let Err(error) = found {
        log::warn!("where to show that a backup is being made is not known: {error}");
        return;
    }
    let (wide, tall) = (scaled(WIDE), scaled(TALL));
    let style = WS_POPUP | WS_BORDER | WINDOW_STYLE(SS_CENTER.0 | SS_CENTERIMAGE.0);
    let made = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            &HSTRING::from(said),
            style,
            (area.left + area.right - wide) / 2,
            (area.top + area.bottom - tall) / 2,
            wide,
            tall,
            None,
            None,
            None,
            None,
        )
    };
    let window = match made {
        Ok(window) => window,
        Err(error) => {
            log::warn!("it cannot be shown that a backup is being made: {error}");
            return;
        }
    };
    let mut metrics = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    let measured = unsafe {
        SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, metrics.cbSize, Some((&raw mut metrics).cast()), 0, dpi)
    };
    let font = measured.is_ok().then(|| unsafe { CreateFontIndirectW(&metrics.lfMessageFont) });
    if let Some(font) = font {
        unsafe { SendMessageW(window, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1))) };
    }
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(window);
    }
    let mut message = MSG::default();
    loop {
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if finished.recv_timeout(LOOK_EVERY) != Err(RecvTimeoutError::Timeout) {
            break;
        }
    }
    if let Err(error) = unsafe { DestroyWindow(window) } {
        log::warn!("the backup card stays: {error}");
    }
    if let Some(font) = font {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
    }
}
