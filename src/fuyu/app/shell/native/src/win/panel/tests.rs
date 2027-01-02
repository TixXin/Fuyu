use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion, RGN_ERROR},
    },
    core::w,
};

use super::*;

struct Window(HWND);

impl Window {
    fn open() -> Self {
        let window = unsafe { CreateWindowExW(WS_EX_APPWINDOW, w!("STATIC"), w!("fuyu-panel-test"), WS_POPUP, -32000, -32000, 200, 100, None, None, None, None) };
        Self(window.expect("a test window"))
    }

    fn cut_at(&self, x: i32, y: i32) -> bool {
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            GetWindowRgn(self.0, region);
            let inside = PtInRegion(region, x, y).as_bool();
            _ = DeleteObject(region.into());
            inside
        }
    }

    fn is_whole(&self) -> bool {
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            let kind = GetWindowRgn(self.0, region);
            _ = DeleteObject(region.into());
            kind == RGN_ERROR
        }
    }

    fn send(&self, message: u32, w: usize) -> LRESULT {
        unsafe { SendMessageW(self.0, message, Some(WPARAM(w)), Some(LPARAM(0))) }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        drop(unsafe { DestroyWindow(self.0) });
    }
}

fn pump() {
    let mut message = MSG::default();
    while unsafe { PeekMessageW(&mut message, None, SOON, SOON, PM_REMOVE) }.as_bool() {
        unsafe { DispatchMessageW(&message) };
    }
}

fn heard() -> (Rc<RefCell<Vec<Moment>>>, Told) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let ears = Rc::clone(&heard);
    (heard, Rc::new(move |moment| ears.borrow_mut().push(moment)))
}

#[test]
fn an_adopted_window_never_takes_the_front_by_a_click() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    pump();
    let style = order::style(window.0);
    assert!(style.contains(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST));
    assert!(!style.contains(WS_EX_APPWINDOW));
    assert_eq!(window.send(WM_MOUSEACTIVATE, 0), LRESULT(MA_NOACTIVATE as isize));
    assert!(!panel.visible());
}

#[test]
fn losing_the_front_puts_the_quiet_style_back() {
    let window = Window::open();
    let (heard, told) = heard();
    let panel = Panel::adopt_raw(window.0, Kind::Island, told).unwrap();
    panel.0.0.typing.set(true);
    order::restyle(window.0, WINDOW_EX_STYLE(0), WS_EX_NOACTIVATE);
    window.send(WM_ACTIVATE, WA_ACTIVE as usize);
    assert!(!order::style(window.0).contains(WS_EX_NOACTIVATE));
    window.send(WM_ACTIVATE, WA_INACTIVE as usize);
    assert!(order::style(window.0).contains(WS_EX_NOACTIVATE));
    assert!(!panel.0.0.typing.get());
    assert_eq!(*heard.borrow(), [Moment::Activated, Moment::Deactivated]);
}

#[test]
fn the_window_is_cut_to_the_outline_and_the_gaps_let_clicks_through() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    let scale = panel.scale();
    let bar = Outline { left: 20.0 / scale, width: 100.0 / scale, height: 30.0 / scale, radii: [0.0, 0.0, 15.0 / scale, 15.0 / scale], ..Outline::default() };
    panel.outline(&[bar, Outline { top: 50.0 / scale, height: 10.0 / scale, radii: [0.0; 4], ..bar }]);
    assert!(window.cut_at(21, 0) && window.cut_at(118, 0) && window.cut_at(70, 55));
    assert!(!window.cut_at(18, 0) && !window.cut_at(21, 28) && !window.cut_at(70, 40));
    panel.outline(&[]);
    assert!(!window.cut_at(70, 10));
}

#[test]
fn a_window_without_an_outline_stays_whole_on_a_screen_with_another_scale() {
    let (window, (heard, told)) = (Window::open(), heard());
    let panel = Panel::adopt_raw(window.0, Kind::Popup, told).unwrap();
    window.send(WM_DPICHANGED, 0);
    assert!(window.is_whole());
    assert_eq!(*heard.borrow(), [Moment::Rescaled(panel.scale())]);
    panel.glass(Some(Glazing { liquid: false, dark: true }));
    assert!(window.is_whole());
}

#[test]
fn an_outline_is_cut_again_on_a_screen_with_another_scale() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    let scale = panel.scale();
    panel.outline(&[Outline { width: 40.0 / scale, height: 20.0 / scale, ..Outline::default() }]);
    assert!(window.cut_at(39, 10) && !window.cut_at(41, 10));
    panel.0.0.cut_for(scale * 2.0);
    assert!(window.cut_at(79, 30) && !window.cut_at(81, 30));
    window.send(WM_DPICHANGED, 0);
    assert!(window.cut_at(39, 10) && !window.cut_at(41, 10));
}

