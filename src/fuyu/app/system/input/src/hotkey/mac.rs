use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use app_system_base::{
    Error, Result,
    main_thread::{MainThread, on_main},
    subscription::Subscription,
};
use global_hotkey::{
    Error as HotkeyError, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey,
};

use super::{Accelerator, Keyboard, OnPress, OnRecorded, Press};

const PATIENCE: Duration = Duration::from_secs(5);

type Handlers = Arc<Mutex<HashMap<u32, OnPress>>>;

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

pub struct System {
    main: MainThread,
    handlers: Handlers,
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
                .cloned();
            if let Some(on) = on {
                on(match event.state() {
                    HotKeyState::Pressed => Press::Down,
                    HotKeyState::Released => Press::Up,
                });
            }
        }));
        Self { main, handlers }
    }
}

impl Keyboard for System {
    fn claim(&self, accelerator: Accelerator, _: bool, on: OnPress) -> Result<Subscription> {
        let hotkey: HotKey = accelerator
            .label()
            .replace("Win", "Super")
            .parse()
            .map_err(|_| Error::unsupported("this key cannot be a shortcut here"))?;
        on_main(&self.main, PATIENCE, move || {
            with_manager(|manager| manager.register(hotkey))
        })??;
        self.handlers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(hotkey.id(), on);
        let main = Arc::clone(&self.main);
        let handlers = Arc::clone(&self.handlers);
        Ok(Subscription::new(move || {
            let removed = handlers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&hotkey.id());
            drop(removed);
            main(Box::new(move || {
                let _ = with_manager(|manager| manager.unregister(hotkey));
            }));
        }))
    }

    fn record(&self, _: OnRecorded) -> Result<Subscription> {
        Err(Error::unsupported(
            "recording a shortcut is not written for Mac yet",
        ))
    }
}
