use std::sync::OnceLock;

use crate::inflate::unzip;

const DAMAGED: char = '\u{fffd}';
const WESTERN: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–',
    '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub struct Table {
    leads: std::ops::RangeInclusive<u8>,
    high_trails: std::ops::RangeInclusive<u8>,
    letters: Vec<u16>,
}

pub struct Decoded {
    pub text: String,
    pub damaged: bool,
}

fn opened(packed: &[u8]) -> Vec<u16> {
    let bytes = unzip(packed, 64 * 1024).unwrap_or_default();
    let (low, high) = bytes.split_at(bytes.len() / 2);
    let steps = low.iter().zip(high).map(|(low, high)| u16::from_le_bytes([*low, *high]));
    let letters = steps.scan(0u16, |letter, step| {
        *letter = letter.wrapping_add(step);
        Some(*letter)
    });
    letters.collect()
}

pub fn gbk() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| Table { leads: 0x81..=0xfe, high_trails: 0x80..=0xfe, letters: opened(include_bytes!("gbk.z")) })
}

pub fn big5() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| Table { leads: 0xa1..=0xf9, high_trails: 0xa1..=0xfe, letters: opened(include_bytes!("big5.z")) })
}

impl Table {
    pub fn letter(&self, lead: u8, trail: u8) -> Option<char> {
        let column = match trail {
            0x40..=0x7e => usize::from(trail - 0x40),
            _ if self.high_trails.contains(&trail) => 63 + usize::from(trail - self.high_trails.start()),
            _ => return None,
        };
        let width = 63 + self.high_trails.clone().count();
        let line = self.leads.contains(&lead).then(|| usize::from(lead - self.leads.start()))?;
        let letter = *self.letters.get(line * width + column)?;
        char::from_u32(u32::from(letter)).filter(|letter| *letter != '\0')
    }

    pub fn decode(&self, bytes: &[u8]) -> Decoded {
        let mut decoded = Decoded { text: String::with_capacity(bytes.len()), damaged: false };
        let mut at = 0;
        while let Some(&lead) = bytes.get(at) {
            at += 1;
            if lead.is_ascii() {
                decoded.text.push(char::from(lead));
                continue;
            }
            let trail = bytes.get(at).copied();
            if let Some(letter) = trail.and_then(|trail| self.letter(lead, trail)) {
                decoded.text.push(letter);
                at += 1;
                continue;
            }
            decoded.text.push(DAMAGED);
            decoded.damaged = true;
            at += usize::from(self.leads.contains(&lead) && trail.is_some_and(|trail| !trail.is_ascii()));
        }
        decoded
    }
}

pub fn western(bytes: &[u8]) -> String {
    let letter = |byte: &u8| match byte {
        0x80..=0x9f => WESTERN[usize::from(byte - 0x80)],
        _ => char::from(*byte),
    };
    bytes.iter().map(letter).collect()
}
