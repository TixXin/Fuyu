#![cfg(windows)]

use std::{
    thread,
    time::{Duration, Instant},
};

use app_system_base::Code;
use app_system_capture::screen::{Camera, System};
use fuyu_system_capture::screen::Rect;
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{CreateSolidBrush, DeleteObject, HGDIOBJ},
        System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
                PeekMessageW, RegisterClassW, UnregisterClassW, WNDCLASSW, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const PLACE: Rect = Rect {
    x: 40,
    y: 60,
    width: 240,
    height: 160,
};

unsafe extern "system" fn plain(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn pump(time: Duration) {
    let until = Instant::now() + time;
    let mut message = MSG::default();
    while Instant::now() < until {
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn with_window(work: impl FnOnce()) {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let name = HSTRING::from(format!("fuyu-capture-test-{}", std::process::id()));
    let brush = unsafe { CreateSolidBrush(COLORREF(0x0030_a050)) };
    let class = WNDCLASSW {
        lpfnWndProc: Some(plain),
        hbrBackground: brush,
        lpszClassName: PCWSTR(name.as_ptr()),
        ..Default::default()
    };
    assert_ne!(unsafe { RegisterClassW(&class) }, 0);
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            &name,
            w!("fuyu capture test"),
            WS_POPUP | WS_VISIBLE,
            PLACE.x,
            PLACE.y,
            PLACE.width,
            PLACE.height,
            None,
            None,
            None,
            None,
        )
    }
    .expect("a window");
    pump(Duration::from_millis(500));
    work();
    unsafe {
        let _ = DestroyWindow(window);
        let _ = UnregisterClassW(&name, None);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

fn system() -> System {
    System {
        messages: Default::default(),
    }
}

fn ours(system: &System) -> String {
    let found = system.windows().expect("the windows");
    let ours = found.iter().find(|one| one.1 == PLACE);
    ours.unwrap_or_else(|| panic!("not among {found:?}"))
        .0
        .clone()
}

#[test]
fn windows_of_a_desktop_are_listed_with_their_frames() {
    thread::spawn(|| {
        let name = HSTRING::from(format!("fuyu-capture-{}", std::process::id()));
        let desktop = unsafe {
            CreateDesktopW(
                &name,
                None,
                None,
                DESKTOP_CONTROL_FLAGS(0),
                0x1000_0000,
                None,
            )
        }
        .expect("a hidden desktop");
        unsafe { SetThreadDesktop(desktop) }.expect("the thread moves there");
        with_window(|| {
            let system = system();
            ours(&system);
            assert_eq!(system.window("0").unwrap_err().code, Code::Gone);
            assert_eq!(system.window("x").unwrap_err().code, Code::Invalid);
        });
    })
    .join()
    .expect("the desktop thread");
}

#[test]
#[ignore = "covers a corner of the real screen: run when nobody is at the computer"]
fn a_window_of_our_own_is_captured_from_the_screen_and_by_itself() {
    with_window(|| {
        let system = system();
        let inner = Rect {
            x: PLACE.x + 10,
            y: PLACE.y + 10,
            width: 20,
            height: 10,
        };
        let color = [0x50, 0xa0, 0x30, 255];
        let part = system.region(inner).expect("a region");
        assert_eq!((part.width, part.height), (20, 10));
        assert_eq!(part.rgba[..4], color);
        let (area, whole) = system.window(&ours(&system)).expect("the window");
        assert_eq!(area, PLACE);
        assert_eq!(
            whole.rgba[(20 * PLACE.width + 20) as usize * 4..][..4],
            color
        );
    });
}
