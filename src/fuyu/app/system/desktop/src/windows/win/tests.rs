use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{LRESULT, WPARAM},
        System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, PostMessageW, RegisterClassW,
                SW_MAXIMIZE, SW_SHOWMINNOACTIVE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOZORDER,
                SetWindowLongPtrW, SetWindowPos, WINDOW_EX_STYLE, WM_MOVE, WNDCLASSW,
                WS_OVERLAPPEDWINDOW, WS_POPUP,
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
            "--nocapture",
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
    let interactive = crate::desktop::available("枚举可见窗口、切换前台和最大化窗口");
    thread::spawn(move || {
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
        let first = if interactive {
            let all = System.list().unwrap();
            let titles: Vec<&str> = all.iter().map(|window| window.title.as_str()).collect();
            assert_eq!(titles, ["浮屿 above", "below"]);
            all.into_iter().next().unwrap()
        } else {
            describe(above, title(above))
        };
        assert_eq!(
            (first.id, first.pid, first.minimized, first.maximized),
            (id(above), std::process::id(), false, false)
        );
        let bounds = Bounds::new(10, 20, 80, 40);
        assert_eq!(first.bounds, bounds);
        assert!(first.app.as_ref().is_some_and(|app| app.own));
        let _ = unsafe { ShowWindow(below, SW_SHOWMINNOACTIVE) };
        let small = if interactive {
            System.list().unwrap().into_iter().find(|window| window.id == id(below)).unwrap()
        } else {
            describe(below, title(below))
        };
        assert!(small.minimized);
        assert_eq!(small.bounds, bounds);
        if interactive {
            let _ = System.focus(id(below));
            assert!(!unsafe { IsIconic(below) }.as_bool());
        }
        windows_go_where_they_are_told(interactive);
        std::process::exit(0);
    })
    .join()
    .unwrap();
}

unsafe extern "system" fn grows_when_moved(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let small = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } == 0;
    if message == WM_MOVE && small && lparam.0 as i16 >= 300 {
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, 1);
            let grown = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(window, None, 333, 333, 777, 555, grown).unwrap();
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn windows_go_where_they_are_told(interactive: bool) {
    let class = WNDCLASSW {
        lpfnWndProc: Some(grows_when_moved),
        lpszClassName: w!("fuyu-place"),
        ..Default::default()
    };
    unsafe { RegisterClassW(&class) };
    let framed = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("fuyu-place"),
            w!("framed"),
            WS_OVERLAPPEDWINDOW,
            10,
            20,
            500,
            400,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let above = open(WINDOW_EX_STYLE(0), w!("above the framed one"), None);
    if interactive {
        let _ = System.focus(id(above));
    }
    let placed = |x, y, width, height| {
        let wanted = Bounds::new(x, y, width, height);
        assert_eq!(System.place(id(framed), wanted), Ok(wanted));
        assert_eq!(bounds(framed, false), wanted);
        if interactive {
            let front = unsafe { GetForegroundWindow() };
            assert_ne!(front, framed, "it came forward");
        }
    };
    let _ = unsafe { ShowWindow(framed, SW_SHOWNA) };
    placed(40, 50, 640, 480);
    placed(301, 303, 641, 479);
    assert_eq!(unsafe { GetWindowLongPtrW(framed, GWLP_USERDATA) }, 1);
    let _ = unsafe { ShowWindow(framed, SW_SHOWMINNOACTIVE) };
    placed(60, 70, 701, 503);
    if interactive {
        let _ = unsafe { ShowWindow(framed, SW_MAXIMIZE) };
        assert!(unsafe { IsZoomed(framed) }.as_bool());
        let _ = System.focus(id(above));
        placed(0, 0, 803, 601);
        let _ = unsafe { ShowWindow(framed, SW_MAXIMIZE) };
        let _ = unsafe { ShowWindow(framed, SW_SHOWMINNOACTIVE) };
        placed(5, 6, 700, 500);
        assert!(!unsafe { IsZoomed(framed) }.as_bool());
    }
    let least = System.place(id(framed), Bounds::new(5, 6, 1, 1)).unwrap();
    assert!(least.width > 1 && (least.x, least.y) == (5, 6), "{least:?}");
    for window in [framed, above] {
        unsafe { DestroyWindow(window) }.unwrap();
    }
}

#[test]
fn a_border_that_cannot_be_one_is_not_added() {
    let area = |x, y, width, height| Bounds::new(x, y, width, height);
    let wanted = area(100, 100, 500, 400);
    let borders = |outer, frame| place::with_borders(wanted, outer, frame);
    assert_eq!(borders(area(0, 0, 214, 107), area(7, 0, 200, 100)), area(93, 100, 514, 407));
    assert_eq!(borders(area(-32000, -32000, 160, 28), area(9, 9, 300, 200)), wanted);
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

#[test]
fn front_ignores_shell_overlays_cloaked_and_tool_windows() {
    for class_name in DESKTOP_CLASSES.into_iter().chain(SHELL_PARTS) {
        assert!(is_front_skipped(class_name, 0, false), "{class_name}");
    }
    assert!(is_front_skipped("ApplicationFrameWindow", 0, true));
    assert!(is_front_skipped("Notepad", WS_EX_TOOLWINDOW.0, false));
    assert!(!is_front_skipped("Notepad", 0, false));
}

#[test]
fn minimized_bounds_undo_work_area_offset_and_invisible_borders() {
    let normal = RECT {
        left: 33,
        top: 100,
        right: 547,
        bottom: 507,
    };
    let visible = minimized_bounds(normal, (60, 40), (7, 7));
    assert_eq!(visible, Bounds::new(100, 140, 500, 400));
    let restored_outer = place::with_borders(
        visible,
        Bounds::new(93, 140, 514, 407),
        Bounds::new(100, 140, 500, 400),
    );
    assert_eq!(restored_outer, Bounds::new(93, 140, 514, 407));
    let popup = minimized_bounds(
        RECT {
            left: 10,
            top: 20,
            right: 90,
            bottom: 60,
        },
        (0, 0),
        (0, 0),
    );
    assert_eq!(popup, Bounds::new(10, 20, 80, 40));
}
