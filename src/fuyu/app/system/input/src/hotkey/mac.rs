use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use app_system_base::{
    Error, Result,
    main_thread::{MainThread, on_main},
    subscription::Subscription,
};
use block2::RcBlock;
use global_hotkey::{
    Error as HotkeyError, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use objc2::{
    MainThreadMarker,
    rc::Retained,
    runtime::AnyObject,
};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};

use super::{
    Accelerator, Keyboard, OnPress, OnRecorded, Press,
    parse::{ALT, CONTROL, KEY_ESCAPE, KEY_PRINT_SCREEN, KEY_SPACE, SHIFT, WIN, stands_alone},
};

const PATIENCE: Duration = Duration::from_secs(5);

const LETTERS: [Code; 26] = [
    Code::KeyA,
    Code::KeyB,
    Code::KeyC,
    Code::KeyD,
    Code::KeyE,
    Code::KeyF,
    Code::KeyG,
    Code::KeyH,
    Code::KeyI,
    Code::KeyJ,
    Code::KeyK,
    Code::KeyL,
    Code::KeyM,
    Code::KeyN,
    Code::KeyO,
    Code::KeyP,
    Code::KeyQ,
    Code::KeyR,
    Code::KeyS,
    Code::KeyT,
    Code::KeyU,
    Code::KeyV,
    Code::KeyW,
    Code::KeyX,
    Code::KeyY,
    Code::KeyZ,
];
const DIGITS: [Code; 10] = [
    Code::Digit0,
    Code::Digit1,
    Code::Digit2,
    Code::Digit3,
    Code::Digit4,
    Code::Digit5,
    Code::Digit6,
    Code::Digit7,
    Code::Digit8,
    Code::Digit9,
];
const FUNCTIONS: [Code; 20] = [
    Code::F1,
    Code::F2,
    Code::F3,
    Code::F4,
    Code::F5,
    Code::F6,
    Code::F7,
    Code::F8,
    Code::F9,
    Code::F10,
    Code::F11,
    Code::F12,
    Code::F13,
    Code::F14,
    Code::F15,
    Code::F16,
    Code::F17,
    Code::F18,
    Code::F19,
    Code::F20,
];

const MAC_TO_VIRTUAL: [(u16, u32); 69] = [
    (0, b'A' as u32),
    (11, b'B' as u32),
    (8, b'C' as u32),
    (2, b'D' as u32),
    (14, b'E' as u32),
    (3, b'F' as u32),
    (5, b'G' as u32),
    (4, b'H' as u32),
    (34, b'I' as u32),
    (38, b'J' as u32),
    (40, b'K' as u32),
    (37, b'L' as u32),
    (46, b'M' as u32),
    (45, b'N' as u32),
    (31, b'O' as u32),
    (35, b'P' as u32),
    (12, b'Q' as u32),
    (15, b'R' as u32),
    (1, b'S' as u32),
    (17, b'T' as u32),
    (32, b'U' as u32),
    (9, b'V' as u32),
    (13, b'W' as u32),
    (7, b'X' as u32),
    (16, b'Y' as u32),
    (6, b'Z' as u32),
    (29, b'0' as u32),
    (18, b'1' as u32),
    (19, b'2' as u32),
    (20, b'3' as u32),
    (21, b'4' as u32),
    (23, b'5' as u32),
    (22, b'6' as u32),
    (26, b'7' as u32),
    (28, b'8' as u32),
    (25, b'9' as u32),
    (122, 0x70),
    (120, 0x71),
    (99, 0x72),
    (118, 0x73),
    (96, 0x74),
    (97, 0x75),
    (98, 0x76),
    (100, 0x77),
    (101, 0x78),
    (109, 0x79),
    (103, 0x7A),
    (111, 0x7B),
    (105, 0x7C),
    (107, 0x7D),
    (113, 0x7E),
    (106, 0x7F),
    (64, 0x80),
    (79, 0x81),
    (80, 0x82),
    (90, 0x83),
    (53, KEY_ESCAPE),
    (48, 0x09),
    (36, 0x0D),
    (49, KEY_SPACE),
    (51, 0x08),
    (117, 0x2E),
    (114, 0x2D),
    (115, 0x24),
    (119, 0x23),
    (116, 0x21),
    (121, 0x22),
    (126, 0x26),
    (125, 0x28),
];

