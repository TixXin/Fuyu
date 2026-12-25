#[cfg(any(windows, test))]
use super::{
    Press,
    parse::{KEY_ESCAPE, SHIFT, stands_alone},
};
use super::parse::{Accelerator, KEY_PRINT_SCREEN, KEY_V, WIN};

pub fn can_force(accelerator: Accelerator) -> bool {
    let win_v = accelerator.modifiers == WIN && accelerator.key == KEY_V;
    let print_screen = accelerator.modifiers == 0 && accelerator.key == KEY_PRINT_SCREEN;
    win_v || print_screen
}

#[cfg(any(windows, test))]
pub fn is_modifier(key: u32) -> bool {
    matches!(key, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Claim(u64, Press),
    Recorded(Option<Accelerator>),
}

#[cfg(any(windows, test))]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub swallow: bool,
    pub mask: bool,
    pub out: Vec<Out>,
}

#[cfg(any(windows, test))]
#[derive(Default)]
pub struct Keys {
    pub claims: Vec<(u64, Accelerator)>,
    pub recording: bool,
    taken: Vec<(u32, Option<u64>)>,
}

#[cfg(any(windows, test))]
impl Keys {
    pub fn step(&mut self, key: u32, pressed: bool, modifiers: u32, ours: bool) -> Step {
        if let Some(at) = self.taken.iter().position(|(down, _)| *down == key) {
            let mut step = Step {
                swallow: true,
                ..Step::default()
            };
            if !pressed && let (_, Some(claim)) = self.taken.remove(at) {
                step.out.push(Out::Claim(claim, Press::Up));
            }
            return step;
        }
        let only_on_release = key == KEY_PRINT_SCREEN && !pressed;
        if is_modifier(key) || !(pressed || only_on_release) {
            return Step::default();
        }
        if self.recording && ours {
            return self.take_recording(key, pressed, modifiers);
        }
        let claim = self
            .claims
            .iter()
            .find(|(_, held)| held.key == key && held.modifiers == modifiers)
            .map(|(claim, _)| *claim);
        let Some(claim) = claim else {
            return Step::default();
        };
        let mut out = vec![Out::Claim(claim, Press::Down)];
        if pressed {
            self.taken.push((key, Some(claim)));
        } else {
            out.push(Out::Claim(claim, Press::Up));
        }
        Step {
            swallow: true,
            mask: modifiers & WIN != 0,
            out,
        }
    }

    fn take_recording(&mut self, key: u32, pressed: bool, modifiers: u32) -> Step {
        if modifiers == SHIFT && !stands_alone(key) {
            return Step::default();
        }
        let recorded = if key == KEY_ESCAPE && modifiers == 0 {
            None
        } else {
            match Accelerator::from_pressed(modifiers, key) {
                Some(accelerator) => Some(accelerator),
                None => return Step::default(),
            }
        };
        self.recording = false;
        if pressed {
            self.taken.push((key, None));
        }
        Step {
            swallow: true,
            mask: modifiers & WIN != 0,
            out: vec![Out::Recorded(recorded)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey::parse::{ALT, CONTROL};

    fn keys(text: &str) -> Keys {
        let mut keys = Keys::default();
        keys.claims.push((1, Accelerator::parse(text).expect(text)));
        keys
    }

    fn passed() -> Step {
        Step::default()
    }

    fn taken(mask: bool, out: &[Out]) -> Step {
        Step {
            swallow: true,
            mask,
            out: out.to_vec(),
        }
    }

    const DOWN: Out = Out::Claim(1, Press::Down);
    const UP: Out = Out::Claim(1, Press::Up);

    #[test]
    fn only_win_v_and_print_screen_can_be_forced() {
        for (text, forced) in [
            ("Win+V", true),
            ("PrintScreen", true),
            ("Shift+Win+V", false),
            ("Alt+PrintScreen", false),
            ("Win+C", false),
            ("F1", false),
        ] {
            assert_eq!(
                can_force(Accelerator::parse(text).expect(text)),
                forced,
                "{text}"
            );
        }
    }

    #[test]
    fn a_plain_win_v_is_taken_once_with_its_release() {
        let mut keys = keys("Win+V");
        assert_eq!(keys.step(KEY_V, true, 0, false), passed());
        assert_eq!(keys.step(KEY_V, true, WIN | CONTROL, false), passed());
        assert_eq!(keys.step(KEY_V, true, WIN, false), taken(true, &[DOWN]));
        assert_eq!(keys.step(KEY_V, true, WIN, false), taken(false, &[]));
        assert_eq!(keys.step(KEY_V, false, 0, false), taken(false, &[UP]));
        assert_eq!(keys.step(KEY_V, false, WIN, false), passed());
        assert_eq!(keys.step(u32::from(b'C'), true, WIN, false), passed());
    }

    #[test]
    fn print_screen_counts_even_when_only_its_release_arrives() {
        let mut keys = keys("PrintScreen");
        let step = keys.step(KEY_PRINT_SCREEN, false, 0, false);
        assert_eq!(step, taken(false, &[DOWN, UP]));
        assert_eq!(keys.step(KEY_PRINT_SCREEN, true, ALT, false), passed());
        assert_eq!(keys.step(KEY_PRINT_SCREEN, false, ALT, false), passed());
        assert_eq!(
            keys.step(KEY_PRINT_SCREEN, true, 0, false),
            taken(false, &[DOWN])
        );
        assert_eq!(
            keys.step(KEY_PRINT_SCREEN, false, 0, false),
            taken(false, &[UP])
        );
    }

    #[test]
    fn recording_takes_one_shortcut_and_only_in_our_own_windows() {
        let mut keys = keys("Win+V");
        keys.recording = true;
        let a = u32::from(b'A');
        assert_eq!(keys.step(a, true, CONTROL, false), passed());
        assert_eq!(keys.step(a, true, 0, true), passed());
        assert_eq!(keys.step(0xA2, true, CONTROL, true), passed());
        assert_eq!(keys.step(a, true, SHIFT, true), passed());
        let recorded = Accelerator {
            modifiers: CONTROL | SHIFT,
            key: a,
        };
        assert_eq!(
            keys.step(a, true, CONTROL | SHIFT, true),
            taken(false, &[Out::Recorded(Some(recorded))])
        );
        assert!(!keys.recording);
        assert_eq!(keys.step(a, false, 0, true), taken(false, &[]));
        assert_eq!(keys.step(a, true, CONTROL, true), passed());
    }

    #[test]
    fn recording_wins_over_a_claim_and_escape_cancels_it() {
        let mut keys = keys("Win+V");
        keys.recording = true;
        let recorded = Accelerator {
            modifiers: WIN,
            key: KEY_V,
        };
        assert_eq!(
            keys.step(KEY_V, true, WIN, true),
            taken(true, &[Out::Recorded(Some(recorded))])
        );
        keys.recording = true;
        assert_eq!(
            keys.step(KEY_ESCAPE, true, 0, true),
            taken(false, &[Out::Recorded(None)])
        );
    }
}
