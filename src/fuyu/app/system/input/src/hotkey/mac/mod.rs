mod layout;
mod notice;

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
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
    Error as HotkeyError, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey,
};
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};

pub use self::notice::Notice;

use self::layout::Layout;
use super::{
    Accelerator, Keyboard, OnPress, OnRecorded, Press,
    parse::{ALT, CONTROL, KEY_ESCAPE, SHIFT, WIN, stands_alone},
};

const PATIENCE: Duration = Duration::from_secs(5);
const LAYOUT_CHANGED: &str = "com.apple.Carbon.TISNotifySelectedKeyboardInputSourceChanged";

type OnKey = Arc<dyn Fn(u16, NSEventModifierFlags, bool) -> bool + Send + Sync>;

trait Backend: Send + Sync + 'static {
    fn current_layout(&self) -> Layout;
    fn register(&self, hotkey: HotKey) -> Result<()>;
    fn unregister(&self, hotkey: HotKey) -> Result<()>;
    fn watch_layout(&self, on_change: Arc<dyn Fn() + Send + Sync>) -> Option<Box<dyn Send>>;
    fn watch_keys(&self, on_key: OnKey) -> Result<Box<dyn Send>>;
}

struct Claim {
    accelerator: Accelerator,
    on: OnPress,
}

#[derive(Default)]
struct State {
    claims: BTreeMap<u64, Claim>,
    registered: HashMap<HotKey, u64>,
    layout_observer: Option<Box<dyn Send>>,
}

impl State {
    fn holds(&self, token: u64) -> bool {
        self.registered.values().any(|held| *held == token)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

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

struct SendMonitor(Retained<AnyObject>);

unsafe impl Send for SendMonitor {}

impl Drop for SendMonitor {
    fn drop(&mut self) {
        if MainThreadMarker::new().is_some() {
            unsafe { NSEvent::removeMonitor(&self.0) };
        }
    }
}

struct MacBackend;

impl Backend for MacBackend {
    fn current_layout(&self) -> Layout {
        Layout::current()
    }

    fn register(&self, hotkey: HotKey) -> Result<()> {
        with_manager(|manager| manager.register(hotkey))
    }

    fn unregister(&self, hotkey: HotKey) -> Result<()> {
        with_manager(|manager| manager.unregister(hotkey))
    }

    fn watch_layout(&self, on_change: Arc<dyn Fn() + Send + Sync>) -> Option<Box<dyn Send>> {
        Some(Box::new(Notice::watch(LAYOUT_CHANGED, on_change)))
    }

    fn watch_keys(&self, on_key: OnKey) -> Result<Box<dyn Send>> {
        let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let event_ref = unsafe { event.as_ref() };
            if on_key(
                event_ref.keyCode(),
                event_ref.modifierFlags(),
                event_ref.isARepeat(),
            ) {
                ptr::null_mut()
            } else {
                event.as_ptr()
            }
        });
        unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block)
        }
        .map(|monitor| Box::new(SendMonitor(monitor)) as Box<dyn Send>)
        .ok_or_else(|| Error::failed("macOS refused to watch for a shortcut"))
    }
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