const MAC_ARROWS: [(u16, u32); 2] = [(123, 0x25), (124, 0x27)];

type Handlers = Arc<Mutex<HashMap<u32, (u64, OnPress)>>>;

thread_local! {
    static MANAGER: RefCell<Option<GlobalHotKeyManager>> = const { RefCell::new(None) };
}

fn with_manager(
    action: impl FnOnce(&GlobalHotKeyManager) -> std::result::Result<(), HotkeyError>,
) -> Result<()> {
    MANAGER.with(|cell| {
        let mut slot = cell.borrow_mut();
        let manager = match slot.take() {
            Some(manager) => manager,
            None => GlobalHotKeyManager::new().map_err(|error| Error::failed(error.to_string()))?,
        };
        let done = action(&manager).map_err(|error| match error {
            HotkeyError::AlreadyRegistered(_) => Error::busy("that shortcut is already in use"),
            other => Error::failed(other.to_string()),
        });
        *slot = Some(manager);
        done
    })
}

fn key_code(code: u32) -> Option<Code> {
    let offset = |base: u32| usize::try_from(code - base).ok();
    Some(match code {
        0x41..=0x5A => LETTERS[offset(0x41)?],
        0x30..=0x39 => DIGITS[offset(0x30)?],
        0x70..=0x83 => FUNCTIONS[offset(0x70)?],
        KEY_ESCAPE => Code::Escape,
        0x09 => Code::Tab,
        0x0D => Code::Enter,
        KEY_SPACE => Code::Space,
        0x08 => Code::Backspace,
        0x2E => Code::Delete,
        0x2D => Code::Insert,
        0x24 => Code::Home,
        0x23 => Code::End,
        0x21 => Code::PageUp,
        0x22 => Code::PageDown,
        0x26 => Code::ArrowUp,
        0x28 => Code::ArrowDown,
        0x25 => Code::ArrowLeft,
        0x27 => Code::ArrowRight,
        KEY_PRINT_SCREEN => Code::PrintScreen,
        _ => return None,
    })
}

fn to_hotkey(accelerator: Accelerator) -> Option<HotKey> {
    let mut modifiers = Modifiers::empty();
    for (flag, modifier) in [
        (CONTROL, Modifiers::CONTROL),
        (ALT, Modifiers::ALT),
        (SHIFT, Modifiers::SHIFT),
        (WIN, Modifiers::META),
    ] {
        if accelerator.modifiers & flag != 0 {
            modifiers |= modifier;
        }
    }
    Some(HotKey::new(
        (!modifiers.is_empty()).then_some(modifiers),
        key_code(accelerator.key)?,
    ))
}

fn mac_key_code(code: u16) -> Option<u32> {
    MAC_TO_VIRTUAL
        .iter()
        .chain(MAC_ARROWS.iter())
        .find(|(mac, _)| *mac == code)
        .map(|(_, virtual_key)| *virtual_key)
}

