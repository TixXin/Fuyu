pub const COMMON_BASES: [u32; 4] = [2, 8, 10, 16];
const MAX_RADIX_DIGITS: usize = 512;
const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigInt {
    negative: bool,
    limbs: Vec<u32>,
}

impl BigInt {
    pub fn zero() -> Self {
        Self { negative: false, limbs: Vec::new() }
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    fn mul_add(&mut self, base: u32, digit: u32) {
        let mut carry = u64::from(digit);
        let b = u64::from(base);
        for limb in &mut self.limbs {
            let cur = u64::from(*limb) * b + carry;
            *limb = cur as u32;
            carry = cur >> 32;
        }
        if carry > 0 {
            self.limbs.push(carry as u32);
        }
    }

    fn div_rem(&mut self, base: u32) -> u32 {
        let mut rem = 0_u64;
        let b = u64::from(base);
        for limb in self.limbs.iter_mut().rev() {
            let cur = (rem << 32) | u64::from(*limb);
            *limb = (cur / b) as u32;
            rem = cur % b;
        }
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        rem as u32
    }
}

fn digit_value(ch: char) -> Option<u32> {
    match ch {
        '0'..='9' => Some(u32::from(ch as u8 - b'0')),
        'a'..='z' => Some(10 + u32::from(ch as u8 - b'a')),
        'A'..='Z' => Some(10 + u32::from(ch as u8 - b'A')),
        _ => None,
    }
}

pub fn parse_in_base(input: &str, base: u32) -> Option<BigInt> {
    if !(2..=36).contains(&base) {
        return None;
    }
    let cleaned: String = input
        .trim()
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != ',')
        .collect();
    let (negative, rest) = match cleaned.strip_prefix('-') {
        Some(after) => (true, after),
        None => (false, cleaned.as_str()),
    };
    let body = match base {
        16 => rest
            .strip_prefix("0x")
            .or_else(|| rest.strip_prefix("0X"))
            .unwrap_or(rest),
        8 => rest
            .strip_prefix("0o")
            .or_else(|| rest.strip_prefix("0O"))
            .unwrap_or(rest),
        2 => rest
            .strip_prefix("0b")
            .or_else(|| rest.strip_prefix("0B"))
            .unwrap_or(rest),
        _ => rest,
    };
    if body.is_empty() || body.len() > MAX_RADIX_DIGITS {
        return None;
    }
    let mut num = BigInt::zero();
    for ch in body.chars() {
        let d = digit_value(ch)?;
        if d >= base {
            return None;
        }
        num.mul_add(base, d);
    }
    if !num.is_zero() {
        num.negative = negative;
    }
    Some(num)
}

pub fn format_in_base(value: &BigInt, base: u32) -> String {
    let base = base.clamp(2, 36);
    if value.is_zero() {
        return "0".to_owned();
    }
    let mut work = value.clone();
    let mut chars = Vec::new();
    while !work.is_zero() {
        let rem = work.div_rem(base) as usize;
        let ch = DIGITS[rem] as char;
        chars.push(if base > 10 { ch.to_ascii_uppercase() } else { ch });
    }
    if value.negative {
        chars.push('-');
    }
    chars.into_iter().rev().collect()
}

pub fn group_digits(text: &str, base: u32) -> String {
    let size = match base {
        2 | 16 => 4,
        10 => 3,
        _ => return text.to_owned(),
    };
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    if body.len() <= size {
        return text.to_owned();
    }
    let sep = if base == 10 { ',' } else { ' ' };
    let mut out = String::with_capacity(text.len() + body.len() / size);
    out.push_str(sign);
    for (idx, ch) in body.chars().enumerate() {
        if idx > 0 && (body.len() - idx).is_multiple_of(size) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}
