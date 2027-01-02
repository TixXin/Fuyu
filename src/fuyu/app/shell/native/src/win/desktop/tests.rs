use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
};

use windows::{
    Win32::{
        Foundation::{LRESULT, WPARAM},
        System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop},
    },
    core::{HSTRING, PCWSTR},
};

use super::*;
use crate::{
    panel::Kind,
    screen::Pixels,
    win::panel::Panel,
};

#[path = "../../../../../tests/desktop/win.rs"]
mod desktop;

thread_local! {
    static RAISED: Cell<bool> = const { Cell::new(false) };
}

const EVERYTHING: u32 = 0x1000_0000;

unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}

unsafe extern "system" fn lowest(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_WINDOWPOSCHANGING && !RAISED.get() {
        let change = unsafe { &mut *(l.0 as *mut WINDOWPOS) };
        change.hwndInsertAfter = HWND_BOTTOM;
        change.flags &= !SWP_NOZORDER;
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn known(class: PCWSTR, answers: WNDPROC) {
    let made = WNDCLASSW { lpfnWndProc: answers, lpszClassName: class, ..Default::default() };
    unsafe { RegisterClassW(&made) };
}

fn open(class: PCWSTR, inside: Option<HWND>) -> HWND {
    let style = if inside.is_some() { WS_CHILD } else { WS_POPUP } | WS_VISIBLE | WS_MINIMIZEBOX;
    unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("fuyu"), style, 0, 0, 200, 100, inside, None, None, None) }.unwrap()
}

fn icons_window() -> HWND {
    known(w!("Progman"), Some(lowest));
    known(w!("SHELLDLL_DefView"), Some(plain));
    let manager = open(w!("Progman"), None);
    open(w!("SHELLDLL_DefView"), Some(manager));
    manager
}

fn on_a_desktop_of_its_own(work: impl FnOnce() + Send + 'static) {
    static MADE: AtomicU32 = AtomicU32::new(0);
    let name = HSTRING::from(format!("fuyu-icons-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
    let desk = unsafe { CreateDesktopW(&name, None, None, DESKTOP_CONTROL_FLAGS(0), EVERYTHING, None) }.unwrap();
    let raw = desk.0 as isize;
    let (tell, hear) = mpsc::channel();
    thread::spawn(move || {
        unsafe { SetThreadDesktop(windows::Win32::System::StationsAndDesktops::HDESK(raw as *mut _)) }.unwrap();
        work();
        tell.send(()).unwrap();
        loop {
            thread::park();
        }
    });
    hear.recv().unwrap();
}

fn drain() {
    let mut message = MSG::default();
    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        unsafe { DispatchMessageW(&message) };
    }
}

fn card() -> (HWND, Panel) {
    let window = open(w!("STATIC"), None);
    let panel = Panel::adopt_raw(window, Kind::Desktop, std::rc::Rc::new(|_| {})).unwrap();
    drain();
    (window, panel)
}

fn is_under(low: HWND, high: HWND) -> bool {
    walk(high, GW_HWNDNEXT).any(|below| below == low)
}

fn is_free(window: HWND) -> bool {
    unsafe { GetWindow(window, GW_OWNER) }.map_or(true, |owner| owner.is_invalid())
}

fn raise(window: HWND) {
    unsafe { SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) }.unwrap();
}

#[test]
fn a_card_stays_above_the_icons_and_below_every_program() {
    let interactive = desktop::available("卡片与普通窗口的层级检查");
    on_a_desktop_of_its_own(move || {
        let manager = icons_window();
        let program = open(w!("STATIC"), None);
        let (first, _first) = card();
        let (second, _second) = card();
        let another = open(w!("STATIC"), None);
        assert!([first, second].into_iter().all(is_free));
        if !interactive {
            return;
        }
        let sits = || {
            [first, second].into_iter().all(|card| {
                is_under(manager, card) && is_under(card, program) && is_under(card, another) && sits_right(card, manager)
            })
        };
        assert!(sits());
        raise(first);
        assert!(sits());
        unsafe { SetWindowPos(first, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) }.unwrap();
        settle(first);
        assert!(sits());
        unsafe { SetWindowPos(second, None, 30, 40, 220, 120, SWP_NOZORDER) }.unwrap();
        assert!(sits() && !settle(second));
        raise(manager);
        settle(first);
        settle(second);
        assert!(is_under(manager, first) && is_under(manager, second));
    });
}

#[test]
fn cards_come_back_over_a_desktop_that_was_raised_above_everything() {
    if !desktop::available("抬高桌面后的卡片层级检查") {
        return;
    }
    on_a_desktop_of_its_own(|| {
        let manager = icons_window();
        let (first, _first) = card();
        let (second, _second) = card();
        let program = open(w!("STATIC"), None);
        RAISED.set(true);
        raise(manager);
        assert!(is_under(first, manager) && is_under(program, manager));
        assert!(settle(first) && settle(second));
        assert!([first, second].into_iter().all(|card| is_under(manager, card) && !settle(card)));
        RAISED.set(false);
        raise(manager);
        settle(first);
        settle(second);
        assert!([first, second].into_iter().all(|card| is_under(manager, card) && is_under(card, program)));
    });
}

#[test]
fn a_card_cannot_be_minimized() {
    on_a_desktop_of_its_own(|| {
        icons_window();
        let (window, _panel) = card();
        unsafe { SendMessageW(window, WM_SYSCOMMAND, Some(WPARAM(SC_MINIMIZE as usize)), None) };
        assert!(!unsafe { IsIconic(window) }.as_bool());
        let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32;
        assert_eq!(style & WS_MINIMIZEBOX.0, 0);
        assert!(order::frame(window).is_some_and(|area| area != Pixels::default()));
    });
}

#[test]
fn a_card_finds_the_new_icons_after_the_shell_came_back() {
    on_a_desktop_of_its_own(|| {
        let (window, panel) = card();
        let manager = icons_window();
        raise(window);
        assert!(is_free(window) && !panel.settle());
        assert!(sits_right(window, manager) && !panel.settle());
    });
}

#[test]
fn a_card_drops_topmost_even_when_no_other_program_is_open() {
    if !desktop::available("无普通窗口时桌面卡片退出置顶检查") {
        return;
    }
    on_a_desktop_of_its_own(|| {
        let manager = icons_window();
        let window = open(w!("STATIC"), None);
        unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) }.unwrap();
        assert!(order::is_topmost(window));
        let _panel = Panel::adopt_raw(window, Kind::Desktop, std::rc::Rc::new(|_| {})).unwrap();
        drain();
        assert!(!order::is_topmost(window));
        assert!(is_under(manager, window) && sits_right(window, manager));
        assert!(!settle(window));
    });
}

#[test]
fn own_windows_do_not_cover_the_desktop() {
    let base = Look { process: 42, class: "FuyuWindow".to_owned(), ..Look::default() };
    assert!(covers_desk(&base));
    assert!(!covers_desk(&Look { own: true, ..base.clone() }));
    assert!(!covers_desk(&Look { owned: true, ..base.clone() }));
    assert!(!covers_desk(&Look { overlay: true, ..base.clone() }));
    assert!(!covers_desk(&Look { class: "WorkerW".to_owned(), ..base.clone() }));
    assert!(!covers_desk(&Look { class: "Shell_TrayWnd".to_owned(), ..base }));
}

#[test]
fn every_screen_has_a_desk() {
    assert_eq!(desks().len(), screens().len());
}