#[test]
fn letting_go_of_the_panel_or_the_window_first_is_the_same() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Popup, heard().1).unwrap();
    let inner = Rc::downgrade(&panel.0.0);
    drop(panel);
    assert!(inner.upgrade().is_none());
    assert_ne!(window.send(WM_MOUSEACTIVATE, 0), LRESULT(MA_NOACTIVATE as isize));

    let panel = Panel::adopt_raw(window.0, Kind::Popup, heard().1).unwrap();
    drop(window);
    assert!(!panel.alive());
    assert_eq!(panel.hold_top(false, false, Duration::ZERO), None);
    let inner = Rc::downgrade(&panel.0.0);
    drop(panel);
    assert!(inner.upgrade().is_none());
}

#[test]
fn it_goes_where_it_is_told() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    panel.place(Pixels::new(-30000, -30000, 320, 44));
    assert_eq!(panel.frame(), Pixels::new(-30000, -30000, 320, 44));
    panel.move_to(Point { x: -31000, y: -30500 });
    assert_eq!(panel.frame(), Pixels::new(-31000, -30500, 320, 44));
}

#[test]
fn passing_clicks_through_can_be_turned_off_again() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    panel.pass_through(true);
    assert!(order::style(window.0).contains(WS_EX_TRANSPARENT));
    panel.pass_through(false);
    assert!(!order::style(window.0).contains(WS_EX_TRANSPARENT));
}

#[test]
fn glass_comes_and_goes_with_the_panel() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    let glazing = Glazing { liquid: false, dark: true };
    if panel.glass(Some(glazing)) {
        assert!(panel.glass(Some(Glazing { dark: false, ..glazing })));
        assert!(panel.0.0.glass.borrow().is_some());
    }
    assert!(panel.glass(None));
    assert!(panel.0.0.glass.borrow().is_none());
}

#[test]
fn a_region_can_be_read_back() {
    let window = Window::open();
    set_region(window.0, &[Pixels::new(0, 0, 5, 5), Pixels::new(10, 5, 5, 5)]);
    assert!(window.cut_at(4, 4) && window.cut_at(10, 5));
    assert!(!window.cut_at(5, 4) && !window.cut_at(4, 5));
}

#[test]
fn work_for_later_waits_for_the_message_loop_and_keeps_its_order() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    let before = panel.frame();
    panel.soon(|panel| panel.place(Pixels::new(-30000, -30000, 320, 44)));
    panel.soon(|panel| panel.soon(|panel| panel.move_to(Point { x: -31000, y: -30500 })));
    assert_eq!(panel.frame(), before);
    pump();
    assert_eq!(panel.frame(), Pixels::new(-31000, -30500, 320, 44));

    let inner = Rc::downgrade(&panel.0.0);
    panel.soon(|_| panic!("the window is gone"));
    drop(panel);
    drop(window);
    assert!(inner.upgrade().is_none());
}

#[test]
fn a_window_with_borders_is_placed_by_its_picture() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Popup, heard().1).unwrap();
    unsafe { SetWindowLongPtrW(window.0, GWL_STYLE, WS_OVERLAPPEDWINDOW.0 as isize) };
    drop(unsafe { SetWindowPos(window.0, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) });
    let wanted = Pixels::new(-30000, -30000, 475, 699);
    panel.fit(wanted);
    assert_eq!(panel.inside(), wanted);
    let outer = panel.frame();
    assert!(outer.width() > 475 && outer.height() > 699, "{outer:?}");
}

#[test]
fn passing_clicks_through_keeps_the_cut_and_everything_else() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Island, heard().1).unwrap();
    pump();
    panel.outline(&[Outline { width: 40.0, height: 20.0, ..Outline::default() }]);
    let (before, inside, outside) = (order::style(window.0), window.cut_at(5, 5), window.cut_at(150, 80));
    for _ in 0..3 {
        panel.pass_through(true);
        assert!(panel.visible() == unsafe { IsWindowVisible(window.0) }.as_bool() && order::is_topmost(window.0));
        assert_eq!((window.cut_at(5, 5), window.cut_at(150, 80)), (inside, outside));
        panel.pass_through(false);
        assert_eq!(order::style(window.0), before);
    }
}

#[test]
fn a_pin_takes_the_keyboard_by_a_click_and_stays_out_of_the_taskbar() {
    let window = Window::open();
    let panel = Panel::adopt_raw(window.0, Kind::Pin, heard().1).unwrap();
    pump();
    let quiet = |style: WINDOW_EX_STYLE| style.contains(WS_EX_NOACTIVATE);
    let style = order::style(window.0);
    assert!(style.contains(WS_EX_TOOLWINDOW | WS_EX_TOPMOST) && !quiet(style) && !style.contains(WS_EX_APPWINDOW));
    assert_eq!(window.send(WM_MOUSEACTIVATE, 0).0, MA_ACTIVATE as isize);
    panel.0.0.typing.set(true);
    window.send(WM_ACTIVATE, 0);
    assert!(!panel.0.0.typing.get() && !quiet(order::style(window.0)));
}

