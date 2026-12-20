use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    thread,
};
use windows::Win32::{
    Foundation::{E_FAIL, HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT},
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetAncestor, GetMessageW, PeekMessageW, PostThreadMessageW,
            SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, GA_ROOT, HC_ACTION, HHOOK,
            LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_QUIT, WM_USER,
        },
    },
};

use super::window;

const DISPATCH_MESSAGE: u32 = WM_APP + 0x74;

type ProtectFn = fn(isize) -> bool;
type ClickHandler = Arc<dyn Fn(PassiveClick) + Send + Sync + 'static>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassiveClick {
    pub foreground: isize,
    pub client_x: i32,
    pub client_y: i32,
    pub client_width: i32,
    pub client_height: i32,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickAction {
    PassThrough,
    SwallowDown,
    SwallowUp,
}

pub fn decide_mouse_event(
    message: u32,
    injected: bool,
    swallowing_up: bool,
    has_hit: bool,
    foreground_is_target: bool,
    should_protect: bool,
) -> ClickAction {
    if injected {
        return ClickAction::PassThrough;
    }
    if message == WM_LBUTTONUP {
        return if swallowing_up { ClickAction::SwallowUp } else { ClickAction::PassThrough };
    }
    if message == WM_LBUTTONDOWN && has_hit && !foreground_is_target && should_protect {
        return ClickAction::SwallowDown;
    }
    ClickAction::PassThrough
}

struct ActiveHook {
    thread_id: u32,
}

static HOOK_STATE: Mutex<Option<ActiveHook>> = Mutex::new(None);
static HOOK_GENERATION: AtomicU64 = AtomicU64::new(0);
static TARGET_WINDOW: AtomicIsize = AtomicIsize::new(0);
static SWALLOWING_UP: AtomicBool = AtomicBool::new(false);
static PROTECT_FN: AtomicUsize = AtomicUsize::new(0);
static DISPATCH_TX: Mutex<Option<mpsc::Sender<PassiveClick>>> = Mutex::new(None);
static ON_CLICK: Mutex<Option<ClickHandler>> = Mutex::new(None);

thread_local! {
    static THREAD_GENERATION: Cell<u64> = const { Cell::new(0) };
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(i32::from(key.0)) } as u16 & 0x8000) != 0
}

