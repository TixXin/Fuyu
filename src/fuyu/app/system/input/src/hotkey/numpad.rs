const BASE: u32 = 0x1000;
const LEFT_SHIFT: u32 = 0xA0;
const RIGHT_SHIFT: u32 = 0xA1;
const FAKE_SCAN: u32 = 0x200;
const DIGIT_SCANS: [u32; 10] = [0x52, 0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49];

pub fn code(key: u32) -> Option<u32> {
    (0x30..=0x39).contains(&key).then_some(BASE + key)
}

#[derive(Default)]
pub struct Numpad {
    shift: u8,
    held: u16,
}

pub struct Event {
    pub key: u32,
    pub scan: u32,
    pub extended: bool,
    pub pressed: bool,
}

impl Numpad {
    pub fn translate(&mut self, event: &Event, wanted: impl FnOnce(u32) -> bool) -> Option<u32> {
        if matches!(event.key, LEFT_SHIFT | RIGHT_SHIFT) {
            if event.scan & FAKE_SCAN == 0 {
                let bit = 1 << (event.key - LEFT_SHIFT);
                self.shift = if event.pressed { self.shift | bit } else { self.shift & !bit };
            }
            return None;
        }
        if event.extended {
            return None;
        }
        let digit = DIGIT_SCANS.iter().position(|scan| *scan == event.scan)?;
        let bit = 1 << digit;
        let translated = BASE + 0x30 + digit as u32;
        let is_digit_key = (0x60..=0x69).contains(&event.key);
        if self.held & bit != 0 {
            if !event.pressed {
                self.held &= !bit;
            }
            return Some(translated);
        }
        if !event.pressed || is_digit_key || self.shift == 0 || !wanted(translated) {
            return None;
        }
        self.held |= bit;
        Some(translated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(key: u32, scan: u32, pressed: bool) -> Event {
        Event { key, scan, extended: false, pressed }
    }

    #[test]
    fn shift_on_the_number_pad_reads_as_the_digit_despite_the_fake_release() {
        let mut pad = Numpad::default();
        let wanted = code(u32::from(b'1')).unwrap();
        assert_eq!(pad.translate(&event(LEFT_SHIFT, 0x2A, true), |_| true), None);
        assert_eq!(pad.translate(&event(LEFT_SHIFT, 0x22A, false), |_| true), None);
        assert_eq!(pad.translate(&event(0x23, 0x4F, true), |key| key == wanted), Some(wanted));
        assert_eq!(pad.translate(&event(0x61, 0x4F, false), |_| false), Some(wanted));
        assert_eq!(pad.translate(&event(0x61, 0x4F, false), |_| true), None);
    }

    #[test]
    fn the_arrow_block_and_plain_digits_are_left_alone() {
        let mut pad = Numpad::default();
        assert_eq!(pad.translate(&event(0x23, 0x4F, true), |_| true), None);
        pad.translate(&event(RIGHT_SHIFT, 0x36, true), |_| true);
        assert_eq!(pad.translate(&Event { extended: true, ..event(0x23, 0x4F, true) }, |_| true), None);
        assert_eq!(pad.translate(&event(0x61, 0x4F, true), |_| true), None);
        assert_eq!(pad.translate(&event(0x23, 0x4F, true), |_| false), None);
    }
}