fn record_step(layout: &Layout, key_code: u16, flags: NSEventModifierFlags) -> RecordStep {
    let modifiers = modifiers_from_mac(flags);
    let Some(key) = layout.virtual_key(key_code, modifiers & WIN != 0) else {
        return RecordStep::Ignore;
    };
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

fn run_on_main<R: Send + 'static>(
    main: &MainThread,
    patience: Duration,
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<R> {
    if MainThreadMarker::new().is_some() {
        Ok(work())
    } else {
        on_main(main, patience, work)
    }
}

fn dispatch_on_main(main: &MainThread, work: impl FnOnce() + Send + 'static) {
    if MainThreadMarker::new().is_some() {
        work();
    } else {
        main(Box::new(work));
    }
}

fn reconcile(state: &Mutex<State>, backend: &dyn Backend) -> Vec<(u64, Error)> {
    let layout = backend.current_layout();
    let stale: Vec<HotKey> = {
        let mut guard = lock(state);
        let State {
            claims, registered, ..
        } = &mut *guard;
        let mut stale = Vec::new();
        registered.retain(|&hotkey, token| {
            let wanted = claims
                .get(token)
                .and_then(|claim| layout.to_hotkey(claim.accelerator));
            if wanted != Some(hotkey) {
                stale.push(hotkey);
            }
            wanted == Some(hotkey)
        });
        stale
    };
    for hotkey in stale {
        let _ = backend.unregister(hotkey);
    }
    let missing: Vec<(u64, HotKey)> = {
        let guard = lock(state);
        guard
            .claims
            .iter()
            .filter(|&(&token, _)| !guard.holds(token))
            .filter_map(|(&token, claim)| Some((token, layout.to_hotkey(claim.accelerator)?)))
            .collect()
    };
    let mut refused = Vec::new();
    for (token, hotkey) in missing {
        if lock(state).registered.contains_key(&hotkey) {
            continue;
        }
        match backend.register(hotkey) {
            Ok(()) => {
                lock(state).registered.insert(hotkey, token);
            }
            Err(error) => refused.push((token, error)),
        }
    }
    refused
}

fn follow_layout(state: &Arc<Mutex<State>>, backend: &Arc<dyn Backend>) {
    {
        let guard = lock(state);
        if guard.claims.is_empty() || guard.layout_observer.is_some() {
            return;
        }
    }
    let weak_state = Arc::downgrade(state);
    let weak_backend = Arc::downgrade(backend);
    let observer = backend.watch_layout(Arc::new(move || {
        if let (Some(state), Some(backend)) = (weak_state.upgrade(), weak_backend.upgrade()) {
            reconcile(&state, &*backend);
        }
    }));
    let mut guard = lock(state);
    if !guard.claims.is_empty() && guard.layout_observer.is_none() {
        guard.layout_observer = observer;
    }
}

fn dispatch_to(state: &Mutex<State>, id: u32, press: Press) {
    let on = {
        let guard = lock(state);
        guard
            .registered
            .iter()
            .find(|(hotkey, _)| hotkey.id() == id)
            .and_then(|(_, token)| guard.claims.get(token))
            .map(|claim| Arc::clone(&claim.on))
    };
    if let Some(on) = on {
        on(press);
    }
}

pub struct System {
    main: MainThread,
    backend: Arc<dyn Backend>,
    state: Arc<Mutex<State>>,
    next_token: AtomicU64,
    patience: Duration,
}

impl System {
    pub fn new(main: MainThread) -> Self {
        Self::with_backend(main, Arc::new(MacBackend), PATIENCE)
    }

    fn with_backend<B: Backend>(main: MainThread, backend: Arc<B>, patience: Duration) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let theirs = Arc::clone(&state);
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            let press = match event.state() {
                HotKeyState::Pressed => Press::Down,
                HotKeyState::Released => Press::Up,
            };
            dispatch_to(&theirs, event.id(), press);
        }));
        Self {
            main,
            backend,
            state,
            next_token: AtomicU64::new(1),
            patience,
        }
    }

    #[cfg(test)]
    fn dispatch_event(&self, id: u32, press: Press) {
        dispatch_to(&self.state, id, press);
    }

    fn hold(&self, accelerator: Accelerator, on: OnPress, follow: bool) -> Result<Subscription> {
        if !layout::is_supported(accelerator.key) {
            return Err(Error::unsupported("this key cannot be a shortcut on Mac"));
        }
        let token = self.next_token.fetch_add(1, Ordering::SeqCst);
        {
            let mut guard = lock(&self.state);
            if guard
                .claims
                .values()
                .any(|claim| claim.accelerator == accelerator)
            {
                return Err(Error::busy("that shortcut is already in use"));
            }
            guard.claims.insert(token, Claim { accelerator, on });
        }
        let main = Arc::clone(&self.main);
        let state = Arc::clone(&self.state);
        let backend = Arc::clone(&self.backend);
        let held = Subscription::new(move || {
            let removed = lock(&state).claims.remove(&token);
            drop(removed);
            dispatch_on_main(&main, move || {
                reconcile(&state, &*backend);
                let observer = {
                    let mut guard = lock(&state);
                    if guard.claims.is_empty() {
                        guard.layout_observer.take()
                    } else {
                        None
                    }
                };
                drop(observer);
            });
        });
        let state = Arc::clone(&self.state);
        let backend = Arc::clone(&self.backend);
        run_on_main(&self.main, self.patience, move || {
            let refused = reconcile(&state, &*backend);
            if lock(&state).holds(token) {
                if follow {
                    follow_layout(&state, &backend);
                }
                return Ok(());
            }
            Err(refused
                .into_iter()
                .find(|(one, _)| *one == token)
                .map_or_else(
                    || Error::busy("that shortcut is already in use"),
                    |(_, error)| error,
                ))
        })??;
        Ok(held)
    }
}

