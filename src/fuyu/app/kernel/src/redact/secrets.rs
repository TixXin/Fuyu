const REDACTED: &str = "[REDACTED]";
const REDACTED_EMAIL: &str = "[REDACTED_EMAIL]";

pub fn redact_sensitive(raw: &str) -> String {
    let step1 = redact_url_credentials(raw);
    let step2 = redact_auth_schemes(&step1);
    let step3 = redact_key_values(&step2);
    let step4 = redact_known_prefixes(&step3);
    redact_emails(&step4)
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

fn is_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

fn is_email_local_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_email_domain_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')
}

fn is_value_stop_byte(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b'&' | b';' | b',' | b')' | b']' | b'}' | b'"' | b'\'' | b'<' | b'>'
        )
}

fn redacted_prefix_len(slice: &str) -> Option<usize> {
    [REDACTED, REDACTED_EMAIL].into_iter().find_map(|marker| {
        slice
            .strip_prefix(marker)
            .filter(|rest| {
                rest.as_bytes()
                    .first()
                    .is_none_or(|&b| is_value_stop_byte(b))
            })
            .map(|_| marker.len())
    })
}

fn is_sensitive_key(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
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
            | "proxy-authorization"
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
            | "accesstoken"
            | "refreshtoken"
            | "authtoken"
            | "sessiontoken"
            | "idtoken"
            | "accesskey"
            | "secretkey"
            | "secretaccesskey"
            | "privatekey"
            | "clientsecret"
            | "devicekey"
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

fn after_scheme(input: &str, key: &str, from: usize, end: usize) -> Option<usize> {
    let lower = key.to_ascii_lowercase();
    if !matches!(lower.as_str(), "authorization" | "proxy-authorization")
        || !input[from..end]
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b == b'-')
    {
        return None;
    }
    let bytes = input.as_bytes();
    let mut start = end;
    while start < bytes.len() && matches!(bytes[start], b' ' | b'\t') {
        start += 1;
    }
    let mut stop = start;
    while stop < bytes.len() && !is_value_stop_byte(bytes[stop]) {
        stop += 1;
    }
    (start > end && stop > start).then_some(stop)
}

fn redact_url_credentials(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if let Some(rel) = input[i..].find("://") {
            let sep = i + rel + 3;
            out.push_str(&input[i..sep]);
            let mut end = sep;
            let mut at_pos = None;
            while end < bytes.len() {
                let b = bytes[end];
                if b == b'@' {
                    at_pos = Some(end);
                    break;
                }
                if b.is_ascii_whitespace()
                    || matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | b')' | b']' | b'>')
                {
                    break;
                }
                end += 1;
            }
            if let Some(at) = at_pos
                && at > sep
            {
                out.push_str(REDACTED);
                out.push('@');
                i = at + 1;
                continue;
            }
            i = sep;
        } else {
            out.push_str(&input[i..]);
            break;
        }
    }
    out
}

