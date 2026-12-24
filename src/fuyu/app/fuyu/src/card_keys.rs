use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use app_system_input::hotkey::Hotkeys;
use futures::channel::mpsc::UnboundedSender;

use crate::app::Event;

const OWNER: &str = "fuyu cards";

pub struct CardKeys {
    events: UnboundedSender<Event>,
    hotkeys: OnceLock<Arc<Hotkeys>>,
    wanted: Mutex<Vec<String>>,
    held: Mutex<Vec<String>>,
}

fn lock(keys: &Mutex<Vec<String>>) -> MutexGuard<'_, Vec<String>> {
    keys.lock().unwrap_or_else(PoisonError::into_inner)
}

impl CardKeys {
    pub fn new(events: UnboundedSender<Event>) -> Self {
        Self { events, hotkeys: OnceLock::new(), wanted: Mutex::default(), held: Mutex::default() }
    }

    pub fn held_by(&self, hotkeys: Arc<Hotkeys>) {
        drop(self.hotkeys.set(hotkeys));
        self.hold();
    }

    pub fn want(&self, keys: &[String]) {
        *lock(&self.wanted) = keys.to_vec();
    }

    pub fn hold(&self) {
        let Some(hotkeys) = self.hotkeys.get() else { return };
        let mut held = lock(&self.held);
        let wanted = lock(&self.wanted).clone();
        if *held == wanted {
            return;
        }
        hotkeys.release(OWNER);
        for key in &wanted {
            let (events, pressed) = (self.events.clone(), key.clone());
            let bound = hotkeys.bind(OWNER, key, key, move || drop(events.unbounded_send(Event::CardKey(pressed.clone()))));
            if let Err(error) = bound {
                log::info!("{key} does not answer the card: {}", error.message);
            }
        }
        *held = wanted;
    }
}

#[cfg(test)]
mod tests {
    use app_system_base::{Result, poll::Poller, subscription::Subscription};
    use app_system_input::hotkey::{Accelerator, Keyboard, OnPress, OnRecorded, Press};
    use futures::channel::mpsc::unbounded;

    use super::*;

    #[derive(Default)]
    struct Pressed(Arc<Mutex<Vec<(Accelerator, OnPress)>>>);

    impl Keyboard for Pressed {
        fn claim(&self, accelerator: Accelerator, _: bool, on: OnPress) -> Result<Subscription> {
            self.0.lock().unwrap().push((accelerator, on));
            let claimed = Arc::clone(&self.0);
            Ok(Subscription::new(move || claimed.lock().unwrap().retain(|held| held.0 != accelerator)))
        }

        fn record(&self, _: OnRecorded) -> Result<Subscription> {
            Ok(Subscription::new(|| {}))
        }
    }

    #[test]
    fn a_card_holds_its_keys_only_while_it_is_shown() {
        let keyboard = Pressed::default();
        let claimed = Arc::clone(&keyboard.0);
        let (events, mut inbox) = unbounded();
        let keys = CardKeys::new(events);
        keys.want(&["Ctrl+Alt+Y".into(), "Ctrl+Alt+N".into()]);
        keys.hold();
        assert!(claimed.lock().unwrap().is_empty());
        keys.held_by(Arc::new(Hotkeys::new(Arc::new(keyboard), Poller::default())));
        assert_eq!(claimed.lock().unwrap().len(), 2);
        let first = Arc::clone(&claimed.lock().unwrap()[0].1);
        first(Press::Down);
        assert!(matches!(inbox.try_recv(), Ok(Event::CardKey(key)) if key == "Ctrl+Alt+Y"));
        keys.want(&["Ctrl+Alt+N".into()]);
        keys.hold();
        assert_eq!(claimed.lock().unwrap().len(), 1);
        keys.want(&[]);
        keys.hold();
        assert!(claimed.lock().unwrap().is_empty());
    }
}
