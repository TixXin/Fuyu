const PREFIXES: &[&str] = &[
    "sk-", "sk_live_", "sk_test_", "rk_live_", "pk_live_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_",
    "glpat-", "xoxb-", "xoxp-", "xoxa-", "xoxs-", "AKIA", "ASIA", "AIza", "hf_", "npm_", "pypi-", "dop_v1_", "shpat_",
    "SG.", "LTAI", "AKID", "AKLT", "bce-v3/ALTAK-",
];
const MIN_TOKEN: usize = 32;
const MAX_TOKEN: usize = 512;
const AFTER_PREFIX: usize = 16;
const SHORTEST: usize = shortest();
const IN_A_KEY: [bool; 256] = in_a_key();

const fn shortest() -> usize {
    let (mut found, mut at) = (MIN_TOKEN, 0);
    while at < PREFIXES.len() {
        if PREFIXES[at].len() + AFTER_PREFIX < found {
            found = PREFIXES[at].len() + AFTER_PREFIX;
        }
        at += 1;
    }
    found
}

const fn in_a_key() -> [bool; 256] {
    let mut table = [false; 256];
    let mut byte = 0u8;
    while byte < 128 {
        table[byte as usize] = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'=' | b'/' | b'+');
        byte += 1;
    }
    table
}

pub fn looks_like_secret(text: &str) -> bool {
    let text = text.trim();
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY-----") {
        return true;
    }
    is_card_number(text) || is_id_number(text) || looks_like_key(text)
}

pub fn hidden(text: &str) -> Option<String> {
    if looks_like_secret(text) {
        return Some(mask(text));
    }
    let mut shown = String::new();
    let mut done = 0;
    for piece in long_words(text) {
        let value = match piece.split_once('=') {
            Some((_, value)) if !value.trim_end_matches('=').is_empty() => value,
            _ => piece,
        };
        let key = value.trim_end_matches('.');
        if looks_like_key(key) {
            let at = key.as_ptr() as usize - text.as_ptr() as usize;
            shown.push_str(&text[done..at]);
            shown.push_str(&mask(key));
            done = at + key.len();
        }
    }
    (done > 0).then(|| {
        shown.push_str(&text[done..]);
        shown
    })
}

fn long_words(text: &str) -> impl Iterator<Item = &str> {
    let bytes = text.as_bytes();
    let mut from = 0;
    std::iter::from_fn(move || {
        while let Some(start) = bytes.get(from..from + SHORTEST) {
            if let Some(gap) = start.iter().rposition(|byte| !IN_A_KEY[*byte as usize]) {
                from += gap + 1;
                continue;
            }
            let rest = &bytes[from + SHORTEST..];
            let more = rest.iter().position(|byte| !IN_A_KEY[*byte as usize]).unwrap_or(rest.len());
            let word = from..from + SHORTEST + more;
            from = word.end + 1;
            return Some(&text[word]);
        }
        None
    })
}

fn looks_like_key(text: &str) -> bool {
    if text.is_empty() || text.len() > MAX_TOKEN || !text.bytes().all(|byte| IN_A_KEY[byte as usize]) {
        return false;
    }
    let prefixed = PREFIXES.iter().any(|prefix| text.starts_with(prefix) && text.len() >= prefix.len() + AFTER_PREFIX);
    prefixed || is_jwt(text) || is_dotted_key(text) || is_random(text)
}

pub fn mask(text: &str) -> String {
    let shown: String = text.trim().chars().take(4).collect();
    format!("{shown}••••••••")
}

fn is_jwt(text: &str) -> bool {
    text.starts_with("eyJ") && text.len() >= 40 && text.split('.').count() == 3
}

fn is_dotted_key(text: &str) -> bool {
    text.split_once('.').is_some_and(|(id, secret)| {
        id.len() == 32
            && secret.len() == 16
            && id.bytes().all(|b| b.is_ascii_hexdigit())
            && secret.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

fn is_random(text: &str) -> bool {
    let count = |test: fn(&u8) -> bool| text.bytes().filter(test).count();
    text.len() >= MIN_TOKEN
        && !text.contains("://")
        && !text.starts_with('/')
        && !text.contains("..")
        && count(u8::is_ascii_digit) >= 4
        && count(u8::is_ascii_alphabetic) >= 8
        && count(u8::is_ascii_uppercase) >= 2
        && count(u8::is_ascii_lowercase) >= 2
}

fn is_card_number(text: &str) -> bool {
    if !text.chars().all(|c| c.is_ascii_digit() || c == ' ' || c == '-') {
        return false;
    }
    let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(10)).collect();
    if !(13..=19).contains(&digits.len()) || digits.iter().all(|digit| *digit == digits[0]) {
        return false;
    }
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(place, digit)| match (place % 2, digit * 2) {
            (0, _) => *digit,
            (_, doubled) if doubled > 9 => doubled - 9,
            (_, doubled) => doubled,
        })
        .sum();
    sum.is_multiple_of(10)
}

fn is_id_number(text: &str) -> bool {
    const WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    const CHECKS: &[u8; 11] = b"10X98765432";
    let bytes = text.as_bytes();
    if bytes.len() != 18 || !bytes[..17].iter().all(u8::is_ascii_digit) {
        return false;
    }
    let number = |from: usize, to: usize| bytes[from..to].iter().fold(0u32, |sum, b| sum * 10 + u32::from(b - b'0'));
    if !(1900..=2100).contains(&number(6, 10)) || !(1..=12).contains(&number(10, 12)) || !(1..=31).contains(&number(12, 14)) {
        return false;
    }
    let sum: u32 = bytes[..17].iter().zip(WEIGHTS).map(|(b, weight)| u32::from(b - b'0') * weight).sum();
    CHECKS[(sum % 11) as usize] == bytes[17].to_ascii_uppercase()
}
