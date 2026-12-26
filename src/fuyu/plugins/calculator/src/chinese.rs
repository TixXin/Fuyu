pub const MAX_INTEGER_DIGITS: usize = 20;

const UPPER_DIGITS: [char; 10] = ['零', '壹', '贰', '叁', '肆', '伍', '陆', '柒', '捌', '玖'];
const LOWER_DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
const CIRCLE_DIGITS: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
const UPPER_SMALL: [&str; 4] = ["", "拾", "佰", "仟"];
const LOWER_SMALL: [&str; 4] = ["", "十", "百", "千"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitDecimal {
    pub negative: bool,
    pub integer: String,
    pub fraction: String,
}

pub fn split_decimal(input: &str) -> Option<SplitDecimal> {
    let mut cleaned = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            ',' | '，' | '_' => {}
            c if c.is_whitespace() => {}
            '。' => cleaned.push('.'),
            other => cleaned.push(other),
        }
    }
    let (negative, rest) = if let Some(after) = cleaned.strip_prefix('-') {
        (true, after)
    } else if let Some(after) = cleaned.strip_prefix('+') {
        (false, after)
    } else {
        (false, cleaned.as_str())
    };
    let (int_raw, frac_raw) = match rest.split_once('.') {
        Some((left, right)) => (left, right),
        None => (rest, ""),
    };
    if (int_raw.is_empty() && frac_raw.is_empty())
        || !int_raw.bytes().all(|b| b.is_ascii_digit())
        || !frac_raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let trimmed_int = int_raw.trim_start_matches('0');
    let integer = if trimmed_int.is_empty() {
        "0".to_owned()
    } else {
        trimmed_int.to_owned()
    };
    if integer.len() > MAX_INTEGER_DIGITS {
        return None;
    }
    Some(SplitDecimal { negative, integer, fraction: frac_raw.to_owned() })
}

fn add_one_decimal(digits: &str) -> String {
    let mut out: Vec<u8> = digits.bytes().collect();
    let mut carry = 1_u8;
    for byte in out.iter_mut().rev() {
        let sum = (*byte - b'0') + carry;
        *byte = b'0' + (sum % 10);
        carry = sum / 10;
        if carry == 0 {
            break;
        }
    }
    if carry > 0 {
        out.insert(0, b'1');
    }
    String::from_utf8(out).unwrap_or_else(|_| "1".to_owned())
}

fn group_text(group: &str, digits: &[char; 10], small: &[&str; 4]) -> String {
    let padded = format!("{group:0>4}");
    let mut out = String::new();
    let mut pending_zero = false;
    for (idx, byte) in padded.bytes().enumerate() {
        let d = (byte - b'0') as usize;
        if d == 0 {
            pending_zero = !out.is_empty();
            continue;
        }
        if pending_zero {
            out.push(digits[0]);
        }
        pending_zero = false;
        out.push(digits[d]);
        out.push_str(small[3 - idx]);
    }
    out
}

fn is_all_zero(text: &str) -> bool {
    text.bytes().all(|b| b == b'0')
}

fn big_unit(pos: usize, groups: &[&str]) -> &'static str {
    match pos {
        0 => "",
        1 => "万",
        2 => "亿",
        3 => {
            let yi_idx = groups.len().saturating_sub(3);
            if groups.get(yi_idx).is_some_and(|g| is_all_zero(g)) {
                "万亿"
            } else {
                "万"
            }
        }
        4 => "亿亿",
        _ => "",
    }
}

