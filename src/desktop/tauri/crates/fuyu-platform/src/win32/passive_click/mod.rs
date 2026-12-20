mod dispatch;
mod state;
#[cfg(test)]
mod tests;

use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    thread,
    time::Instant,
};
use windows::Win32::{
    Foundation::{E_FAIL, HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT},
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetAncestor, GetMessageW, KillTimer, PeekMessageW,
            PostThreadMessageW, SetTimer, SetWindowsHookExW, TranslateMessage,
            UnhookWindowsHookEx, GA_ROOT, HC_ACTION, HHOOK, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT,
            PM_NOREMOVE, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_QUIT, WM_TIMER,
            WM_USER,
        },
    },
};

use super::window;
use dispatch::{ClickDispatcher, ClickHandler};
pub use state::{ArmMode, PassiveClick};
use state::{
    ArmPlan, ClientHit, DisarmPlan, DrainPollOutcome, HookController, Modifiers, MouseInput,
    MouseOutcome, DRAIN_POLL_INTERVAL,
};

const DRAIN_MESSAGE: u32 = WM_APP + 0x74;
const CANCEL_DRAIN_MESSAGE: u32 = WM_APP + 0x75;
const REINSTALL_MESSAGE: u32 = WM_APP + 0x76;

type ProtectFn = fn(isize) -> bool;

struct ActiveHook {
    thread_id: u32,
    alive: Arc<AtomicBool>,
}

struct ThreadExitGuard {
    generation: u64,
    alive: Arc<AtomicBool>,
}

impl Drop for ThreadExitGuard {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        let became_idle = {
            let mut controller = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
            let cleared = controller.on_thread_exit(self.generation);
            sync_mirrors(&controller);
            cleared && controller.is_idle()
        };
        if became_idle {
            DISPATCHER.clear_for(self.generation);
        }
    }
}

static LIFECYCLE: Mutex<Option<ActiveHook>> = Mutex::new(None);
static CONTROLLER: Mutex<HookController> = Mutex::new(HookController::new());
static DISPATCHER: ClickDispatcher = ClickDispatcher::new();
static ACTIVE_GENERATION: AtomicU64 = AtomicU64::new(0);
static TARGET_WINDOW: AtomicIsize = AtomicIsize::new(0);
static HAS_PENDING_DOWN: AtomicBool = AtomicBool::new(false);
static PROTECT_FN: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static THREAD_GENERATION: Cell<u64> = const { Cell::new(0) };
}

fn sync_mirrors(controller: &HookController) {
    ACTIVE_GENERATION.store(controller.active_generation(), Ordering::Release);
    TARGET_WINDOW.store(controller.armed_target(), Ordering::Release);
    HAS_PENDING_DOWN.store(controller.has_pending_down(), Ordering::Release);
}

