use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
    time::Duration,
};

use app_system_base::{
    Error, OsResultExt, Result,
    poll::Poller,
    subscription::Subscription,
    window::{Messages, Window},
};
use windows::{
    Win32::{
        Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, HWND},
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
            },
            WindowsAndMessaging::WM_HOTKEY,
        },
    },
    core::HRESULT,
};

use super::{Accelerator, Keyboard, OnPress, OnRecorded, Press, hook::Hook, numpad, parse::SHIFT, rule};

const RELEASE_POLL: Duration = Duration::from_millis(30);

#[derive(Default)]
pub struct System {
    messages: Arc<Messages>,
    hook: Hook,
    poller: Poller,
    last: AtomicI32,
}

impl System {
    pub fn new(messages: Arc<Messages>, poller: Poller) -> Self {
        Self {
            messages,
            poller,
            ..Self::default()
        }
    }

    fn register(&self, window: &Window, id: i32, accelerator: Accelerator) -> Result<Subscription> {
        window.register(move |handle: HWND| {
            let modifiers = HOT_KEY_MODIFIERS(accelerator.modifiers) | MOD_NOREPEAT;
            unsafe { RegisterHotKey(Some(handle), id, modifiers, accelerator.key) }.map_err(
                |error| {
                    if error.code() == HRESULT::from_win32(ERROR_HOTKEY_ALREADY_REGISTERED.0) {
                        Error::busy("another program holds that shortcut")
                    } else {
                        Err::<(), _>(error)
                            .os()
                            .err()
                            .unwrap_or_else(|| Error::failed("Windows refused the shortcut"))
                    }
                },
            )
        }, move |handle, ()| {
            let _ = unsafe { UnregisterHotKey(Some(handle), id) };
        })
    }
}

fn is_down(key: u32) -> bool {
    (unsafe { GetAsyncKeyState(key as i32) } as u16 & 0x8000) != 0
}

fn pressed(poller: &Poller, key: u32, on: OnPress) -> impl Fn() + Send + Sync + 'static {
    let poller = poller.clone();
    let down = Arc::new(AtomicBool::new(false));
    let watch = Mutex::new(None);
    move || {
        if down.swap(true, Ordering::SeqCst) {
            on(Press::Up);
        }
        on(Press::Down);
        let released = Arc::clone(&down);
        let on = Arc::clone(&on);
        let next = poller.add(RELEASE_POLL, move || {
            if is_down(key) {
                return Some(RELEASE_POLL);
            }
            if released.swap(false, Ordering::SeqCst) {
                on(Press::Up);
            }
            None
        });
        let previous = watch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(next);
        drop(previous);
    }
}

impl Keyboard for System {
    fn claim(&self, accelerator: Accelerator, force: bool, on: OnPress) -> Result<Subscription> {
        if force && rule::can_force(accelerator) {
            return self.hook.claim(accelerator, on);
        }
        let registered = self.hotkey(accelerator, Arc::clone(&on))?;
        let Some(key) = numpad::code(accelerator.key).filter(|_| accelerator.modifiers & SHIFT != 0) else {
            return Ok(registered);
        };
        let beside = self.hook.claim(Accelerator { key, ..accelerator }, on).ok();
        Ok(Subscription::new(move || drop((registered, beside))))
    }

    fn probe(&self, accelerator: Accelerator) -> Result<()> {
        self.hotkey(accelerator, Arc::new(|_| {})).map(drop)
    }

    fn record(&self, done: OnRecorded) -> Result<Subscription> {
        self.hook.record(done)
    }
}

impl System {
    fn hotkey(&self, accelerator: Accelerator, on: OnPress) -> Result<Subscription> {
        let window = self.messages.open()?;
        let id = self.last.fetch_add(1, Ordering::SeqCst) + 1;
        let press = pressed(&self.poller, accelerator.key, on);
        let listener = window.listen(WM_HOTKEY, move |message| {
            if message.wparam.0 == id as usize {
                press();
            }
            None
        });
        let registration = self.register(&window, id, accelerator)?;
        Ok(Subscription::new(move || {
            drop(listener);
            drop(registration);
        }))
    }
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::SendMessageW,
    };

    use super::*;

    #[test]
    fn a_shortcut_is_held_once_and_given_back() {
        let messages = Arc::new(Messages::default());
        let system = System::new(Arc::clone(&messages), Poller::default());
        let accelerator = Accelerator::parse("Ctrl+Alt+Shift+Win+F24").unwrap();
        let (give, take) = std::sync::mpsc::channel();
        let give = Mutex::new(give);
        let on: OnPress = Arc::new(move |press| {
            let _ = give.lock().map(|give| give.send(press));
        });
        let check_presses = || {
            let wait = Duration::from_secs(2);
            assert_eq!(take.recv_timeout(wait), Ok(Press::Down));
            assert_eq!(take.recv_timeout(wait), Ok(Press::Up));
        };
        if !crate::desktop::available("注册、占用和释放全局快捷键") {
            let press = pressed(&system.poller, accelerator.key, on);
            press();
            check_presses();
            return;
        }
        let claim = system.claim(accelerator, false, on).unwrap();
        let again = system.claim(accelerator, false, Arc::new(|_| {}));
        assert_eq!(again.err().map(|error| error.code), Some(Code::Busy));
        let window = messages.open().unwrap();
        unsafe { SendMessageW(window.handle(), WM_HOTKEY, Some(WPARAM(1)), Some(LPARAM(0))) };
        check_presses();
        drop(claim);
        let claim = system.claim(accelerator, false, Arc::new(|_| {})).unwrap();
        drop((claim, window));
        assert!(!messages.is_running());
    }

    #[test]
    fn the_keyboard_hook_runs_only_while_it_is_needed() {
        let system = System::default();
        let print_screen = Accelerator::parse("PrintScreen").unwrap();
        assert!(!system.hook.is_running());
        let claim = system.claim(print_screen, true, Arc::new(|_| {})).unwrap();
        let recording = system.record(Arc::new(|_| {})).unwrap();
        assert!(system.hook.is_running());
        drop(claim);
        assert!(system.hook.is_running());
        drop(recording);
        assert!(!system.hook.is_running());
    }
}