#[test]
fn a_pin_has_no_frame_of_the_system_around_it() {
    let window = Window::open();
    unsafe { SetWindowLongPtrW(window.0, GWL_STYLE, (WS_CAPTION | WS_CLIPSIBLINGS | WS_VISIBLE).0 as isize) };
    let panel = Panel::adopt_raw(window.0, Kind::Pin, heard().1).unwrap();
    pump();
    let style = WINDOW_STYLE(unsafe { GetWindowLongPtrW(window.0, GWL_STYLE) } as u32);
    assert!(style.contains(WS_POPUP | WS_CLIPSIBLINGS | WS_VISIBLE) && !style.contains(WS_BORDER) && !style.contains(WS_DLGFRAME));
    assert_eq!(panel.inside(), panel.frame());
}

#[test]
fn a_strip_sits_on_its_bar_and_can_leave_it() {
    let (bar, strip) = (Window::open(), Window::open());
    let panel = Panel::adopt_raw(strip.0, Kind::Taskbar, Rc::new(|_| {})).unwrap();
    let owner = || unsafe { GetWindow(strip.0, GW_OWNER) }.ok().filter(|owner| !owner.is_invalid());
    panel.sit_on(Some(bar.0.0 as isize));
    assert_eq!(owner(), Some(bar.0));
    assert!(order::style(strip.0).contains(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW));
    panel.sit_on(None);
    assert_eq!(owner(), None);
}

#[test]
fn a_label_sits_right_above_its_window_and_never_on_top_of_everything() {
    let (target, other, label) = (Window::open(), Window::open(), Window::open());
    let panel = Panel::adopt_raw(label.0, Kind::Label, heard().1).unwrap();
    pump();
    let lift = |window: HWND| drop(unsafe { SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) });
    for front in [other.0, target.0] {
        lift(front);
        panel.sit_over(target.0.0 as usize as u64);
        assert_eq!(unsafe { GetWindow(target.0, GW_HWNDPREV) }.unwrap(), label.0);
        assert!(!order::is_topmost(label.0));
    }
}

#[test]
fn turning_off_topmost_sends_only_the_island_to_the_bottom() {
    let is_below = |low: HWND, high: HWND| {
        std::iter::successors(Some(high), |at| unsafe { GetWindow(*at, GW_HWNDNEXT) }.ok().filter(|found| !found.is_invalid()))
            .skip(1)
            .take(1024)
            .any(|below| below == low)
    };
    let (behind, popup, island) = (Window::open(), Window::open(), Window::open());
    let popup_panel = Panel::adopt_raw(popup.0, Kind::Popup, heard().1).unwrap();
    let island_panel = Panel::adopt_raw(island.0, Kind::Island, heard().1).unwrap();
    pump();
    assert!(popup_panel.topmost(false));
    assert!(!order::is_topmost(popup.0));
    assert!(is_below(behind.0, popup.0));
    assert!(island_panel.topmost(false));
    assert!(!order::is_topmost(island.0));
    assert!(is_below(island.0, behind.0));
}

#[test]
fn a_normal_window_activates_stays_in_the_taskbar_and_keeps_its_frame() {
    let window = Window::open();
    unsafe { SetWindowLongPtrW(window.0, GWL_STYLE, WS_OVERLAPPEDWINDOW.0 as isize) };
    let panel = Panel::adopt_raw(window.0, Kind::Normal, heard().1).unwrap();
    pump();
    let style = order::style(window.0);
    assert!(style.contains(WS_EX_APPWINDOW));
    assert!(!style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_NOACTIVATE) && !order::is_topmost(window.0));
    let plain = WINDOW_STYLE(unsafe { GetWindowLongPtrW(window.0, GWL_STYLE) } as u32);
    assert!(plain.contains(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU));
    assert_ne!(panel.frame(), panel.inside());
    assert_eq!(window.send(WM_MOUSEACTIVATE, 0).0, MA_ACTIVATE as isize);
    panel.0.0.typing.set(true);
    window.send(WM_ACTIVATE, WA_INACTIVE as usize);
    assert!(!order::style(window.0).contains(WS_EX_NOACTIVATE));
}

#[test]
fn handing_the_keyboard_between_panels_keeps_the_original_lender() {
    let (origin, first_window, second_window) = (Window::open(), Window::open(), Window::open());
    let first = Panel::adopt_raw(first_window.0, Kind::Popup, heard().1).unwrap();
    let second = Panel::adopt_raw(second_window.0, Kind::Popup, heard().1).unwrap();
    pump();

    let lender = origin.0.0 as isize;
    first.0.0.prepare_to_type();
    first.0.0.borrowed.borrow_mut().note(Reason::Asked, Some(lender));

    assert!(!second.0.0.transfer_keyboard(&first.0.0, Reason::Asked, None, |_| false));
    assert_eq!(first.lender(), Some(lender));
    assert_eq!(second.lender(), None);
    assert!(order::style(second_window.0).contains(WS_EX_NOACTIVATE));

    assert!(second.0.0.transfer_keyboard(&first.0.0, Reason::Asked, None, |_| true));
    assert_eq!(first.lender(), None);
    assert!(!first.0.0.typing.get() && order::style(first_window.0).contains(WS_EX_NOACTIVATE));
    assert_eq!(second.lender(), Some(lender));
    assert!(second.0.0.typing.get() && !order::style(second_window.0).contains(WS_EX_NOACTIVATE));
}