fn modifiers_from_mac(flags: NSEventModifierFlags) -> u32 {
    let mut out = 0;
    if flags.contains(NSEventModifierFlags::Control) {
        out |= CONTROL;
    }
    if flags.contains(NSEventModifierFlags::Option) {
        out |= ALT;
    }
    if flags.contains(NSEventModifierFlags::Shift) {
        out |= SHIFT;
    }
    if flags.contains(NSEventModifierFlags::Command) {
        out |= WIN;
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordStep {
    Ignore,
    Cancel,
    Recorded(Accelerator),
}

fn record_step(key_code: u16, flags: NSEventModifierFlags) -> RecordStep {
    let Some(key) = mac_key_code(key_code) else {
        return RecordStep::Ignore;
    };
    let modifiers = modifiers_from_mac(flags);
    if key == KEY_ESCAPE && modifiers == 0 {
        return RecordStep::Cancel;
    }
    if modifiers == SHIFT && !stands_alone(key) {
        return RecordStep::Ignore;
    }
    match Accelerator::from_pressed(modifiers, key) {
        Some(accelerator) => RecordStep::Recorded(accelerator),
        None => RecordStep::Ignore,
    }
}

struct SendMonitor(Retained<AnyObject>);

unsafe impl Send for SendMonitor {}

impl SendMonitor {
    fn remove(self) {
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}

fn run_on_main<R: Send + 'static>(
    main: &MainThread,
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<R> {
    if MainThreadMarker::new().is_some() {
        Ok(work())
    } else {
        on_main(main, PATIENCE, work)
    }
}

fn dispatch_on_main(main: &MainThread, work: impl FnOnce() + Send + 'static) {
    if MainThreadMarker::new().is_some() {
        work();
    } else {
        main(Box::new(work));
    }
}

pub struct System {
    main: MainThread,
    handlers: Handlers,
    next_token: AtomicU64,
}

impl System {
    pub fn new(main: MainThread) -> Self {
        let handlers = Handlers::default();
        let theirs = Arc::clone(&handlers);
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            let on = theirs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&event.id())
                .map(|(_, on)| Arc::clone(on));
            if let Some(on) = on {
                on(match event.state() {
                    HotKeyState::Pressed => Press::Down,
                    HotKeyState::Released => Press::Up,
                });
            }
        }));
        Self {
            main,
            handlers,
            next_token: AtomicU64::new(1),
        }
    }
}

impl Keyboard for System {
    fn claim(&self, accelerator: Accelerator, _: bool, on: OnPress) -> Result<Subscription> {
        let hotkey = to_hotkey(accelerator)
            .ok_or_else(|| Error::unsupported("this key cannot be a shortcut on Mac"))?;
        let token = self.next_token.fetch_add(1, Ordering::SeqCst);
        {
            let mut handlers = self
                .handlers
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if handlers.contains_key(&hotkey.id()) {
                return Err(Error::busy("that shortcut is already in use"));
            }
            handlers.insert(hotkey.id(), (token, on));
        }
        let registered = run_on_main(&self.main, move || {
            with_manager(|manager| manager.register(hotkey))
        });
        match registered {
            Ok(Ok(())) => {}
            Ok(Err(error)) | Err(error) => {
                let mut handlers = self
                    .handlers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if handlers
                    .get(&hotkey.id())
                    .is_some_and(|(current, _)| *current == token)
                {
                    handlers.remove(&hotkey.id());
                }
                return Err(error);
            }
        }
        let main = Arc::clone(&self.main);
        let handlers = Arc::clone(&self.handlers);
        Ok(Subscription::new(move || {
            let removed = {
                let mut handlers = handlers.lock().unwrap_or_else(PoisonError::into_inner);
                if handlers
                    .get(&hotkey.id())
                    .is_some_and(|(current, _)| *current == token)
                {
                    handlers.remove(&hotkey.id())
                } else {
                    None
                }
            };
            drop(removed);
            dispatch_on_main(&main, move || {
                let _ = with_manager(|manager| manager.unregister(hotkey));
            });
        }))
    }