fn ensure_dispatcher(generation: u64, handler: ClickHandler) -> windows::core::Result<()> {
    DISPATCHER
        .ensure(generation, handler)
        .map_err(|_| windows::core::Error::from(E_FAIL))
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

fn apply_mouse_input(generation: u64, input: MouseInput) -> MouseOutcome {
    let mut controller = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    let outcome = controller.handle_mouse_event(generation, input, Instant::now());
    sync_mirrors(&controller);
    outcome
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let generation = THREAD_GENERATION.get();
        if generation != 0 && generation == ACTIVE_GENERATION.load(Ordering::Acquire) {
            let message = wparam.0 as u32;
            if message == WM_LBUTTONUP {
                if HAS_PENDING_DOWN.load(Ordering::Acquire) {
                    let event = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
                    let injected = event.flags & LLMHF_INJECTED != 0;
                    let input = MouseInput::LeftUp {
                        injected,
                        screen_x: event.pt.x,
                        screen_y: event.pt.y,
                        modifiers: Modifiers {
                            shift: is_down(VK_SHIFT),
                            ctrl: is_down(VK_CONTROL),
                            alt: is_down(VK_MENU),
                        },
                    };
                    match apply_mouse_input(generation, input) {
                        MouseOutcome::SwallowUp {
                            emit,
                            quit_hook,
                            reinstall_hook,
                        } => {
                            if let Some(click) = emit {
                                let _ = DISPATCHER.dispatch(click);
                            }
                            if quit_hook {
                                let _ = unsafe {
                                    PostThreadMessageW(
                                        GetCurrentThreadId(),
                                        WM_QUIT,
                                        WPARAM(0),
                                        LPARAM(0),
                                    )
                                };
                            } else if reinstall_hook {
                                let _ = unsafe {
                                    PostThreadMessageW(
                                        GetCurrentThreadId(),
                                        REINSTALL_MESSAGE,
                                        WPARAM(0),
                                        LPARAM(0),
                                    )
                                };
                            }
                            return LRESULT(1);
                        }
                        MouseOutcome::PassThroughReinstall => {
                            let _ = unsafe {
                                PostThreadMessageW(
                                    GetCurrentThreadId(),
                                    REINSTALL_MESSAGE,
                                    WPARAM(0),
                                    LPARAM(0),
                                )
                            };
                        }
                        MouseOutcome::PassThrough
                        | MouseOutcome::PassThroughQuit
                        | MouseOutcome::SwallowDown => {}
                    }
                }
            } else if message == WM_LBUTTONDOWN {
                let target_raw = TARGET_WINDOW.load(Ordering::Acquire);
                let has_pending = HAS_PENDING_DOWN.load(Ordering::Acquire);
                if target_raw != 0 || has_pending {
                    let event = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
                    let injected = event.flags & LLMHF_INJECTED != 0;
                    if !injected {
                        let (hit, foreground, foreground_is_target, should_protect) =
                            if target_raw != 0 {
                                let target = HWND(target_raw as *mut core::ffi::c_void);
                                if let Some((x, y, width, height)) =
                                    window::client_hit(target, event.pt.x, event.pt.y)
                                {
                                    let foreground = window::foreground_window();
                                    let foreground_is_target = !foreground.is_invalid()
                                        && (foreground == target
                                            || unsafe { GetAncestor(foreground, GA_ROOT) }
                                                == target);
                                    let should_protect = !foreground_is_target
                                        && read_protect_fn()
                                            .is_some_and(|protect| protect(foreground.0 as isize));
                                    (
                                        Some(ClientHit {
                                            x,
                                            y,
                                            width,
                                            height,
                                        }),
                                        foreground.0 as isize,
                                        foreground_is_target,
                                        should_protect,
                                    )
                                } else {
                                    (None, 0, false, false)
                                }
                            } else {
                                (None, 0, false, false)
                            };
                        if hit.is_some() || has_pending {
                            let input = MouseInput::LeftDown {
                                injected: false,
                                screen_x: event.pt.x,
                                screen_y: event.pt.y,
                                hit,
                                foreground,
                                foreground_is_target,
                                should_protect,
                            };
                            match apply_mouse_input(generation, input) {
                                MouseOutcome::SwallowDown => return LRESULT(1),
                                MouseOutcome::PassThroughQuit => {
                                    let _ = unsafe {
                                        PostThreadMessageW(
                                            GetCurrentThreadId(),
                                            WM_QUIT,
                                            WPARAM(0),
                                            LPARAM(0),
                                        )
                                    };
                                }
                                MouseOutcome::PassThroughReinstall => {
                                    let _ = unsafe {
                                        PostThreadMessageW(
                                            GetCurrentThreadId(),
                                            REINSTALL_MESSAGE,
                                            WPARAM(0),
                                            LPARAM(0),
                                        )
                                    };
                                }
                                MouseOutcome::PassThrough | MouseOutcome::SwallowUp { .. } => {}
                            }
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
    mode: ArmMode,
    should_protect: ProtectFn,
    on_click: impl Fn(PassiveClick) + Send + Sync + 'static,
) -> windows::core::Result<()> {
    if target.is_invalid() {
        disarm();
        return Ok(());
    }
    let mut active = LIFECYCLE.lock().unwrap_or_else(PoisonError::into_inner);
    let thread_alive = active
        .as_ref()
        .is_some_and(|hook| hook.alive.load(Ordering::Acquire));
    if !thread_alive {
        *active = None;
    }
    let handler: ClickHandler = Arc::new(on_click);
    let left_button_down = window::left_mouse_button_down();
    let plan = {
        let mut controller = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
        let plan = controller.arm(
            target.0 as isize,
            mode,
            thread_alive,
            Instant::now(),
            left_button_down,
        );
        sync_mirrors(&controller);
        plan
    };
    PROTECT_FN.store(should_protect as usize, Ordering::Release);
    match plan {
        ArmPlan::Reuse {
            generation,
            cancel_drain,
        } => {
            ensure_dispatcher(generation, handler)?;
            if cancel_drain {
                if let Some(hook) = active.as_ref() {
                    let _ = unsafe {
                        PostThreadMessageW(
                            hook.thread_id,
                            CANCEL_DRAIN_MESSAGE,
                            WPARAM(0),
                            LPARAM(0),
                        )
                    };
                }
            }
            Ok(())
        }
        ArmPlan::Spawn {
            generation,
            quit_previous,
        } => {
            if quit_previous {
                if let Some(previous) = active.take() {
                    let _ = unsafe {
                        PostThreadMessageW(previous.thread_id, WM_QUIT, WPARAM(0), LPARAM(0))
                    };
                }
            }
            if let Err(error) = ensure_dispatcher(generation, handler) {
                rollback_spawn(generation);
                return Err(error);
            }
            let alive = Arc::new(AtomicBool::new(true));
            let thread_alive_flag = Arc::clone(&alive);
            let (started_tx, started_rx) = mpsc::channel();
            let spawn_result = thread::Builder::new()
                .name("fuyu-passive-click".into())
                .spawn(move || run_hook_thread(generation, thread_alive_flag, &started_tx));
            if spawn_result.is_err() {
                rollback_spawn(generation);
                return Err(windows::core::Error::from(E_FAIL));
            }
            let thread_id = match started_rx.recv() {
                Ok(Ok(id)) => id,
                Ok(Err(error)) => {
                    rollback_spawn(generation);
                    return Err(error);
                }
                Err(_) => {
                    rollback_spawn(generation);
                    return Err(windows::core::Error::from(E_FAIL));
                }
            };
            *active = Some(ActiveHook { thread_id, alive });
            Ok(())
        }
    }
}

fn rollback_spawn(generation: u64) {
    let mut controller = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
    controller.on_spawn_failed(generation);
    sync_mirrors(&controller);
    drop(controller);
    DISPATCHER.clear_for(generation);
}

pub fn disarm() {
    let mut active = LIFECYCLE.lock().unwrap_or_else(PoisonError::into_inner);
    let plan = {
        let mut controller = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
        let plan = controller.disarm(Instant::now());
        sync_mirrors(&controller);
        plan
    };
    PROTECT_FN.store(0, Ordering::Release);
    DISPATCHER.clear();
    match plan {
        DisarmPlan::Noop => {
            if active
                .as_ref()
                .is_some_and(|hook| !hook.alive.load(Ordering::Acquire))
            {
                *active = None;
            }
        }
        DisarmPlan::QuitImmediately => {
            if let Some(hook) = active.take() {
                let _ = unsafe { PostThreadMessageW(hook.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
            }
        }
        DisarmPlan::WaitForUp => {
            if let Some(hook) = active.as_ref() {
                if hook.alive.load(Ordering::Acquire) {
                    let _ = unsafe {
                        PostThreadMessageW(hook.thread_id, DRAIN_MESSAGE, WPARAM(0), LPARAM(0))
                    };
                } else {
                    *active = None;
                }
            }
        }
    }
}

fn run_hook_thread(
    generation: u64,
    alive: Arc<AtomicBool>,
    started: &mpsc::Sender<windows::core::Result<u32>>,
) {
    let _guard = ThreadExitGuard { generation, alive };
    THREAD_GENERATION.set(generation);
    let mut message = MSG::default();
    let _ = unsafe { PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE) };
    let mut hook: HHOOK = match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) }
    {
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
    let mut drain_timer: usize = 0;
    let poll_ms = DRAIN_POLL_INTERVAL.as_millis().clamp(1, u32::MAX as u128) as u32;
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        if message.hwnd.is_invalid() && message.message == DRAIN_MESSAGE {
            if drain_timer == 0 {
                let (draining, same_gen) = {
                    let controller = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
                    (
                        controller.is_draining(generation),
                        controller.active_generation() == generation,
                    )
                };
                if draining {
                    drain_timer = unsafe { SetTimer(None, 0, poll_ms, None) };
                    if drain_timer == 0 {
                        break;
                    }
                } else if !same_gen {
                    break;
                }
            }
            continue;
        }
        if message.hwnd.is_invalid() && message.message == CANCEL_DRAIN_MESSAGE {
            if drain_timer != 0 {
                let _ = unsafe { KillTimer(None, drain_timer) };
                drain_timer = 0;
            }
            continue;
        }
        if message.hwnd.is_invalid()
            && message.message == WM_TIMER
            && drain_timer != 0
            && message.wParam.0 == drain_timer
        {
            let left_button_down = window::left_mouse_button_down();
            let outcome = {
                let mut controller = CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner);
                let outcome = controller.poll_drain(generation, Instant::now(), left_button_down);
                sync_mirrors(&controller);
                outcome
            };
            match outcome {
                DrainPollOutcome::KeepWaiting => {}
                DrainPollOutcome::StopTimer => {
                    let _ = unsafe { KillTimer(None, drain_timer) };
                    drain_timer = 0;
                }
                DrainPollOutcome::QuitHook => break,
            }
            continue;
        }
        if message.hwnd.is_invalid() && message.message == REINSTALL_MESSAGE {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
            match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) } {
                Ok(new_hook) => hook = new_hook,
                Err(_) => {
                    if drain_timer != 0 {
                        let _ = unsafe { KillTimer(None, drain_timer) };
                    }
                    return;
                }
            }
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    if drain_timer != 0 {
        let _ = unsafe { KillTimer(None, drain_timer) };
    }
    let _ = unsafe { UnhookWindowsHookEx(hook) };
}
