use crate::scrub::key_words;
use crate::security::*;

pub fn has_percent_encoding(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at + 2 < bytes.len() {
        if bytes[at] == b'%' && bytes[at + 1].is_ascii_hexdigit() && bytes[at + 2].is_ascii_hexdigit() {
            return true;
        }
        at += 1;
    }
    false
}

pub(crate) fn is_unicode_format_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
    )
}

pub(crate) fn has_scheme_prefix(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else {
        return false;
    };
    !rest.is_empty()
        && !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

pub(crate) fn is_num_token(label: &str) -> bool {
    if let Some(hex) = label.strip_prefix("0x").or_else(|| label.strip_prefix("0X")) {
        !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else {
        !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit())
    }
}

pub(crate) fn is_address_number(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if !labels.iter().all(|l| is_num_token(l)) {
        return false;
    }
    if labels.len() == 4 {
        return labels.iter().all(|l| l.starts_with('0') || l.parse::<u16>().is_ok_and(|n| n < 256));
    }
    labels.len() == 1
        && host
            .strip_prefix("0x")
            .or_else(|| host.strip_prefix("0X"))
            .is_some_and(|h| (7..=8).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(crate) fn is_ipv6(text: &str) -> bool {
    let inner = text.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(text);
    let inner = inner.split('%').next().unwrap_or(inner);
    inner.contains(':')
        && inner.bytes().any(|b| b.is_ascii_hexdigit())
        && inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        && (inner.contains("::") || inner.split(':').count() == 8)
}

pub(crate) fn is_label_char(ch: char) -> bool {
    ch.is_alphanumeric()
        || matches!(ch, '_' | '-')
        || (!ch.is_ascii()
            && !ch.is_whitespace()
            && !ch.is_control()
            && !is_unicode_format_char(ch)
            && !matches!(
                ch,
                '\u{3000}'..='\u{303f}' | '\u{ff00}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}'
            ))
}

pub(crate) fn is_letter_or_mark(ch: char) -> bool {
    ch.is_alphabetic() || (!ch.is_ascii() && !ch.is_numeric() && is_label_char(ch))
}

pub(crate) fn is_date_letters(label: &str) -> bool {
    let mut bytes = label.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    let low = first.to_ascii_lowercase();
    matches!(low, b'd' | b'm' | b'y' | b'h' | b's') && bytes.all(|b| b.to_ascii_lowercase() == low)
}

pub(crate) fn is_domain(host: &str, addressed: bool) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || !labels.iter().all(|l| !l.is_empty() && l.chars().all(is_label_char)) {
        return false;
    }
    let Some(&last) = labels.last() else {
        return false;
    };
    let lower = last.to_ascii_lowercase();
    if FILE_ENDINGS.contains(&lower.as_str()) {
        return false;
    }
    let char_count = last.chars().count();
    let last_ok = (lower.starts_with("xn--")
        && lower.len() > 4
        && lower[4..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        || lower == "i2p"
        || ((2..=24).contains(&char_count) && last.chars().all(is_letter_or_mark))
        || (char_count == 1 && !last.is_ascii() && last.chars().all(is_letter_or_mark));
    if !last_ok {
        return false;
    }
    addressed || !labels.iter().all(|l| is_date_letters(l))
}

pub(crate) fn is_plain_host(text: &str) -> bool {
    let clean = text.trim_start_matches(['/', '\\']);
    let clean = clean.strip_prefix("*.").unwrap_or(clean);
    if clean.is_empty() || clean.len() > MAX_WORD_LEN {
        return false;
    }
    if is_ipv6(clean) {
        return true;
    }
    if let Some(after_open) = clean.strip_prefix('[') {
        let Some((inside, tail)) = after_open.split_once(']') else {
            return false;
        };
        if !is_ipv6(inside) {
            return false;
        }
        let rest = tail.strip_prefix('.').unwrap_or(tail);
        if rest.is_empty() {
            return true;
        }
        if let Some(after_colon) = rest.strip_prefix(':') {
            let port_len = after_colon.bytes().take_while(|b| b.is_ascii_digit()).count();
            if (1..=5).contains(&port_len) {
                if after_colon[..port_len].parse::<u16>().is_err() {
                    return false;
                }
                let rem = &after_colon[port_len..];
                return rem.is_empty() || rem.starts_with([':', '\\', '/', '?', '#']);
            }
        }
        return rest.starts_with([':', '\\', '/', '?', '#']);
    }
    let split_idx = clean.find(['/', '\\', '?', '#']);
    let (authority, has_rest) = match split_idx {
        Some(i) => (&clean[..i], true),
        None => (clean, false),
    };
    let (raw_host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) => match p.parse::<u16>() {
            Ok(num) => (h, Some(num)),
            Err(_) => return false,
        },
        _ => (authority, None),
    };
    if raw_host.contains(':') {
        return false;
    }
    let host = raw_host.strip_suffix('.').unwrap_or(raw_host);
    if host.is_empty() || !host.split('.').all(|l| !l.is_empty() && l.chars().all(is_label_char)) {
        return false;
    }
    if host.eq_ignore_ascii_case("localhost") || is_address_number(host) {
        return true;
    }
    if is_domain(host, port.is_some() || has_rest) {
        return true;
    }
    if let Some(p) = port
        && (p == 22 || p >= 80)
    {
        return host.chars().any(|c| !c.is_ascii_digit() && c != '.') || host.contains('.') || host.len() > 7;
    }
    has_rest && host.contains('.') && host.chars().any(is_letter_or_mark)
}

pub(crate) fn is_web_number(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "ws" | "wss" | "ftp")
        && rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

pub(crate) fn is_host_token(text: &str) -> bool {
    if text.len() > MAX_WORD_LEN || is_web_number(text) || is_plain_host(text) {
        return true;
    }
    if let Some((before_at, rest)) = text.rsplit_once('@')
        && !before_at.is_empty()
    {
        let qualified = rest.contains([':', '/', '?', '#']) || before_at.contains(':');
        return qualified && (is_plain_host(rest) || rest.split_once(':').is_some_and(|(h, _)| is_plain_host(h)));
    }
    if let Some((scheme, after_colon)) = text.split_once(':')
        && scheme.len() >= 2
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        let rest = after_colon.trim_start_matches(['/', '\\']);
        let slashes = after_colon.len() - rest.len();
        if !rest.is_empty() && !rest.bytes().all(|b| b.is_ascii_digit()) {
            return slashes > 0 || is_plain_host(rest);
        }
    }
    false
}

pub(crate) fn is_port_token(text: &str) -> bool {
    (2..=5).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()) && text.parse::<u16>().is_ok()
}

pub(crate) fn normalize_templates(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let colon = bytes[i] == b':';
        let mut start = if colon { i + 1 } else { i };
        if start < bytes.len() && bytes[start] == b'$' {
            start += 1;
        }
        if start < bytes.len()
            && bytes[start] == b'{'
            && let Some(rel_end) = text[start + 1..].find('}')
        {
            let inner = &text[start + 1..start + 1 + rel_end];
            if !inner.contains('{') && !inner.chars().any(char::is_whitespace) {
                if !colon {
                    out.push('x');
                }
                i = start + 2 + rel_end;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap_or(' ');
        match ch {
            '\u{3002}' | '\u{ff0e}' | '\u{ff61}' => out.push('.'),
            '"' | '\'' | '<' | '>' | '`' => {}
            other => out.push(other),
        }
        i += ch.len_utf8();
    }
    out
}

pub fn reads_like_host(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text.len() > MAX_HOST_TEXT
        || has_percent_encoding(text)
        || text.contains('\t')
        || text.chars().any(is_unicode_format_char)
    {
        return true;
    }
    let cleaned = normalize_templates(text);
    cleaned.split([',', ';', '|', '(', ')', '\n', '\u{ff0c}', '\u{ff1b}', '\u{3001}', '\u{ff08}', '\u{ff09}']).any(
        |part| {
            let words: Vec<&str> = part.split_whitespace().collect();
            words.iter().any(|w| w.len() > MAX_WORD_LEN || (w.contains('/') && is_host_token(w)))
                || (!words.is_empty()
                    && words.iter().any(|w| is_host_token(w))
                    && words.iter().all(|w| is_host_token(w) || is_port_token(w)))
        },
    )
}

pub(crate) fn names_address(key: &str) -> bool {
    key_words(key)
        .iter()
        .any(|word| ADDRESS_WORDS.contains(&word.as_str()) || word.ends_with("url") || word.ends_with("uri"))
}

pub(crate) fn names_host_key(key: &str) -> bool {
    let words = key_words(key);
    let last_bad = words.last().is_some_and(|w| NOT_HOST_WORDS.contains(&w.as_str()));
    !last_bad && words.iter().any(|w| HOST_WORDS.contains(&w.as_str()))
}

pub(crate) fn is_simple_host_value(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    if low.starts_with("localhost") || low.starts_with('[') {
        return is_plain_host(text);
    }
    let before_path = text.split('/').next().unwrap_or(text);
    let host = before_path.rsplit_once(':').map_or(before_path, |(h, p)| {
        if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { h } else { before_path }
    });
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

pub(crate) fn is_address_value(name: &str, text: &str, beside_key: bool) -> bool {
    if names_address(name) || has_scheme_prefix(text) {
        return true;
    }
    if names_host_key(name) {
        return beside_key || is_simple_host_value(text);
    }
    beside_key && reads_like_host(text)
}

pub(crate) fn shown(text: &str) -> String {
    let count = text.chars().count();
    if count <= MAX_SHOWN {
        return text.to_owned();
    }
    let head: String = text.chars().take(MAX_SHOWN - 40).collect();
    let tail: String = text.chars().skip(count - 40).collect();
    format!("{head}\u{2026}{tail}")
}
