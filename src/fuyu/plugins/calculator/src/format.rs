use crate::expr::try_eval;

pub fn parse_number(input: &str) -> Option<f64> {
    let mut cleaned = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            ',' | '，' | '_' => {}
            c if c.is_whitespace() => {}
            '。' => cleaned.push('.'),
            other => cleaned.push(other),
        }
    }
    if cleaned.is_empty() || !is_plain_float_syntax(&cleaned) {
        return None;
    }
    let value = cleaned.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

fn is_plain_float_syntax(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut pos = 0;
    if pos < bytes.len() && matches!(bytes[pos], b'+' | b'-') {
        pos += 1;
    }
    if pos >= bytes.len() {
        return false;
    }
    if bytes[pos].is_ascii_digit() {
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'.' {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                pos += 1;
            }
        }
    } else if bytes[pos] == b'.' {
        pos += 1;
        let start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == start {
            return false;
        }
    } else {
        return false;
    }
    if pos < bytes.len() && matches!(bytes[pos], b'e' | b'E') {
        pos += 1;
        if pos < bytes.len() && matches!(bytes[pos], b'+' | b'-') {
            pos += 1;
        }
        let start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == start {
            return false;
        }
    }
    pos == bytes.len()
}

pub fn is_plain_number(input: &str) -> bool {
    parse_number(input).is_some()
}

pub fn parse_value(input: &str) -> Option<f64> {
    if let Some(plain) = parse_number(input) {
        return Some(plain);
    }
    if input.trim().is_empty() {
        return None;
    }
    try_eval(input).filter(|v| v.is_finite())
}

fn trim_zeros(text: &str) -> String {
    if !text.contains('.') || text.contains('e') {
        return text.to_owned();
    }
    let trimmed = text.trim_end_matches('0');
    trimmed.strip_suffix('.').unwrap_or(trimmed).to_owned()
}

pub fn group_thousands(whole: &str) -> String {
    let (sign, digits) = match whole.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", whole),
    };
    let len = digits.len();
    if len <= 3 {
        return whole.to_owned();
    }
    let mut out = String::with_capacity(whole.len() + len / 3);
    out.push_str(sign);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn format_number(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "—".to_owned()
        } else if value > 0.0 {
            "∞".to_owned()
        } else {
            "-∞".to_owned()
        };
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let digits = digits.max(1);
    let abs = value.abs();
    if !(1e-9..1e15).contains(&abs) {
        let prec = digits.min(12).saturating_sub(1);
        let sci = format!("{value:.prec$e}");
        if let Some((mantissa, exp)) = sci.split_once('e') {
            let exp_num = exp.parse::<i32>().unwrap_or(0);
            return format!("{}e{exp_num}", trim_zeros(mantissa));
        }
        return sci;
    }
    let whole_digits = abs.log10().floor() as i32 + 1;
    let sig = (digits as i32).max(whole_digits).clamp(1, 15) as usize;
    let sci_prec = sig.saturating_sub(1);
    let precise = format!("{value:.sci_prec$e}").parse::<f64>().unwrap_or(value);
    let decimals = (digits as i32 - whole_digits).clamp(0, 20) as usize;
    let fixed = trim_zeros(&format!("{precise:.decimals$}"));
    if fixed == "-0" {
        return "0".to_owned();
    }
    match fixed.split_once('.') {
        Some((whole, frac)) => format!("{}.{frac}", group_thousands(whole)),
        None => group_thousands(&fixed),
    }
}

pub fn format_plain(value: f64, digits: usize) -> String {
    format_number(value, digits).replace(',', "")
}

pub fn format_money(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    if value.abs() >= 1e15 {
        return format_number(value, 10);
    }
    let rounded = (value * 100.0).round() / 100.0;
    let clean = if rounded == 0.0 { 0.0 } else { rounded };
    let fixed = format!("{clean:.2}");
    match fixed.split_once('.') {
        Some((whole, frac)) => format!("{}.{frac}", group_thousands(whole)),
        None => group_thousands(&fixed),
    }
}

pub fn format_amount(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    if value.abs() >= 1.0 {
        format_money(value)
    } else {
        format_number(value, 4)
    }
}
