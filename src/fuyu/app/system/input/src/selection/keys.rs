const KEYS: usize = 256;
const SENT: [u8; 2] = [b'C', 0x2D];
const MODIFIERS: [u8; 11] = [
    0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5,
];

#[derive(Clone, Copy, Default)]
pub struct KeyState {
    pub is_down: bool,
    pub was_pressed: bool,
}

pub struct KeyWatch {
    held: [bool; KEYS],
    has_pressed: bool,
}

fn watched() -> impl Iterator<Item = u8> {
    (1..u8::MAX).filter(|key| !MODIFIERS.contains(key))
}

impl KeyWatch {
    pub fn start(state: impl Fn(u8) -> KeyState) -> Self {
        let mut held = [false; KEYS];
        for key in watched() {
            held[usize::from(key)] = state(key).is_down || SENT.contains(&key);
        }
        Self {
            held,
            has_pressed: false,
        }
    }

    pub fn has_pressed(&mut self, state: impl Fn(u8) -> KeyState) -> bool {
        for key in watched() {
            let now = state(key);
            let held = &mut self.held[usize::from(key)];
            if *held {
                *held = now.is_down;
            } else {
                self.has_pressed |= now.is_down || now.was_pressed;
            }
        }
        self.has_pressed
    }
}

#[cfg(test)]
mod tests {
    use super::{KeyState, KeyWatch};

    const T: u8 = b'T';
    const DOWN: KeyState = KeyState {
        is_down: true,
        was_pressed: true,
    };
    const TAPPED: KeyState = KeyState {
        is_down: false,
        was_pressed: true,
    };

    fn only(key: u8, state: KeyState) -> impl Fn(u8) -> KeyState {
        move |asked| {
            if asked == key {
                state
            } else {
                KeyState::default()
            }
        }
    }

    #[test]
    fn letting_go_of_the_hotkey_is_not_taken_for_a_new_press() {
        let mut watch = KeyWatch::start(only(T, DOWN));
        assert!(!watch.has_pressed(only(T, DOWN)));
        assert!(!watch.has_pressed(only(T, TAPPED)));
        assert!(!watch.has_pressed(only(T, KeyState::default())));
        assert!(watch.has_pressed(only(T, DOWN)));
        assert!(watch.has_pressed(only(T, KeyState::default())));
    }

    #[test]
    fn the_copy_keys_and_modifiers_do_not_count_but_a_click_or_a_quick_tap_does() {
        let mut watch = KeyWatch::start(only(0, DOWN));
        assert!(!watch.has_pressed(only(b'C', TAPPED)));
        assert!(!watch.has_pressed(only(0x11, DOWN)));
        assert!(watch.has_pressed(only(b'C', TAPPED)));
        assert!(KeyWatch::start(only(0, DOWN)).has_pressed(only(1, TAPPED)));
    }
}