fn redact_auth_schemes(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev_ok = i == 0 || !is_key_byte(bytes[i - 1]);
        let matched = if prev_ok {
            ["bearer", "basic"].into_iter().find(|scheme| {
                input
                    .get(i..i + scheme.len())
                    .is_some_and(|slice| slice.eq_ignore_ascii_case(scheme))
            })
        } else {
            None
        };
        if let Some(scheme) = matched {
            let after_scheme = i + scheme.len();
            let mut ws = after_scheme;
            while ws < bytes.len() && matches!(bytes[ws], b' ' | b'\t') {
                ws += 1;
            }
            if ws > after_scheme && ws < bytes.len() && !is_value_stop_byte(bytes[ws]) {
                if let Some(len) = redacted_prefix_len(&input[ws..]) {
                    out.push_str(&input[i..ws + len]);
                    i = ws + len;
                    continue;
                }
                let mut end = ws;
                while end < bytes.len() && !is_value_stop_byte(bytes[end]) {
                    end += 1;
                }
                out.push_str(&input[i..ws]);
                out.push_str(REDACTED);
                i = end;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn redact_key_values(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev_ok = i == 0 || !is_key_byte(bytes[i - 1]);
        if prev_ok && bytes[i].is_ascii_alphabetic() {
            let mut key_end = i + 1;
            while key_end < bytes.len() && is_key_byte(bytes[key_end]) {
                key_end += 1;
            }
            let key = &input[i..key_end];
            if is_sensitive_key(key) {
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
                                val_end += 2;
                            } else {
                                val_end += 1;
                            }
                        }
                        if val_end > val_start {
                            let val = &input[val_start..val_end];
                            if !is_benign_literal(val) {
                                out.push_str(&input[i..val_start]);
                                out.push_str(REDACTED);
                                if val_end < bytes.len() {
                                    out.push(quote as char);
                                    i = val_end + 1;
                                } else {
                                    i = val_end;
                                }
                                continue;
                            }
                        }
                    } else if cur < bytes.len() && !is_value_stop_byte(bytes[cur]) {
                        if let Some(len) = redacted_prefix_len(&input[cur..]) {
                            out.push_str(&input[i..cur + len]);
                            i = cur + len;
                            continue;
                        }
                        let val_start = cur;
                        let mut val_end = val_start;
                        while val_end < bytes.len() && !is_value_stop_byte(bytes[val_end]) {
                            val_end += 1;
                        }
                        let val = &input[val_start..val_end];
                        if !is_benign_literal(val) {
                            out.push_str(&input[i..val_start]);
                            out.push_str(REDACTED);
                            i = after_scheme(input, key, val_start, val_end).unwrap_or(val_end);
                            continue;
                        }
                    }
                }
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn is_benign_literal(val: &str) -> bool {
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

fn redact_known_prefixes(input: &str) -> String {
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
        ("gsk_", 20),
        ("hf_", 20),
        ("pplx-", 20),
        ("LTAI", 12),
        ("AKLT", 16),
        ("AKID", 16),
        ("eyJhbGci", 12),
    ];
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev_ok = i == 0 || !is_key_byte(bytes[i - 1]);
        let matched = if prev_ok {
            PREFIXES.iter().find_map(|&(prefix, min_rest)| {
                if input[i..].starts_with(prefix) {
                    let mut end = i + prefix.len();
                    while end < bytes.len() && is_token_byte(bytes[end]) {
                        end += 1;
                    }
                    let rest = end - (i + prefix.len());
                    (rest >= min_rest).then_some(end)
                } else {
                    None
                }
            })
        } else {
            None
        };
        if let Some(end) = matched {
            out.push_str(REDACTED);
            i = end;
            continue;
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn is_scale(domain: &str) -> bool {
    matches!(domain.as_bytes(), [b'1'..=b'9', b'x', b'.', ..])
}

fn is_valid_email_domain(domain: &str) -> bool {
    if domain.is_empty()
        || is_scale(domain)
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.starts_with('-')
        || domain.ends_with('-')
    {
        return false;
    }
    let Some(dot) = domain.rfind('.') else {
        return false;
    };
    let tld = &domain[dot + 1..];
    (2..=24).contains(&tld.len())
        && tld.bytes().all(|b| b.is_ascii_alphabetic())
        && !domain.contains("..")
}

fn redact_emails(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' {
            let mut local_start = i;
            while local_start > 0 && is_email_local_byte(bytes[local_start - 1]) {
                local_start -= 1;
            }
            let mut domain_end = i + 1;
            while domain_end < bytes.len() && is_email_domain_byte(bytes[domain_end]) {
                domain_end += 1;
            }
            while domain_end > i + 1 && bytes[domain_end - 1] == b'.' {
                domain_end -= 1;
            }
            let local_ok = local_start < i
                && (local_start == 0 || !matches!(bytes[local_start - 1], b'/' | b'\\'));
            let domain = &input[i + 1..domain_end];
            if local_ok && is_valid_email_domain(domain) {
                spans.push((local_start, domain_end));
                i = domain_end;
                continue;
            }
        }
        i += 1;
    }
    if spans.is_empty() {
        return input.to_string();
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
