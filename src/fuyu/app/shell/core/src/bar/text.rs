const WIDE_RANGES: [(u32, u32); 13] = [
    (0x1100, 0x115f),
    (0x2e80, 0x303e),
    (0x3041, 0x33ff),
    (0x3400, 0x4dbf),
    (0x4e00, 0x9fff),
    (0xa960, 0xa97f),
    (0xac00, 0xd7a3),
    (0xf900, 0xfaff),
    (0xfe30, 0xfe6f),
    (0xff00, 0xff60),
    (0xffe0, 0xffe6),
    (0x1f300, 0x1f9ff),
    (0x20000, 0x3fffd),
];

const WIDE_UNITS: f64 = 1.0;
const NARROW_UNITS: f64 = 0.55;
const SPACE_UNITS: f64 = 0.35;

fn is_wide(character: char) -> bool {
    let code = character as u32;
    WIDE_RANGES
        .iter()
        .any(|(start, end)| (*start..=*end).contains(&code))
}

pub fn text_units(text: &str) -> f64 {
    text.trim()
        .chars()
        .map(|character| {
            if character.is_whitespace() {
                SPACE_UNITS
            } else if is_wide(character) {
                WIDE_UNITS
            } else {
                NARROW_UNITS
            }
        })
        .sum()
}