fn integer_text(integer: &str, digits: &[char; 10], small: &[&str; 4]) -> String {
    if is_all_zero(integer) {
        return digits[0].to_string();
    }
    let mut groups: Vec<&str> = Vec::new();
    let mut end = integer.len();
    while end > 0 {
        let start = end.saturating_sub(4);
        groups.push(&integer[start..end]);
        end = start;
    }
    groups.reverse();
    let mut out = String::new();
    let mut zero_gap = false;
    for (idx, &group) in groups.iter().enumerate() {
        let pos = groups.len() - 1 - idx;
        if is_all_zero(group) {
            zero_gap = !out.is_empty();
            continue;
        }
        let starts_zero = format!("{group:0>4}").starts_with('0');
        if !out.is_empty() && (zero_gap || starts_zero) {
            out.push(digits[0]);
        }
        out.push_str(&group_text(group, digits, small));
        out.push_str(big_unit(pos, &groups));
        zero_gap = false;
    }
    out
}

pub fn to_rmb_upper(input: &str) -> Option<String> {
    let split = split_decimal(input)?;
    let d0 = split.fraction.as_bytes().first().map_or(0, |b| b - b'0');
    let d1 = split.fraction.as_bytes().get(1).map_or(0, |b| b - b'0');
    let d2 = split.fraction.as_bytes().get(2).map_or(0, |b| b - b'0');
    let mut cents = u32::from(d0) * 10 + u32::from(d1) + u32::from(d2 >= 5);
    let mut integer = split.integer;
    if cents >= 100 {
        integer = add_one_decimal(&integer);
        cents %= 100;
    }
    let jiao = (cents / 10) as usize;
    let fen = (cents % 10) as usize;
    let has_integer = !is_all_zero(&integer);
    let mut out = if has_integer {
        format!("{}元", integer_text(&integer, &UPPER_DIGITS, &UPPER_SMALL))
    } else {
        String::new()
    };
    if jiao == 0 && fen == 0 {
        if out.is_empty() {
            out.push_str("零元整");
        } else {
            out.push('整');
        }
    } else {
        if jiao > 0 {
            out.push(UPPER_DIGITS[jiao]);
            out.push('角');
        } else if has_integer {
            out.push('零');
        }
        if fen > 0 {
            out.push(UPPER_DIGITS[fen]);
            out.push('分');
        } else {
            out.push('整');
        }
    }
    if split.negative && (has_integer || cents > 0) {
        Some(format!("负{out}"))
    } else {
        Some(out)
    }
}

fn number_text(input: &str, digits: &[char; 10], small: &[&str; 4], trim_ten: bool) -> Option<String> {
    let split = split_decimal(input)?;
    let mut out = integer_text(&split.integer, digits, small);
    let one_ten = format!("{}{}", digits[1], small[1]);
    if trim_ten && let Some(rest) = out.strip_prefix(&one_ten) {
        out = format!("{}{rest}", small[1]);
    }
    let frac = split.fraction.trim_end_matches('0');
    if !frac.is_empty() {
        out.push('点');
        for byte in frac.bytes() {
            out.push(digits[(byte - b'0') as usize]);
        }
    }
    let non_zero = !is_all_zero(&split.integer) || !frac.is_empty();
    if split.negative && non_zero {
        Some(format!("负{out}"))
    } else {
        Some(out)
    }
}

pub fn to_chinese_lower(input: &str) -> Option<String> {
    number_text(input, &LOWER_DIGITS, &LOWER_SMALL, true)
}

pub fn to_chinese_upper(input: &str) -> Option<String> {
    number_text(input, &UPPER_DIGITS, &UPPER_SMALL, false)
}

pub fn to_chinese_digits(input: &str) -> Option<String> {
    let split = split_decimal(input)?;
    let mut out = String::new();
    for byte in split.integer.bytes() {
        out.push(CIRCLE_DIGITS[(byte - b'0') as usize]);
    }
    if !split.fraction.is_empty() {
        out.push('点');
        for byte in split.fraction.bytes() {
            out.push(CIRCLE_DIGITS[(byte - b'0') as usize]);
        }
    }
    let non_zero = !is_all_zero(&split.integer) || !is_all_zero(&split.fraction);
    if split.negative && non_zero {
        Some(format!("负{out}"))
    } else {
        Some(out)
    }
}
