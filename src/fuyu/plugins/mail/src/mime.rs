use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};

pub const MAX_HEADER_CHARS: usize = 1000;
pub const MAX_FILENAME_CHARS: usize = 150;

pub fn cut_utf8(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((idx, _)) => text[..idx].to_owned(),
        None => text.to_owned(),
    }
}

pub fn begins_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start))
}

pub fn cut_bytes_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn decode_charset(charset: &str, bytes: &[u8]) -> String {
    let lower = charset
        .split('*')
        .next()
        .unwrap_or(charset)
        .trim()
        .to_ascii_lowercase();
    if matches!(lower.as_str(), "iso-8859-1" | "latin1" | "latin-1" | "windows-1252" | "cp1252") {
        return bytes.iter().map(|&b| char::from(b)).collect();
    }
    match std::str::from_utf8(bytes) {
        Ok(valid) => valid.to_owned(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

pub fn decode_quoted_printable(input: &[u8], underscore_space: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b = input[i];
        if underscore_space && b == b'_' {
            out.push(b' ');
            i += 1;
        } else if b == b'=' {
            if i + 2 < input.len() && input[i + 1] == b'\r' && input[i + 2] == b'\n' {
                i += 3;
            } else if i + 1 < input.len() && input[i + 1] == b'\n' {
                i += 2;
            } else if i + 2 < input.len() {
                let hi = (input[i + 1] as char).to_digit(16);
                let lo = (input[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push(((h << 4) | l) as u8);
                    i += 3;
                } else {
                    out.push(b'=');
                    i += 1;
                }
            } else {
                out.push(b'=');
                i += 1;
            }
        } else {
            out.push(b);
            i += 1;
        }
    }
    out
}

pub fn decode_base64_loose(input: &str) -> Option<Vec<u8>> {
    let cleaned: String = input.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    STANDARD
        .decode(&cleaned)
        .or_else(|_| STANDARD_NO_PAD.decode(cleaned.trim_end_matches('=')))
        .ok()
}

pub fn decode_transfer_encoding(encoding: &str, raw: &[u8]) -> Result<Vec<u8>, &'static str> {
    match encoding.trim().to_ascii_lowercase().as_str() {
        "" | "7bit" | "8bit" | "binary" => Ok(raw.to_vec()),
        "quoted-printable" => Ok(decode_quoted_printable(raw, false)),
        "base64" => {
            let text = String::from_utf8_lossy(raw);
            decode_base64_loose(&text).ok_or("error.bodyDecode")
        }
        _ => Ok(raw.to_vec()),
    }
}

pub fn encoded_word(rest: &str) -> Option<(&str, &str, &str, usize)> {
    let inner = rest.strip_prefix("=?")?;
    let q1 = inner.find('?')?;
    let charset = &inner[..q1];
    if charset.is_empty() || charset.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let after_q1 = &inner[q1 + 1..];
    let q2 = after_q1.find('?')?;
    let enc = &after_q1[..q2];
    if !matches!(enc, "b" | "B" | "q" | "Q") {
        return None;
    }
    let after_q2 = &after_q1[q2 + 1..];
    let end = after_q2.find("?=")?;
    let payload = &after_q2[..end];
    if payload.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let consumed = 2 + q1 + 1 + q2 + 1 + end + 2;
    Some((charset, enc, payload, consumed))
}

pub fn word_bytes(how: &str, payload: &str) -> Option<Vec<u8>> {
    if how.eq_ignore_ascii_case("b") {
        decode_base64_loose(payload)
    } else {
        Some(decode_quoted_printable(payload.as_bytes(), true))
    }
}

pub fn decode_rfc2047(raw: &str) -> String {
    let mut result = String::with_capacity(raw.len());
    let mut idx = 0;
    let mut pending_ws = String::new();
    let mut prev_was_encoded = false;
    let mut accum_charset = String::new();
    let mut accum_bytes: Vec<u8> = Vec::new();

    let flush_accum = |out: &mut String, charset: &mut String, bytes: &mut Vec<u8>| {
        if !bytes.is_empty() {
            out.push_str(&decode_charset(charset, bytes));
            bytes.clear();
            charset.clear();
        }
    };

    while idx < raw.len() {
        let slice = &raw[idx..];
        if let Some((charset, enc, payload, consumed)) = encoded_word(slice)
            && let Some(bytes) = word_bytes(enc, payload)
        {
            if !prev_was_encoded && !pending_ws.is_empty() {
                flush_accum(&mut result, &mut accum_charset, &mut accum_bytes);
                result.push_str(&pending_ws);
            }
            pending_ws.clear();
            let norm_cs = charset.to_ascii_lowercase();
            if !accum_bytes.is_empty() && accum_charset != norm_cs {
                flush_accum(&mut result, &mut accum_charset, &mut accum_bytes);
            }
            accum_charset = norm_cs;
            accum_bytes.extend_from_slice(&bytes);
            prev_was_encoded = true;
            idx += consumed;
            continue;
        }
        let ch = slice.chars().next().unwrap_or('\0');
        let step = ch.len_utf8().max(1);
        if ch.is_ascii_whitespace() {
            pending_ws.push(ch);
        } else {
            flush_accum(&mut result, &mut accum_charset, &mut accum_bytes);
            if !pending_ws.is_empty() {
                result.push_str(&pending_ws);
                pending_ws.clear();
            }
            prev_was_encoded = false;
            result.push(ch);
        }
        idx += step;
    }
    flush_accum(&mut result, &mut accum_charset, &mut accum_bytes);
    if !pending_ws.is_empty() {
        result.push_str(&pending_ws);
    }
    result
}

pub fn display_header(raw: &str) -> String {
    let decoded = decode_rfc2047(raw);
    let mut folded = String::with_capacity(decoded.len());
    let mut in_space = false;
    for ch in decoded.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !folded.is_empty() {
                in_space = true;
            }
        } else {
            if in_space {
                folded.push(' ');
                in_space = false;
            }
            folded.push(ch);
        }
    }
    cut_utf8(&folded, MAX_HEADER_CHARS)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedHeaders {
    pub from: String,
    pub reply_to: String,
    pub subject: String,
    pub date_ms: Option<i64>,
    pub message_id: String,
    pub references: String,
    pub content_type: String,
    pub transfer_encoding: String,
}

pub fn unfold_header_lines(raw: &str) -> Vec<(String, String)> {
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in raw.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            break;
        }
        if (line.starts_with(' ') || line.starts_with('\t'))
            && let Some((_, last_val)) = fields.last_mut()
        {
            last_val.push(' ');
            last_val.push_str(line.trim());
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            fields.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    fields
}

pub fn parse_headers(raw: &str) -> ParsedHeaders {
    let mut out = ParsedHeaders::default();
    for (name, value) in unfold_header_lines(raw) {
        match name.as_str() {
            "from" if out.from.is_empty() => out.from = display_header(&value),
            "reply-to" if out.reply_to.is_empty() => out.reply_to = display_header(&value),
            "subject" if out.subject.is_empty() => out.subject = display_header(&value),
            "date" if out.date_ms.is_none() => out.date_ms = parse_mail_date(&value),
            "message-id" if out.message_id.is_empty() => out.message_id = value.trim().to_owned(),
            "references" if out.references.is_empty() => out.references = value.trim().to_owned(),
            "content-type" if out.content_type.is_empty() => out.content_type = value,
            "content-transfer-encoding" if out.transfer_encoding.is_empty() => {
                out.transfer_encoding = value;
            }
            _ => {}
        }
    }
    out
}

pub fn parse_mail_date(raw: &str) -> Option<i64> {
    let cleaned: String = raw
        .split('(')
        .next()
        .unwrap_or(raw)
        .replace(',', " ");
    let words = cleaned.split_whitespace().flat_map(|word| {
        let zone = word.starts_with(['+', '-']);
        word.split(move |ch| ch == '-' && !zone)
    });
    let tokens: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let start = if tokens
        .first()
        .is_some_and(|t| t.bytes().all(|b| b.is_ascii_alphabetic()))
    {
        1
    } else {
        0
    };
    if tokens.len() < start + 4 {
        return None;
    }
    let day: u32 = tokens.get(start)?.parse().ok()?;
    let month: u32 = match tokens.get(start + 1)?.to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let mut year: i64 = tokens.get(start + 2)?.parse().ok()?;
    if year < 100 {
        year += if year >= 70 { 1900 } else { 2000 };
    }
    if !(1970..=2200).contains(&year) || !(1..=31).contains(&day) {
        return None;
    }
    let mut hms = tokens.get(start + 3)?.split(':');
    let hour: i64 = hms.next()?.parse().ok()?;
    let minute: i64 = hms.next()?.parse().ok()?;
    let second: i64 = hms.next().unwrap_or("0").parse().ok()?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let tz_minutes: i64 = match tokens.get(start + 4).copied().unwrap_or("+0000") {
        "GMT" | "UTC" | "UT" | "Z" => 0,
        tz if (tz.starts_with('+') || tz.starts_with('-')) && tz.len() == 5 => {
            let sign = if tz.starts_with('-') { -1 } else { 1 };
            let hh: i64 = tz[1..3].parse().ok()?;
            let mm: i64 = tz[3..5].parse().ok()?;
            sign * (hh * 60 + mm)
        }
        _ => 0,
    };
    let days = days_from_civil(year, month, day)?;
    let secs = days * 86_400 + hour * 3_600 + minute * 60 + second - tz_minutes * 60;
    Some(secs * 1_000)
}

pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    let m = i64::from(month);
    let d = i64::from(day);
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

pub fn decode_rfc2231_filename(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    if let Some((charset_part, rest)) = trimmed.split_once('\'')
        && let Some((_, encoded)) = rest.split_once('\'')
    {
        let bytes = percent_decode(encoded);
        return display_header(&decode_charset(charset_part, &bytes));
    }
    if trimmed.contains("=?") {
        return display_header(trimmed);
    }
    if trimmed.contains('%') {
        let bytes = percent_decode(trimmed);
        if let Ok(utf8) = std::str::from_utf8(&bytes) {
            return display_header(utf8);
        }
    }
    display_header(trimmed)
}

pub fn percent_decode(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn is_windows_reserved(stem: &str) -> bool {
    let upper = stem.trim().to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn safe_file_name(raw: &str) -> String {
    let decoded = decode_rfc2231_filename(raw);
    let mut cleaned: String = decoded
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_owned();
    if cleaned.is_empty() || cleaned.chars().all(|c| c == '.' || c == '_') {
        return "attachment".to_owned();
    }
    let stem = cleaned.split('.').next().unwrap_or(&cleaned);
    if is_windows_reserved(stem) {
        cleaned.insert(0, '_');
    }
    if cleaned.chars().count() <= MAX_FILENAME_CHARS {
        return cleaned;
    }
    if let Some((base, ext)) = cleaned.rsplit_once('.')
        && !base.is_empty()
        && ext.chars().count() <= 20
    {
        let keep = MAX_FILENAME_CHARS.saturating_sub(ext.chars().count() + 1);
        let head = cut_utf8(base, keep).trim_end_matches(['.', ' ']).to_owned();
        if !head.is_empty() {
            return format!("{head}.{ext}");
        }
    }
    cut_utf8(&cleaned, MAX_FILENAME_CHARS)
}

pub fn numbered_file_name(safe_name: &str, attempt: usize) -> String {
    if attempt <= 1 {
        return safe_name.to_owned();
    }
    match safe_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({attempt}).{ext}"),
        _ => format!("{safe_name} ({attempt})"),
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    let (unit, name) = match bytes {
        0..KB => return format!("{bytes} B"),
        KB..1_048_576 => (KB, "KB"),
        _ => (KB * KB, "MB"),
    };
    let tenths = (bytes * 10 + unit / 2) / unit;
    format!("{}.{} {name}", tenths / 10, tenths % 10)
}
