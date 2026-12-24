use std::mem::size_of;

use app_system_base::{
    Error, OsResultExt, Result,
    subscription::Subscription,
    window::{Messages, Window as Listener},
};
use fuyu_system_desktop::windows::{Bounds, Window};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        System::Threading::{AttachThreadInput, GetCurrentThreadId},
        UI::WindowsAndMessaging::{
            BringWindowToTop, DeregisterShellHookWindow, EnumWindows, GW_OWNER, GWL_EXSTYLE,
            GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowPlacement,
            GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, HSHELL_HIGHBIT, HSHELL_REDRAW,
            IsIconic, IsWindow, IsWindowVisible, IsZoomed, RegisterShellHookWindow,
            RegisterWindowMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WINDOWPLACEMENT,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        },
    },
    core::{BOOL, w},
};

use super::{Desk, flash::Told};
use crate::apps::{cloaked, process_of, program_of};

const DESKTOP_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];
const SHELL_PARTS: [&str; 3] = [
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
];
const FLASH: u32 = HSHELL_REDRAW | HSHELL_HIGHBIT;
const TITLE_UNITS: usize = 512;
const SMALLEST_SIDE: i32 = 8;

#[derive(Default)]
pub struct System;

impl Desk for System {
    fn list(&self) -> Result<Vec<Window>> {
        unsafe extern "system" fn keep(window: HWND, found: LPARAM) -> BOOL {
            unsafe { &mut *(found.0 as *mut Vec<HWND>) }.push(window);
            true.into()
        }
        let mut found: Vec<HWND> = Vec::new();
        unsafe { EnumWindows(Some(keep), LPARAM(&raw mut found as isize)) }.os()?;
        Ok(found.into_iter().filter_map(listed).collect())
    }

    fn front(&self) -> Option<Window> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() || DESKTOP_CLASSES.contains(&class(window).as_str()) {
            return None;
        }
        Some(describe(window, title(window)))
    }

    fn focus(&self, id: u64) -> Result<()> {
        let window = HWND(id as usize as *mut _);
        if id == 0 || !unsafe { IsWindow(Some(window)) }.as_bool() {
            return Err(Error::gone("there is no such window"));
        }
        if bring_forward(window) {
            Ok(())
        } else {
            Err(Error::failed("Windows did not let the window come forward"))
        }
    }

    fn watch_flashes(&self, told: Told) -> Result<Subscription> {
        let listener = Messages::default().open()?;
        let heard = hear_flashes(&listener, told)?;
        listener.run(|window| unsafe { RegisterShellHookWindow(window) }.ok().os())??;
        Ok(Subscription::new(move || {
            let _ = listener.run(|window| unsafe { DeregisterShellHookWindow(window) }.ok());
            drop(heard);
        }))
    }
}

fn hear_flashes(listener: &Listener, told: Told) -> Result<Subscription> {
    let hook = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
    if hook == 0 {
        return Err(Error::failed("Windows does not tell about the taskbar"));
    }
    Ok(listener.listen(hook, move |message| {
        if message.wparam.0 as u32 == FLASH {
            let window = HWND(message.lparam.0 as *mut _);
            if unsafe { IsWindow(Some(window)) }.as_bool() {
                told(describe(window, title(window)));
            }
        }
        None
    }))
}

fn bring_forward(window: HWND) -> bool {
    let is_front = || unsafe { GetForegroundWindow() } == window;
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        if is_front() || (SetForegroundWindow(window).as_bool() && is_front()) {
            return true;
        }
        let front = GetForegroundWindow();
        let other = if front.is_invalid() {
            0
        } else {
            GetWindowThreadProcessId(front, None)
        };
        let own = GetCurrentThreadId();
        let joined = other != 0 && other != own && AttachThreadInput(own, other, true).as_bool();
        let _ = BringWindowToTop(window);
        let _ = SetForegroundWindow(window);
        if joined {
            let _ = AttachThreadInput(own, other, false);
        }
    }
    is_front()
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 256];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

fn title(window: HWND) -> String {
    let mut text = [0u16; TITLE_UNITS];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
}

fn listed(window: HWND) -> Option<Window> {
    let passed_over = WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
    unsafe {
        if !IsWindowVisible(window).as_bool()
            || GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
            || GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & passed_over != 0
            || cloaked(window)
        {
            return None;
        }
    }
    let class = class(window);
    if DESKTOP_CLASSES.contains(&class.as_str()) || SHELL_PARTS.contains(&class.as_str()) {
        return None;
    }
    let title = title(window);
    if title.trim().is_empty() {
        return None;
    }
    let found = describe(window, title);
    (found.bounds.width >= SMALLEST_SIDE && found.bounds.height >= SMALLEST_SIDE).then_some(found)
}

fn describe(window: HWND, title: String) -> Window {
    let minimized = unsafe { IsIconic(window) }.as_bool();
    Window {
        id: window.0 as usize as u64,
        title,
        app: program_of(window),
        pid: process_of(window),
        bounds: bounds(window, minimized),
        minimized,
        maximized: unsafe { IsZoomed(window) }.as_bool(),
    }
}

