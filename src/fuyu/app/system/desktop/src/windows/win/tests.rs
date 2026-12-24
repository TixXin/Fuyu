use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::WPARAM,
        System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop},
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
