const REDACTED: &str = "[REDACTED]";
const REDACTED_EMAIL: &str = "[REDACTED_EMAIL]";
const MAX_INPUT_BYTES: usize = 16 * 1024;
const LOOKAHEAD_BYTES: usize = 512;

pub fn redact_sensitive(raw: &str) -> String {
    let truncated = raw.len() > MAX_INPUT_BYTES;
    let input = clip_bytes(raw, MAX_INPUT_BYTES + LOOKAHEAD_BYTES);
    let s1 = mask_url_userinfo(input);
    let s2 = mask_auth_headers(&s1);
    let s3 = mask_kv_pairs(&s2);
    let s4 = mask_prefixed_tokens(&s3);
    let out = mask_emails(&s4);
    if truncated && out.len() > MAX_INPUT_BYTES {
        clip_preserving_tags(&out, MAX_INPUT_BYTES).to_owned()
    } else {
        out
    }
}

fn clip_preserving_tags(text: &str, max: usize) -> &str {
    let mut end = clip_bytes(text, max).len();
    for tag in [REDACTED_EMAIL, REDACTED] {
        let from = end.saturating_sub(tag.len() - 1);
        if let Some(rel) = text[from..].find(tag) {
            let tag_start = from + rel;
            let tag_end = tag_start + tag.len();
            if tag_start < end && end < tag_end {
                end = tag_end;
                break;
            }
        }
    }
    &text[..end]
}

fn clip_bytes(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

fn is_stop_byte(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(b, b'&' | b';' | b',' | b')' | b']' | b'}' | b'"' | b'\'' | b'<' | b'>')
}

fn already_redacted_len(slice: &str) -> Option<usize> {
    [REDACTED, REDACTED_EMAIL].into_iter().find_map(|tag| {
        slice
            .strip_prefix(tag)
            .filter(|rest| rest.as_bytes().first().is_none_or(|&b| is_stop_byte(b)))
            .map(|_| tag.len())
    })
}

fn is_sensitive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "token"
            | "key"
            | "apikey"
            | "api_key"
            | "api-key"
            | "secret"
            | "password"
            | "passwd"
            | "pwd"
            | "authorization"
            | "cookie"
            | "set-cookie"
            | "credential"
            | "credentials"
            | "client_secret"
            | "client-secret"
            | "access_key"
            | "access-key"
            | "private_key"
            | "private-key"
            | "device_key"
            | "device-key"
            | "auth"
    ) {
        return true;
    }
    const SUFFIXES: &[&str] = &[
        "_token",
        "-token",
        "_secret",
        "-secret",
        "_password",
        "-password",
        "_passwd",
        "-passwd",
        "_apikey",
        "-apikey",
        "api_key",
        "api-key",
        "_access_key",
        "-access-key",
        "_private_key",
        "-private-key",
        "_device_key",
        "-device-key",
        "_credential",
        "-credential",
        "_credentials",
        "-credentials",
        "_auth_key",
        "-auth-key",
    ];
    SUFFIXES.iter().any(|suffix| lower.ends_with(suffix))
}

fn is_harmless_value(val: &str) -> bool {
    matches!(
        val,
        "-" | "null"
            | "true"
            | "false"
            | "none"
            | "None"
            | "[REDACTED]"
            | "[REDACTED_EMAIL]"
            | "Bearer"
            | "Basic"
    )
}

fn mask_url_userinfo(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    while pos < bytes.len() {
        let Some(rel) = input[pos..].find("://") else {
            out.push_str(&input[pos..]);
            break;
        };
        let after = pos + rel + 3;
        out.push_str(&input[pos..after]);
        let mut scan = after;
        let mut at_idx = None;
        while scan < bytes.len() {
            let b = bytes[scan];
            if b == b'@' {
                at_idx = Some(scan);
                break;
            }
            if b.is_ascii_whitespace()
                || matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | b')' | b']' | b'>')
            {
                break;
            }
            scan += 1;
        }
        if let Some(at) = at_idx
            && at > after
        {
            out.push_str(REDACTED);
            out.push('@');
            pos = at + 1;
            continue;
        }
        pos = after;
    }
    out
}

