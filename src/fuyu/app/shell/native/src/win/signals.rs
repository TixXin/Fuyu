use std::{cell::Cell, rc::Rc};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Threading::SetProcessShutdownParameters},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Input::{GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEMOUSE, RegisterRawInputDevices},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

use super::screens::cursor;
use crate::{panel::{Moment, Press, Presses, Told}, screen::Point};

const CLASS: PCWSTR = w!("FuyuSignals");
const LEAVE_EARLY: u32 = 0x380;
const PAGE_DESKTOP: u16 = 1;
const USAGE_MOUSE: u16 = 2;
const PRESSES: u16 = (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN) as u16;

const COLOURS_CHANGED: PCWSTR = w!("ImmersiveColorSet");

const FRONT_CHANGED: u32 = WM_APP + 1;

thread_local! {
    static LISTENER: Cell<Option<HWND>> = const { Cell::new(None) };
}

type Listener = Rc<dyn Fn(u32, WPARAM, LPARAM)>;

pub struct Signals {
    window: HWND,
    front: HWINEVENTHOOK,
    told: *mut Listener,
    presses: Rc<Presses>,
}

fn pressed(input: LPARAM) -> bool {
    let (mut raw, mut size) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
    let read = unsafe { GetRawInputData(HRAWINPUT(input.0 as *mut _), RID_INPUT, Some((&raw mut raw).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32) };
    read != u32::MAX && read != 0 && raw.header.dwType == RIM_TYPEMOUSE.0 && unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags } & PRESSES != 0
}

unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if let Some(window) = LISTENER.get() {
        drop(unsafe { PostMessageW(Some(window), FRONT_CHANGED, WPARAM(0), LPARAM(0)) });
    }
}

fn is_about_comfort(action: usize, name: PCWSTR) -> bool {
    let actions = [SPI_SETCLIENTAREAANIMATION, SPI_SETHIGHCONTRAST].map(|action| action.0 as usize);
    actions.contains(&action) || !name.is_null() && unsafe { name.as_wide() == COLOURS_CHANGED.as_wide() }
}

fn moment(message: u32, w: WPARAM, l: LPARAM) -> Option<Moment> {
    match message {
        WM_DISPLAYCHANGE => Some(Moment::ScreensChanged),
        WM_SETTINGCHANGE if w.0 == SPI_SETWORKAREA.0 as usize => Some(Moment::ScreensChanged),
        WM_SETTINGCHANGE if is_about_comfort(w.0, PCWSTR(l.0 as *const u16)) => Some(Moment::ComfortChanged),
        WM_POWERBROADCAST if w.0 == PBT_APMRESUMEAUTOMATIC as usize => Some(Moment::Resumed),
        WM_QUERYENDSESSION => Some(Moment::SessionEnding),
        WM_ENDSESSION if w.0 == 0 => Some(Moment::SessionStays),
        WM_ENDSESSION => Some(Moment::SessionOver),
        WM_CLOSE => Some(Moment::AskedToClose),
        FRONT_CHANGED => Some(Moment::FrontChanged),
        _ => None,
    }
}

