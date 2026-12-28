use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
};

use app_system_base::{
    OsResultExt, Result,
    subscription::Subscription,
    window::Messages,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentProcessId,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
            KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN,
            VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetForegroundWindow, GetWindowThreadProcessId, HC_ACTION, HHOOK,
            KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
            WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_SYSKEYDOWN,
        },
    },
};

use super::{
    Accelerator, OnPress, OnRecorded,
    numpad::{Event, Numpad},
    parse::{ALT, CONTROL, SHIFT, WIN},
    rule::{Keys, Out, Step},
};

const DISPATCH: u32 = WM_APP + 0x10;
const MASK_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

#[derive(Default)]
struct State {
    keys: Keys,
    numpad: Numpad,
    claims: Vec<(u64, OnPress)>,
    recorder: Option<(u64, OnRecorded)>,
    outbox: VecDeque<Out>,
    last: u64,
}

struct Shared {
    window: isize,
    state: Mutex<State>,
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}

struct Active {
    shared: Arc<Shared>,
    _hook: Mutex<Subscription>,
    _dispatch: Mutex<Subscription>,
}

#[derive(Default)]
pub struct Hook {
    messages: Messages,
    active: Mutex<Weak<Active>>,
}

impl Hook {
    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        self.messages.is_running()
    }

    pub fn claim(&self, accelerator: Accelerator, on: OnPress) -> Result<Subscription> {
        let active = self.open()?;
        let id = {
            let mut state = lock(&active.shared.state);
            state.last += 1;
            let id = state.last;
            state.keys.claims.push((id, accelerator));
            state.claims.push((id, on));
            id
        };
        Ok(Subscription::new(move || {
            let removed = {
                let mut state = lock(&active.shared.state);
                state.keys.claims.retain(|claim| claim.0 != id);
                let at = state.claims.iter().position(|claim| claim.0 == id);
                at.map(|at| state.claims.remove(at))
            };
            drop(removed);
            drop(active);
        }))
    }

    pub fn record(&self, done: OnRecorded) -> Result<Subscription> {
        let active = self.open()?;
        let id = {
            let mut state = lock(&active.shared.state);
            state.last += 1;
            let id = state.last;
            state.keys.recording = true;
            state.recorder = Some((id, done));
            id
        };
        Ok(Subscription::new(move || {
            let removed = {
                let mut state = lock(&active.shared.state);
                let mine = state
                    .recorder
                    .as_ref()
                    .is_some_and(|recorder| recorder.0 == id);
                if mine {
                    state.keys.recording = false;
                    state.recorder.take()
                } else {
                    None
                }
            };
            drop(removed);
            drop(active);
        }))
    }

    fn open(&self) -> Result<Arc<Active>> {
        let mut current = lock(&self.active);
        if let Some(active) = current.upgrade() {
            return Ok(active);
        }
        let window = self.messages.open()?;
        let shared = Arc::new(Shared {
            window: window.handle().0 as isize,
            state: Mutex::default(),
        });
        let theirs = Arc::clone(&shared);
        let dispatch = window.listen(DISPATCH, move |_| {
            deliver(&theirs);
            Some(LRESULT(0))
        });
        let theirs = Arc::clone(&shared);
        let hook = window.register(
            move |_| {
                let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0) }.os()?;
                CURRENT.with(|current| current.borrow_mut().replace(theirs));
                Ok(hook.0 as isize)
            },
            |_, hook| {
                let _ = unsafe { UnhookWindowsHookEx(HHOOK(hook as *mut _)) };
                CURRENT.with(|current| current.borrow_mut().take());
            },
        )?;
        let active = Arc::new(Active {
            shared,
            _hook: Mutex::new(hook),
            _dispatch: Mutex::new(dispatch),
        });
        *current = Arc::downgrade(&active);
        Ok(active)
    }
}

fn deliver(shared: &Shared) {
    loop {
        let Some(out) = lock(&shared.state).outbox.pop_front() else {
            break;
        };
        match out {
            Out::Claim(id, press) => {
                let on = lock(&shared.state)
                    .claims
                    .iter()
                    .find(|claim| claim.0 == id)
                    .map(|claim| Arc::clone(&claim.1));
                if let Some(on) = on {
                    on(press);
                }
            }
            Out::Recorded(accelerator) => {
                let recorder = lock(&shared.state).recorder.take();
                if let Some((_, done)) = recorder {
                    done(accelerator);
                }
            }
        }
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(i32::from(key.0)) } as u16 & 0x8000) != 0
}

fn modifiers() -> u32 {
    let held = |flag, down: bool| if down { flag } else { 0 };
    held(CONTROL, is_down(VK_CONTROL))
        | held(ALT, is_down(VK_MENU))
        | held(SHIFT, is_down(VK_SHIFT))
        | held(WIN, is_down(VK_LWIN) || is_down(VK_RWIN))
}

fn in_front() -> bool {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return false;
    }
    let mut process = 0u32;
    unsafe { GetWindowThreadProcessId(foreground, Some(&mut process)) };
    process == unsafe { GetCurrentProcessId() }
}

fn key_input(flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: MASK_KEY,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn handle(shared: &Shared, event: &Event) -> bool {
    let step: Step = {
        let mut state = lock(&shared.state);
        let State { keys, numpad, .. } = &mut *state;
        let held = modifiers();
        let translated = numpad.translate(event, |key| {
            !keys.recording && keys.claims.iter().any(|(_, claim)| claim.key == key && claim.modifiers == held | SHIFT)
        });
        match translated {
            Some(key) => keys.step(key, event.pressed, held | SHIFT, in_front()),
            None => keys.step(event.key, event.pressed, held, in_front()),
        }
    };
    if step.mask {
        let inputs = [key_input(KEYBD_EVENT_FLAGS(0)), key_input(KEYEVENTF_KEYUP)];
        unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    }
    if !step.out.is_empty() {
        lock(&shared.state).outbox.extend(step.out);
        let window = HWND(shared.window as *mut _);
        let _ = unsafe { PostMessageW(Some(window), DISPATCH, WPARAM(0), LPARAM(0)) };
    }
    step.swallow
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let injected = event.flags.0 & LLKHF_INJECTED.0 != 0;
        let seen = Event {
            key: event.vkCode,
            scan: event.scanCode,
            extended: event.flags.0 & LLKHF_EXTENDED.0 != 0,
            pressed: matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
        };
        if !injected {
            let shared = CURRENT.with(|current| current.borrow().clone());
            if shared.is_some_and(|shared| handle(&shared, &seen)) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
