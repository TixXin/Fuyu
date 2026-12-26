use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, HDESK, SetThreadDesktop},
        UI::Input::KeyboardAndMouse::SetActiveWindow,
    },
    core::{HSTRING, w},
};

use super::*;

const EVERYTHING: u32 = 0x1000_0000;

fn sit_at(desktop: isize) {
    unsafe { SetThreadDesktop(HDESK(desktop as *mut _)) }.unwrap();
}

fn open() -> HWND {
    let window = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("fuyu"), WS_POPUP, 0, 0, 80, 40, None, None, None, None) }.unwrap();
    _ = unsafe { ShowWindow(window, SW_SHOWNA) };
    window
}

fn program(desktop: isize, runs: impl FnOnce(HWND) + Send + 'static) -> isize {
    let (tell, hear) = mpsc::channel();
    thread::spawn(move || {
        sit_at(desktop);
        let window = open();
        _ = unsafe { SetActiveWindow(window) };
        tell.send(window.0 as isize).unwrap();
        runs(window);
    });
    hear.recv().unwrap()
}

fn hangs(until: Receiver<()>) -> impl FnOnce(HWND) + Send {
    move |_| _ = until.recv_timeout(Duration::from_secs(20))
}

fn works(_: HWND) {
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        unsafe { DispatchMessageW(&message) };
    }
}

#[test]
fn a_program_that_hangs_in_front_does_not_hold_the_island() {
    let name = HSTRING::from(format!("fuyu-order-{}", std::process::id()));
    let desktop = unsafe { CreateDesktopW(&name, None, None, DESKTOP_CONTROL_FLAGS(0), EVERYTHING, None) }.unwrap().0 as isize;
    let (wake, until) = mpsc::channel();
    let busy = program(desktop, works);
    let hung = program(desktop, hangs(until));
    let island = thread::spawn(move || {
        sit_at(desktop);
        let island = open();
        let raised_over = |front: isize| {
            let (begun, joined) = (Instant::now(), Joined::to(HWND(front as *mut _)));
            _ = unsafe { BringWindowToTop(island) };
            (joined.is_some(), begun.elapsed())
        };
        (raised_over(busy).0, raised_over(hung))
    });
    thread::sleep(Duration::from_secs(1));
    drop(wake);
    let (joined, (stuck, took)) = island.join().unwrap();
    assert!(joined, "a program that answers lets the island go in front of it");
    assert!(!stuck && took < Duration::from_millis(900), "the island waited {took:?}");
}