fn listener(told: Told, presses: Rc<Presses>) -> Listener {
    Rc::new(move |message, w, l| {
        if message == WM_INPUT {
            if let Some((watch, target)) = presses.current() && pressed(l) && let Some(at) = cursor() {
                told(watch.pressed(at, target));
            }
        } else if message == WM_ENDSESSION && w.0 != 0 && l.0 as u32 & ENDSESSION_CLOSEAPP != 0 {
            told(Moment::SessionOver);
            told(Moment::AskedToClose);
        } else if let Some(moment) = moment(message, w, l) {
            told(moment);
        }
    })
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let told = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Listener;
    if let Some(told) = unsafe { told.as_ref() } {
        Rc::clone(told)(message, w, l);
    }
    match message {
        WM_CLOSE => LRESULT(0),
        WM_QUERYENDSESSION => LRESULT(1),
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

impl Signals {
    pub fn listen(told: Told) -> std::io::Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() });
            let window = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
            let presses = Rc::new(Presses::new());
            let told = Box::into_raw(Box::new(listener(told, Rc::clone(&presses))));
            SetWindowLongPtrW(window, GWLP_USERDATA, told as isize);
            drop(SetProcessShutdownParameters(LEAVE_EARLY, 0));
            LISTENER.set(Some(window));
            let front = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
            Ok(Self { window, front, told, presses })
        }
    }

    pub fn follow_presses(&self, on: bool) -> bool {
        self.presses.follow(on, |watch| {
            let (flags, target) = if watch.is_some() { (RIDEV_INPUTSINK, self.window) } else { (RIDEV_REMOVE, HWND::default()) };
            let device = RAWINPUTDEVICE { usUsagePage: PAGE_DESKTOP, usUsage: USAGE_MOUSE, dwFlags: flags, hwndTarget: target };
            unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }.is_ok()
        })
    }

    pub fn retarget_presses(&self) {
        self.presses.retarget();
    }

    pub fn press_position(&self, press: Press) -> Option<Point> {
        self.presses.position(press)
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        self.follow_presses(false);
        LISTENER.set(None);
        unsafe {
            _ = UnhookWinEvent(self.front);
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            drop(DestroyWindow(self.window));
            drop(Box::from_raw(self.told));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn only_what_changes_the_looks_of_the_system_is_passed_on() {
        let heard = |action: usize, name: PCWSTR| moment(WM_SETTINGCHANGE, WPARAM(action), LPARAM(name.0 as isize));
        assert_eq!(heard(SPI_SETHIGHCONTRAST.0 as usize, PCWSTR::null()), Some(Moment::ComfortChanged));
        assert_eq!(heard(SPI_SETCLIENTAREAANIMATION.0 as usize, PCWSTR::null()), Some(Moment::ComfortChanged));
        assert_eq!(heard(0, w!("ImmersiveColorSet")), Some(Moment::ComfortChanged));
        assert_eq!(heard(0, w!("ImmersiveColor")), None);
        assert_eq!(heard(0, PCWSTR::null()), None);
    }

    #[test]
    fn the_hidden_window_passes_on_what_the_system_says() {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let ears = Rc::clone(&heard);
        let signals = Signals::listen(Rc::new(move |moment| ears.borrow_mut().push(moment))).unwrap();
        let send = |message, w, l| unsafe { SendMessageW(signals.window, message, Some(WPARAM(w)), Some(LPARAM(l))) };
        send(WM_DISPLAYCHANGE, 32, 0);
        send(WM_SETTINGCHANGE, SPI_SETWORKAREA.0 as usize, 0);
        send(WM_SETTINGCHANGE, 1, 0);
        assert_eq!(send(WM_QUERYENDSESSION, 0, 0), LRESULT(1));
        send(WM_ENDSESSION, 0, 0);
        send(WM_ENDSESSION, 1, ENDSESSION_CLOSEAPP as isize);
        send(WM_ENDSESSION, 1, 0);
        send(WM_CLOSE, 0, 0);
        send(FRONT_CHANGED, 0, 0);
        assert!(unsafe { IsWindow(Some(signals.window)) }.as_bool());
        assert_eq!(
            *heard.borrow(),
            [
                Moment::ScreensChanged,
                Moment::ScreensChanged,
                Moment::SessionEnding,
                Moment::SessionStays,
                Moment::SessionOver,
                Moment::AskedToClose,
                Moment::SessionOver,
                Moment::AskedToClose,
                Moment::FrontChanged,
            ]
        );
    }

    #[test]
    fn installer_end_session_finishes_synchronously_before_asking_to_close() {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let ears = Rc::clone(&heard);
        let signals = Signals::listen(Rc::new(move |moment| ears.borrow_mut().push(moment))).unwrap();
        let send = |w, l| unsafe { SendMessageW(signals.window, WM_ENDSESSION, Some(WPARAM(w)), Some(LPARAM(l))) };
        send(0, ENDSESSION_CLOSEAPP as isize);
        send(1, ENDSESSION_CLOSEAPP as isize);
        assert_eq!(*heard.borrow(), [Moment::SessionStays, Moment::SessionOver, Moment::AskedToClose]);
    }
}