fn read_protect_fn() -> Option<ProtectFn> {
    let raw = PROTECT_FN.load(Ordering::Acquire);
    if raw == 0 {
        return None;
    }
    Some(unsafe { std::mem::transmute::<usize, ProtectFn>(raw) })
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && THREAD_GENERATION.get() == HOOK_GENERATION.load(Ordering::Acquire) {
        let message = wparam.0 as u32;
        if message == WM_LBUTTONDOWN || message == WM_LBUTTONUP {
            let event = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            let injected = event.flags & LLMHF_INJECTED != 0;
            if message == WM_LBUTTONUP {
                let action = decide_mouse_event(message, injected, SWALLOWING_UP.load(Ordering::SeqCst), false, false, false);
                if action == ClickAction::SwallowUp {
                    SWALLOWING_UP.store(false, Ordering::SeqCst);
                    return LRESULT(1);
                }
            } else if !injected {
                let target_raw = TARGET_WINDOW.load(Ordering::Acquire);
                if target_raw != 0 {
                    let target = HWND(target_raw as *mut core::ffi::c_void);
                    if let Some((client_x, client_y, client_width, client_height)) = window::client_hit(target, event.pt.x, event.pt.y) {
                        let foreground = window::foreground_window();
                        let foreground_is_target = !foreground.is_invalid()
                            && (foreground == target || unsafe { GetAncestor(foreground, GA_ROOT) } == target);
                        let should_protect = !foreground_is_target
                            && read_protect_fn().is_some_and(|protect| protect(foreground.0 as isize));
                        let action = decide_mouse_event(message, false, false, true, foreground_is_target, should_protect);
                        if action == ClickAction::SwallowDown {
                            SWALLOWING_UP.store(true, Ordering::SeqCst);
                            let click = PassiveClick {
                                foreground: foreground.0 as isize,
                                client_x,
                                client_y,
                                client_width,
                                client_height,
                                shift: is_down(VK_SHIFT),
                                ctrl: is_down(VK_CONTROL),
                                alt: is_down(VK_MENU),
                            };
                            if let Ok(guard) = DISPATCH_TX.try_lock() {
                                if let Some(sender) = guard.as_ref() {
                                    let _ = sender.send(click);
                                }
                            }
                            let _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), DISPATCH_MESSAGE, WPARAM(0), LPARAM(0)) };
                            return LRESULT(1);
                        }
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub fn arm(
    target: HWND,
    should_protect: ProtectFn,
    on_click: impl Fn(PassiveClick) + Send + Sync + 'static,
) -> windows::core::Result<()> {
    if target.is_invalid() {
        disarm();
        return Ok(());
    }
    let mut state = HOOK_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    TARGET_WINDOW.store(target.0 as isize, Ordering::Release);
    PROTECT_FN.store(should_protect as usize, Ordering::Release);
    *ON_CLICK.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(on_click));
    if state.is_some() {
        return Ok(());
    }
    let generation = HOOK_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let (click_tx, click_rx) = mpsc::channel();
    *DISPATCH_TX.lock().unwrap_or_else(PoisonError::into_inner) = Some(click_tx);
    let (started_tx, started_rx) = mpsc::channel();
    thread::Builder::new()
        .name("fuyu-passive-click".into())
        .spawn(move || run_hook_thread(generation, click_rx, &started_tx))
        .map_err(|_| windows::core::Error::from(E_FAIL))?;
    let thread_id = started_rx.recv().map_err(|_| windows::core::Error::from(E_FAIL))??;
    *state = Some(ActiveHook { thread_id });
    Ok(())
}

pub fn disarm() {
    let active = {
        let mut state = HOOK_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        HOOK_GENERATION.fetch_add(1, Ordering::AcqRel);
        TARGET_WINDOW.store(0, Ordering::Release);
        SWALLOWING_UP.store(false, Ordering::SeqCst);
        PROTECT_FN.store(0, Ordering::Release);
        *ON_CLICK.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *DISPATCH_TX.lock().unwrap_or_else(PoisonError::into_inner) = None;
        state.take()
    };
    if let Some(active) = active {
        let _ = unsafe { PostThreadMessageW(active.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn run_hook_thread(
    generation: u64,
    clicks: mpsc::Receiver<PassiveClick>,
    started: &mpsc::Sender<windows::core::Result<u32>>,
) {
    THREAD_GENERATION.set(generation);
    let mut message = MSG::default();
    let _ = unsafe { PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE) };
    let hook: HHOOK = match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) } {
        Ok(hook) => hook,
        Err(error) => {
            let _ = started.send(Err(error));
            return;
        }
    };
    let thread_id = unsafe { GetCurrentThreadId() };
    if started.send(Ok(thread_id)).is_err() {
        let _ = unsafe { UnhookWindowsHookEx(hook) };
        return;
    }
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        if message.hwnd.is_invalid() && message.message == DISPATCH_MESSAGE {
            while let Ok(click) = clicks.try_recv() {
                let handler = ON_CLICK.lock().unwrap_or_else(PoisonError::into_inner).clone();
                if let Some(handler) = handler {
                    handler(click);
                }
            }
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let _ = unsafe { UnhookWindowsHookEx(hook) };
}

#[cfg(test)]
mod tests {
    use super::{decide_mouse_event, ClickAction};
    use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN};

    #[test]
    fn protected_clicks_on_target_swallow_down_and_matching_up() {
        assert_eq!(decide_mouse_event(WM_LBUTTONDOWN, false, false, true, false, true), ClickAction::SwallowDown);
        assert_eq!(decide_mouse_event(WM_LBUTTONUP, false, true, false, false, false), ClickAction::SwallowUp);
        assert_eq!(decide_mouse_event(WM_LBUTTONUP, false, false, true, false, true), ClickAction::PassThrough);
    }

    #[test]
    fn ordinary_foreground_or_self_foreground_or_outside_clicks_pass_through() {
        assert_eq!(decide_mouse_event(WM_LBUTTONDOWN, false, false, true, false, false), ClickAction::PassThrough);
        assert_eq!(decide_mouse_event(WM_LBUTTONDOWN, false, false, true, true, true), ClickAction::PassThrough);
        assert_eq!(decide_mouse_event(WM_LBUTTONDOWN, false, false, false, false, true), ClickAction::PassThrough);
        assert_eq!(decide_mouse_event(WM_LBUTTONDOWN, true, false, true, false, true), ClickAction::PassThrough);
        assert_eq!(decide_mouse_event(WM_MOUSEMOVE, false, false, true, false, true), ClickAction::PassThrough);
        assert_eq!(decide_mouse_event(WM_MOUSEWHEEL, false, false, true, false, true), ClickAction::PassThrough);
        assert_eq!(decide_mouse_event(WM_RBUTTONDOWN, false, false, true, false, true), ClickAction::PassThrough);
    }
}