    fn record(&self, done: OnRecorded) -> Result<Subscription> {
        let fired = Arc::new(AtomicBool::new(false));
        let monitor = run_on_main(&self.main, move || {
            let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
                let event_ref = unsafe { event.as_ref() };
                if event_ref.isARepeat() {
                    return event.as_ptr();
                }
                match record_step(event_ref.keyCode(), event_ref.modifierFlags()) {
                    RecordStep::Ignore => event.as_ptr(),
                    RecordStep::Cancel => {
                        if !fired.swap(true, Ordering::SeqCst) {
                            done(None);
                        }
                        ptr::null_mut()
                    }
                    RecordStep::Recorded(accelerator) => {
                        if !fired.swap(true, Ordering::SeqCst) {
                            done(Some(accelerator));
                        }
                        ptr::null_mut()
                    }
                }
            });
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) }
                .map(SendMonitor)
                .ok_or_else(|| Error::failed("macOS refused to watch for a shortcut"))
        })??;
        let main = Arc::clone(&self.main);
        let monitor = Mutex::new(Some(monitor));
        Ok(Subscription::new(move || {
            let held = monitor
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(held) = held {
                dispatch_on_main(&main, move || {
                    held.remove();
                });
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use app_system_base::Code as ErrorCode;

    use super::*;

    fn lock_handlers(system: &System) -> std::sync::MutexGuard<'_, HashMap<u32, (u64, OnPress)>> {
        system
            .handlers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn shortcuts_supported_on_mac_convert_without_string_parsing() {
        let cases = [
            (
                "Ctrl+Alt+F5",
                HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::F5),
            ),
            (
                "Shift+Win+V",
                HotKey::new(Some(Modifiers::SHIFT | Modifiers::META), Code::KeyV),
            ),
            ("F1", HotKey::new(None, Code::F1)),
            ("F20", HotKey::new(None, Code::F20)),
            ("PrintScreen", HotKey::new(None, Code::PrintScreen)),
            (
                "Ctrl+Space",
                HotKey::new(Some(Modifiers::CONTROL), Code::Space),
            ),
            (
                "Alt+Left",
                HotKey::new(Some(Modifiers::ALT), Code::ArrowLeft),
            ),
        ];
        for (text, expected) in cases {
            let parsed = Accelerator::parse(text).expect(text);
            assert_eq!(to_hotkey(parsed), Some(expected), "{text}");
        }
        assert_eq!(
            to_hotkey(Accelerator::ESCAPE),
            Some(HotKey::new(None, Code::Escape))
        );
    }

    #[test]
    fn keys_without_mac_scancodes_are_reported_unsupported() {
        for text in ["Pause", "F21", "F24", "Ctrl+Pause", "Alt+F24"] {
            let parsed = Accelerator::parse(text).expect(text);
            assert_eq!(to_hotkey(parsed), None, "{text}");
        }
        let system = System::new(Arc::new(|_| panic!("main thread must not be called")));
        for text in ["Pause", "F24"] {
            let parsed = Accelerator::parse(text).expect(text);
            let error = system.claim(parsed, false, Arc::new(|_| {})).err().unwrap();
            assert_eq!(error.code, ErrorCode::Unsupported, "{text}");
        }
    }

    #[test]
    fn a_second_claim_is_refused_and_leaves_the_first_one_working() {
        let system = System::new(Arc::new(|_| panic!("main thread must not be called")));
        let accelerator = Accelerator::parse("Ctrl+Alt+F5").unwrap();
        let id = to_hotkey(accelerator).unwrap().id();
        lock_handlers(&system).insert(id, (77, Arc::new(|_| {})));
        let error = system
            .claim(accelerator, false, Arc::new(|_| {}))
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::Busy);
        assert_eq!(lock_handlers(&system).get(&id).map(|(token, _)| *token), Some(77));
    }

    #[test]
    fn mac_key_recording_matches_the_contract_rules() {
        assert_eq!(
            record_step(53, NSEventModifierFlags::empty()),
            RecordStep::Cancel
        );
        assert_eq!(
            record_step(0, NSEventModifierFlags::empty()),
            RecordStep::Ignore
        );
        assert_eq!(
            record_step(0, NSEventModifierFlags::Shift),
            RecordStep::Ignore
        );
        assert_eq!(
            record_step(55, NSEventModifierFlags::Command),
            RecordStep::Ignore
        );
        assert_eq!(
            record_step(40, NSEventModifierFlags::Command),
            RecordStep::Recorded(Accelerator::parse("Win+K").unwrap())
        );
        assert_eq!(
            record_step(
                0,
                NSEventModifierFlags::Control | NSEventModifierFlags::Shift
            ),
            RecordStep::Recorded(Accelerator::parse("Ctrl+Shift+A").unwrap())
        );
        assert_eq!(
            record_step(96, NSEventModifierFlags::empty()),
            RecordStep::Recorded(Accelerator::parse("F5").unwrap())
        );
        assert_eq!(
            record_step(96, NSEventModifierFlags::Shift),
            RecordStep::Recorded(Accelerator::parse("Shift+F5").unwrap())
        );
        assert_eq!(
            record_step(123, NSEventModifierFlags::Option),
            RecordStep::Recorded(Accelerator::parse("Alt+Left").unwrap())
        );
        assert_eq!(
            record_step(70, NSEventModifierFlags::empty()),
            RecordStep::Ignore
        );
        assert_eq!(
            record_step(70, NSEventModifierFlags::Command),
            RecordStep::Ignore
        );
    }
}