impl Keyboard for System {
    fn can_force(&self, _: Accelerator) -> bool {
        false
    }

    fn claim(&self, accelerator: Accelerator, _: bool, on: OnPress) -> Result<Subscription> {
        self.hold(accelerator, on, true)
    }

    fn probe(&self, accelerator: Accelerator) -> Result<()> {
        self.hold(accelerator, Arc::new(|_| {}), false).map(drop)
    }

    fn record(&self, done: OnRecorded) -> Result<Subscription> {
        let fired = Arc::new(AtomicBool::new(false));
        let backend = Arc::clone(&self.backend);
        let monitor = run_on_main(&self.main, self.patience, move || {
            let layouts = Arc::clone(&backend);
            backend.watch_keys(Arc::new(move |key_code, flags, is_repeat| {
                if is_repeat {
                    return false;
                }
                let outcome = match record_step(&layouts.current_layout(), key_code, flags) {
                    RecordStep::Ignore => return false,
                    RecordStep::Cancel => None,
                    RecordStep::Recorded(accelerator) => Some(accelerator),
                };
                if !fired.swap(true, Ordering::SeqCst) {
                    done(outcome);
                }
                true
            }))
        })??;
        let main = Arc::clone(&self.main);
        let monitor = Mutex::new(Some(monitor));
        Ok(Subscription::new(move || {
            if let Some(held) = lock(&monitor).take() {
                dispatch_on_main(&main, move || {
                    drop(held);
                });
            }
        }))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod lifetime {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct Layouts {
        watched: AtomicUsize,
        live: Arc<()>,
    }

    impl Backend for Layouts {
        fn current_layout(&self) -> Layout {
            Layout::qwerty()
        }

        fn register(&self, _: HotKey) -> Result<()> {
            Ok(())
        }

        fn unregister(&self, _: HotKey) -> Result<()> {
            Ok(())
        }

        fn watch_layout(&self, _: Arc<dyn Fn() + Send + Sync>) -> Option<Box<dyn Send>> {
            self.watched.fetch_add(1, Ordering::Relaxed);
            Some(Box::new(self.live.clone()))
        }

        fn watch_keys(&self, _: OnKey) -> Result<Box<dyn Send>> {
            unreachable!()
        }
    }

    #[test]
    fn probing_needs_no_observer_and_the_last_claim_releases_it() {
        let layouts = Arc::new(Layouts::default());
        let main: MainThread = Arc::new(|work| work());
        let keyboard = System::with_backend(main, layouts.clone(), PATIENCE);
        let first = Accelerator::parse("Ctrl+Alt+Y").unwrap();
        let second = Accelerator::parse("Ctrl+Alt+Z").unwrap();
        keyboard.probe(first).unwrap();
        assert_eq!(layouts.watched.load(Ordering::Relaxed), 0);
        let a = keyboard.claim(first, false, Arc::new(|_| {})).unwrap();
        let b = keyboard.claim(second, false, Arc::new(|_| {})).unwrap();
        assert_eq!(layouts.watched.load(Ordering::Relaxed), 1);
        drop(a);
        assert_eq!(Arc::strong_count(&layouts.live), 2);
        drop(b);
        assert_eq!(Arc::strong_count(&layouts.live), 1);
    }
}
