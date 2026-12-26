use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use app_kit::badge::Keys;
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

pub fn registered(key: &str) -> String {
    Keys::system_wide(key).accelerator().unwrap_or_else(|| key.to_owned())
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
            let bound = hotkeys.bind(OWNER, key, &registered(key), false, move || drop(events.unbounded_send(Event::CardKey(pressed.clone()))));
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

    const HELD: [(&str, &[&str], &str); 4] = [
        ("Ctrl", &["Ctrl", "Control"], "⌃"),
        ("Alt", &["Alt", "Option"], "⌥"),
        ("Shift", &["Shift"], "⇧"),
        ("Win", &["Win", "Windows", "Meta", "Cmd", "Command", "Super"], "⌘"),
    ];

    const LAST: [(&str, &[&str], &str, &str); 14] = [
        ("Y", &["Y", "y"], "Y", "Y"),
        ("1", &["1"], "1", "1"),
        ("F5", &["F5", "f5"], "F5", "F5"),
        ("Space", &["Space"], "Space", "Space"),
        ("Esc", &["Esc", "Escape"], "Esc", "Esc"),
        ("Tab", &["Tab"], "Tab", "Tab"),
        ("Enter", &["Enter", "Return"], "Enter", "↩"),
        ("Backspace", &["Backspace"], "Backspace", "⌫"),
        ("Delete", &["Delete", "Del"], "Delete", "⌦"),
        ("Left", &["Left", "ArrowLeft"], "←", "←"),
        ("Up", &["Up", "ArrowUp"], "↑", "↑"),
        ("PageDown", &["PageDown", "Page Down"], "PageDown", "PageDown"),
        ("PrintScreen", &["PrintScreen", "PrtSc", "Snapshot"], "PrintScreen", "PrintScreen"),
        ("Pause", &["Pause", "PauseBreak"], "Pause", "Pause"),
    ];

    fn caps_of(held: Accelerator) -> Vec<String> {
        let mac = cfg!(target_os = "macos");
        let cap = |name: &str| {
            let modifier = HELD.iter().find(|(known, ..)| *known == name).map(|(known, _, sign)| if mac { *sign } else { *known });
            let last = || LAST.iter().find(|(known, ..)| *known == name).map(|(_, _, usual, sign)| if mac { *sign } else { *usual });
            modifier.or_else(last).unwrap_or(name).to_owned()
        };
        held.label().split('+').map(cap).collect()
    }

    fn drawn(key: &str) -> Vec<String> {
        app_kit::badge::key_text(&Keys::system_wide(key).shown()).iter().map(ToString::to_string).collect()
    }

    #[test]
    fn however_a_key_is_written_it_is_drawn_as_the_one_that_is_registered() {
        for (_, names, _) in HELD {
            for (_, lasts, ..) in LAST {
                for text in names.iter().flat_map(|name| lasts.iter().map(move |last| format!("{name}+{last}"))) {
                    let claimed = Accelerator::parse(&text).expect("a shortcut");
                    assert_eq!(Accelerator::parse(&registered(&text)), Some(claimed), "{text}");
                    assert_eq!(drawn(&text), caps_of(claimed), "{text}");
                }
            }
        }
        for text in ["", "K", "Ctrl", "Ctrl+A+B", "Ctrl+Hyper+A", "Ctrl+F25"] {
            assert_eq!(Accelerator::parse(&registered(text)), None, "{text}");
        }
    }

    #[test]
    fn another_key_on_a_card_changes_what_is_drawn_and_what_is_registered_together() {
        let keyboard = Pressed::default();
        let claimed = Arc::clone(&keyboard.0);
        let keys = CardKeys::new(unbounded().0);
        keys.held_by(Arc::new(Hotkeys::new(Arc::new(keyboard), Poller::default())));
        let mac = cfg!(target_os = "macos");
        for (key, usual, signs) in [
            ("Ctrl+Alt+Y", ["Ctrl", "Alt", "Y"], ["⌃", "⌥", "Y"]),
            ("Ctrl+Alt+N", ["Ctrl", "Alt", "N"], ["⌃", "⌥", "N"]),
            ("Ctrl+Shift+W", ["Ctrl", "Shift", "W"], ["⌃", "⇧", "W"]),
            ("Shift+Win+V", ["Shift", "Win", "V"], ["⇧", "⌘", "V"]),
        ] {
            keys.want(&[key.into()]);
            keys.hold();
            let held: Vec<Accelerator> = claimed.lock().unwrap().iter().map(|held| held.0).collect();
            assert_eq!(held, [Accelerator::parse(key).expect("a shortcut")]);
            assert_eq!(drawn(key), if mac { signs } else { usual });
            assert_eq!(caps_of(held[0]), drawn(key));
        }
    }
}