fn bounds(window: HWND, minimized: bool) -> Bounds {
    let mut area = RECT::default();
    if minimized {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(window, &mut placement) }.is_ok() {
            area = placement.rcNormalPosition;
        }
    } else {
        let framed = unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut area).cast(),
                size_of::<RECT>() as u32,
            )
        };
        if framed.is_err() {
            let _ = unsafe { GetWindowRect(window, &mut area) };
        }
    }
    Bounds {
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        process::Command,
        thread,
        time::{Duration, Instant},
    };

    use windows::{
        Win32::{
            Foundation::WPARAM,
            System::StationsAndDesktops::{
                CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop,
            },
            UI::{
                HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
                WindowsAndMessaging::{
                    CreateWindowExW, PostMessageW, SW_SHOWMINNOACTIVE, SW_SHOWNA, WINDOW_EX_STYLE,
                    WS_POPUP,
                },
            },
        },
        core::{HSTRING, PCWSTR},
    };

    use super::*;

    fn open(extra: WINDOW_EX_STYLE, title: PCWSTR, owner: Option<HWND>) -> HWND {
        let window = unsafe {
            CreateWindowExW(
                extra,
                w!("STATIC"),
                title,
                WS_POPUP,
                10,
                20,
                80,
                40,
                owner,
                None,
                None,
                None,
            )
        }
        .expect("a window");
        let _ = unsafe { ShowWindow(window, SW_SHOWNA) };
        window
    }

    fn id(window: HWND) -> u64 {
        window.0 as usize as u64
    }

    #[test]
    fn ordinary_windows_are_listed_and_a_minimized_one_is_restored() {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "windows::win::tests::on_a_hidden_desktop",
                "--exact",
                "--ignored",
            ])
            .spawn()
            .unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                panic!("the windows test did not end");
            }
            thread::sleep(Duration::from_millis(20));
        };
        assert!(status.success());
    }

    #[test]
    #[ignore = "run by the test above in a process of its own: it activates windows, which hangs \
                beside the UI Automation tests when they are destroyed"]
    fn on_a_hidden_desktop() {
        thread::spawn(|| {
            let name = HSTRING::from(format!("fuyu-windows-{}", std::process::id()));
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
            .expect("a desktop");
            unsafe { SetThreadDesktop(desktop) }.expect("on the desktop");
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            let below = open(WINDOW_EX_STYLE(0), w!("below"), None);
            let above = open(WINDOW_EX_STYLE(0), w!("浮屿 above"), None);
            open(WINDOW_EX_STYLE(0), w!(""), None);
            open(WS_EX_TOOLWINDOW, w!("tool"), None);
            open(WINDOW_EX_STYLE(0), w!("owned"), Some(above));
            let all = System.list().unwrap();
            let titles: Vec<&str> = all.iter().map(|window| window.title.as_str()).collect();
            assert_eq!(titles, ["浮屿 above", "below"]);
            let first = &all[0];
            assert_eq!(
                (first.id, first.pid, first.minimized, first.maximized),
                (id(above), std::process::id(), false, false)
            );
            let bounds = Bounds {
                x: 10,
                y: 20,
                width: 80,
                height: 40,
            };
            assert_eq!(first.bounds, bounds);
            assert!(first.app.as_ref().is_some_and(|app| app.own));
            let _ = unsafe { ShowWindow(below, SW_SHOWMINNOACTIVE) };
            let all = System.list().unwrap();
            let small = all.iter().find(|window| window.id == id(below)).unwrap();
            assert!(small.minimized);
            assert_eq!(small.bounds, bounds);
            let _ = System.focus(id(below));
            assert!(!unsafe { IsIconic(below) }.as_bool());
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_flash_names_its_window_and_other_news_of_the_taskbar_is_left_out() {
        let listener = Messages::default().open().unwrap();
        let (give, take) = std::sync::mpsc::channel();
        let told: Told = Box::new(move |window| give.send(window.id).unwrap());
        let heard = hear_flashes(&listener, told).unwrap();
        let hook = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
        let own = listener.handle();
        for (what, about) in [(HSHELL_REDRAW, own), (FLASH, HWND::default()), (FLASH, own)] {
            let (what, about) = (WPARAM(what as usize), LPARAM(about.0 as isize));
            unsafe { PostMessageW(Some(own), hook, what, about) }.unwrap();
        }
        assert_eq!(take.recv_timeout(Duration::from_secs(5)), Ok(id(own)));
        drop(heard);
        assert!(take.recv_timeout(Duration::from_millis(50)).is_err());
    }

    #[test]
    fn a_window_that_is_not_there_is_gone() {
        for id in [0, u64::from(u32::MAX - 7)] {
            let error = System.focus(id).unwrap_err();
            assert_eq!(error.code, app_system_base::Code::Gone);
        }
    }
}