fn mask_auth_headers(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    while pos < bytes.len() {
        let boundary = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let hit = boundary.then(|| {
            ["bearer", "basic"].into_iter().find(|scheme| {
                input
                    .get(pos..pos + scheme.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
            })
        }).flatten();
        if let Some(scheme) = hit {
            let mut ws = pos + scheme.len();
            while ws < bytes.len() && matches!(bytes[ws], b' ' | b'\t') {
                ws += 1;
            }
            if ws > pos + scheme.len() && ws < bytes.len() && !is_stop_byte(bytes[ws]) {
                if let Some(len) = already_redacted_len(&input[ws..]) {
                    out.push_str(&input[pos..ws + len]);
                    pos = ws + len;
                    continue;
                }
                let mut end = ws;
                while end < bytes.len() && !is_stop_byte(bytes[end]) {
                    end += 1;
                }
                out.push_str(&input[pos..ws]);
                out.push_str(REDACTED);
                pos = end;
                continue;
            }
        }
        let Some(ch) = input[pos..].chars().next() else { break };
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn mask_kv_pairs(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    while pos < bytes.len() {
        let boundary = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        if boundary && bytes[pos].is_ascii_alphabetic() {
            let mut key_end = pos + 1;
            while key_end < bytes.len() && is_ident_byte(bytes[key_end]) {
                key_end += 1;
            }
            if is_sensitive_name(&input[pos..key_end]) {
                let mut cur = key_end;
                if cur < bytes.len() && matches!(bytes[cur], b'"' | b'\'') {
                    cur += 1;
                }
                while cur < bytes.len() && matches!(bytes[cur], b' ' | b'\t') {
                    cur += 1;
                }
                if cur < bytes.len() && matches!(bytes[cur], b'=' | b':') {
                    cur += 1;
                    while cur < bytes.len() && matches!(bytes[cur], b' ' | b'\t') {
                        cur += 1;
                    }
                    if cur < bytes.len() && matches!(bytes[cur], b'"' | b'\'') {
                        let quote = bytes[cur];
                        let val_start = cur + 1;
                        let mut val_end = val_start;
                        while val_end < bytes.len() && bytes[val_end] != quote {
                            if bytes[val_end] == b'\\' && val_end + 1 < bytes.len() {
                                let step = input[val_end + 1..].chars().next().map_or(1, char::len_utf8);
                                val_end += 1 + step;
                            } else {
                                val_end += 1;
                            }
                        }
                        if val_end > val_start && !is_harmless_value(&input[val_start..val_end]) {
                            out.push_str(&input[pos..val_start]);
                            out.push_str(REDACTED);
                            if val_end < bytes.len() {
                                out.push(quote as char);
                                pos = val_end + 1;
                            } else {
                                pos = val_end;
                            }
                            continue;
                        }
                    } else if cur < bytes.len() && !is_stop_byte(bytes[cur]) {
                        if let Some(len) = already_redacted_len(&input[cur..]) {
                            out.push_str(&input[pos..cur + len]);
                            pos = cur + len;
                            continue;
                        }
                        let mut val_end = cur;
                        while val_end < bytes.len() && !is_stop_byte(bytes[val_end]) {
                            val_end += 1;
                        }
                        if !is_harmless_value(&input[cur..val_end]) {
                            out.push_str(&input[pos..cur]);
                            out.push_str(REDACTED);
                            pos = val_end;
                            continue;
                        }
                    }
                }
            }
        }
        let Some(ch) = input[pos..].chars().next() else { break };
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn mask_prefixed_tokens(input: &str) -> String {
    const PREFIXES: &[(&str, usize)] = &[
        ("github_pat_", 10),
        ("sk-", 12),
        ("ghp_", 10),
        ("gho_", 10),
        ("ghu_", 10),
        ("ghs_", 10),
        ("ghr_", 10),
        ("xoxb-", 10),
        ("xoxp-", 10),
        ("xoxa-", 10),
        ("xoxr-", 10),
        ("AIza", 20),
        ("AKIA", 16),
    ];
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    while pos < bytes.len() {
        let boundary = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let hit = boundary
            .then(|| {
                PREFIXES.iter().find_map(|&(prefix, min_rest)| {
                    if !input[pos..].starts_with(prefix) {
                        return None;
                    }
                    let mut end = pos + prefix.len();
                    while end < bytes.len() && is_token_byte(bytes[end]) {
                        end += 1;
                    }
                    (end - (pos + prefix.len()) >= min_rest).then_some(end)
                })
            })
            .flatten();
        if let Some(end) = hit {
            out.push_str(REDACTED);
            pos = end;
            continue;
        }
        let Some(ch) = input[pos..].chars().next() else { break };
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn is_email_local(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_email_host(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')
}

fn valid_domain(domain: &str) -> bool {
    if domain.is_empty()
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.starts_with('-')
        || domain.ends_with('-')
        || domain.contains("..")
    {
        return false;
    }
    let Some(dot) = domain.rfind('.') else {
        return false;
    };
    let tld = &domain[dot + 1..];
    (2..=24).contains(&tld.len()) && tld.bytes().all(|b| b.is_ascii_alphabetic())
}

fn mask_emails(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut spans = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes[pos] == b'@' {
            let mut start = pos;
            while start > 0 && is_email_local(bytes[start - 1]) {
                start -= 1;
            }
            let mut end = pos + 1;
            while end < bytes.len() && is_email_host(bytes[end]) {
                end += 1;
            }
            while end > pos + 1 && bytes[end - 1] == b'.' {
                end -= 1;
            }
            let ok_left = start < pos && (start == 0 || bytes[start - 1] != b'/');
            if ok_left && valid_domain(&input[pos + 1..end]) {
                spans.push((start, end));
                pos = end;
                continue;
            }
        }
        pos += 1;
    }
    if spans.is_empty() {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    for (start, end) in spans {
        if start >= cursor {
            out.push_str(&input[cursor..start]);
            out.push_str(REDACTED_EMAIL);
            cursor = end;
        }
    }
    out.push_str(&input[cursor..]);
    out
}
