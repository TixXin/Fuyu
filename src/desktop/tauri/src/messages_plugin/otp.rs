const MAX_SCAN_CHARS: usize = 12_000;
const MAX_TRIGGER_DISTANCE: usize = 80;

const TECH_TOKENS: &[&str] = &[
    "2FA", "MFA", "UTF8", "SHA1", "SHA256", "SHA512", "BASE64", "HTML5", "CSS3", "HTTP2", "HTTP3",
    "IPV4", "IPV6", "POP3", "IMAP4", "SMTP", "TLS12", "TLS13", "OAUTH2", "WEB3", "ARM64", "WIN10",
    "WIN11", "H264", "H265",
];

const CN_DISTRACTIONS: &[&str] = &[
    "邮政编码",
    "错误码",
    "状态码",
    "优惠码",
    "折扣码",
    "邀请码",
    "推荐码",
];

const EN_DISTRACTION_PREFIXES: &[&str] = &[
    "error",
    "exit",
    "status",
    "http",
    "postal",
    "zip",
    "area",
    "promo",
    "discount",
    "coupon",
    "invite",
    "referral",
    "qr",
    "source",
    "country",
    "currency",
];

const CN_TRIGGERS: &[&str] = &[
    "验证码",
    "校验码",
    "动态码",
    "安全代码",
    "安全码",
    "确认码",
    "识别码",
    "通行码",
    "登录码",
    "登陆码",
    "授权码",
    "一次性密码",
    "一次性代码",
    "短信密码",
    "邮件密码",
];

const EN_TRIGGER_PREFIXES: &[&str] = &[
    "verification",
    "security",
    "confirmation",
    "authentication",
    "login",
    "sign-in",
    "signin",
    "access",
    "auth",
    "verify",
    "temporary",
    "single-use",
    "one-time",
    "one time",
    "2fa",
    "mfa",
    "totp",
    "otp",
    "pin",
];

const EN_TRIGGER_SUFFIXES: &[&str] = &["code", "password", "passcode", "pin"];

const CN_CLUES: &[&str] = &[
    "验证",
    "校验",
    "动态码",
    "安全码",
    "安全代码",
    "确认码",
    "通行码",
    "登录",
    "登陆",
    "授权",
    "绑定",
    "一次性",
    "口令",
    "重置密码",
    "找回密码",
];

const EN_CLUES: &[&str] = &[
    "verify",
    "verification",
    "security",
    "passcode",
    "one-time",
    "otp",
    "2fa",
    "mfa",
    "sign-in",
    "signin",
    "log-in",
    "login",
    "auth",
    "authentication",
    "confirm",
    "confirmation",
];

const UNIT_SUFFIXES: &[&str] = &[
    "美元", "分钟", "小时", "秒钟", "个月", "元", "块", "秒", "天", "周", "年", "月", "日", "号",
    "个", "条", "封", "次", "位", "折", "gb", "mb", "kb", "tb", "%",
];

const CURRENCY_CODES: &[&str] = &["rmb", "usd", "cny", "hkd", "eur"];

#[derive(Clone, Copy, Debug)]
struct Span {
    start: usize,
    end: usize,
}

#[derive(Clone, Debug)]
struct Candidate {
    code: String,
    start: usize,
    end: usize,
}

fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn is_ascii_alnum(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
}

fn has_word_start(chars: &[char], idx: usize) -> bool {
    idx == 0 || !is_word_char(chars[idx - 1])
}

fn has_word_end(chars: &[char], end: usize) -> bool {
    end >= chars.len() || !is_word_char(chars[end])
}

fn has_alnum_boundary_before(chars: &[char], idx: usize) -> bool {
    idx == 0 || !is_ascii_alnum(chars[idx - 1])
}

fn has_alnum_boundary_after(chars: &[char], end: usize) -> bool {
    end >= chars.len() || !is_ascii_alnum(chars[end])
}

fn matches_ci(chars: &[char], pos: usize, needle: &str) -> Option<usize> {
    let mut cursor = pos;
    for expected in needle.chars() {
        let actual = *chars.get(cursor)?;
        if actual.to_ascii_lowercase() != expected.to_ascii_lowercase() {
            return None;
        }
        cursor += 1;
    }
    Some(cursor)
}

fn matches_exact(chars: &[char], pos: usize, needle: &str) -> Option<usize> {
    let mut cursor = pos;
    for expected in needle.chars() {
        if *chars.get(cursor)? != expected {
            return None;
        }
        cursor += 1;
    }
    Some(cursor)
}

fn skip_spaces(chars: &[char], mut pos: usize) -> usize {
    while pos < chars.len() && chars[pos].is_whitespace() {
        pos += 1;
    }
    pos
}

fn blank_range(chars: &mut [char], start: usize, end: usize) {
    let stop = end.min(chars.len());
    for ch in &mut chars[start..stop] {
        *ch = ' ';
    }
}

fn mask_urls(chars: &mut [char]) {
    let mut i = 0;
    while i < chars.len() {
        let matched = matches_ci(chars, i, "https://")
            .or_else(|| matches_ci(chars, i, "http://"))
            .or_else(|| matches_ci(chars, i, "www."));
        if let Some(mut end) = matched {
            while end < chars.len() && !chars[end].is_whitespace() {
                end += 1;
            }
            blank_range(chars, i, end);
            i = end;
        } else {
            i += 1;
        }
    }
}

fn is_email_local(ch: char) -> bool {
    is_word_char(ch) || matches!(ch, '.' | '+' | '-')
}

fn is_email_domain(ch: char) -> bool {
    is_word_char(ch) || matches!(ch, '.' | '-')
}

fn mask_emails(chars: &mut [char]) {
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '@' {
            i += 1;
            continue;
        }
        let mut start = i;
        while start > 0 && is_email_local(chars[start - 1]) {
            start -= 1;
        }
        let mut end = i + 1;
        while end < chars.len() && is_email_domain(chars[end]) {
            end += 1;
        }
        if start < i && end > i + 1 {
            let domain = &chars[i + 1..end];
            if let Some(dot) = domain.iter().rposition(|&c| c == '.') {
                let tld = &domain[dot + 1..];
                if dot > 0 && tld.len() >= 2 && tld.iter().all(|c| c.is_ascii_alphabetic()) {
                    blank_range(chars, start, end);
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
}

fn mask_phrase_distractions(chars: &mut [char]) {
    let mut i = 0;
    while i < chars.len() {
        if has_word_start(chars, i) {
            let mut matched_end = None;
            for prefix in EN_DISTRACTION_PREFIXES {
                if let Some(after_prefix) = matches_ci(chars, i, prefix) {
                    let ws_end = skip_spaces(chars, after_prefix);
                    if ws_end > after_prefix {
                        if let Some(after_code) = matches_ci(chars, ws_end, "codes")
                            .filter(|&e| has_word_end(chars, e))
                            .or_else(|| matches_ci(chars, ws_end, "code").filter(|&e| has_word_end(chars, e)))
                        {
                            matched_end = Some(after_code);
                            break;
                        }
                    }
                }
            }
            if let Some(end) = matched_end {
                blank_range(chars, i, end);
                i = end;
                continue;
            }
        }
        let mut cn_end = None;
        for word in CN_DISTRACTIONS {
            if let Some(end) = matches_exact(chars, i, word) {
                cn_end = Some(end);
                break;
            }
        }
        if let Some(end) = cn_end {
            blank_range(chars, i, end);
            i = end;
            continue;
        }
        i += 1;
    }
}

fn take_digits(chars: &[char], pos: usize, min: usize, max: usize) -> Option<usize> {
    let mut end = pos;
    while end < chars.len() && end - pos < max && chars[end].is_ascii_digit() {
        end += 1;
    }
    (end - pos >= min).then_some(end)
}

fn mask_dates_and_times(chars: &mut [char]) {
    let mut i = 0;
    while i < chars.len() {
        if has_word_start(chars, i) {
            if let Some(y_end) = take_digits(chars, i, 4, 4) {
                if y_end < chars.len() && matches!(chars[y_end], '-' | '/' | '.') {
                    if let Some(m_end) = take_digits(chars, y_end + 1, 1, 2) {
                        let mut end = m_end;
                        if m_end < chars.len() && matches!(chars[m_end], '-' | '/' | '.') {
                            if let Some(d_end) = take_digits(chars, m_end + 1, 1, 2) {
                                end = d_end;
                            }
                        }
                        if has_word_end(chars, end) {
                            blank_range(chars, i, end);
                            i = end;
                            continue;
                        }
                    }
                }
            }
        }
        if let Some(y_end) = take_digits(chars, i, 4, 4) {
            if chars.get(y_end) == Some(&'年') {
                if let Some(m_end) = take_digits(chars, y_end + 1, 1, 2) {
                    if chars.get(m_end) == Some(&'月') {
                        let mut end = m_end + 1;
                        if let Some(d_end) = take_digits(chars, end, 1, 2) {
                            if chars.get(d_end) == Some(&'日') {
                                end = d_end + 1;
                            }
                        }
                        blank_range(chars, i, end);
                        i = end;
                        continue;
                    }
                }
            }
        }
        if has_word_start(chars, i) {
            if let Some(h_end) = take_digits(chars, i, 1, 2) {
                if chars.get(h_end) == Some(&':') {
                    if let Some(m_end) = take_digits(chars, h_end + 1, 2, 2) {
                        let mut end = m_end;
                        if chars.get(m_end) == Some(&':') {
                            if let Some(s_end) = take_digits(chars, m_end + 1, 2, 2) {
                                end = s_end;
                            }
                        }
                        if has_word_end(chars, end) {
                            blank_range(chars, i, end);
                            i = end;
                            continue;
                        }
                    }
                }
            }
        }
        i += 1;
    }
}

fn mask_phones(chars: &mut [char]) {
    let mut i = 0;
    while i < chars.len() {
        if has_word_start(chars, i)
            && matches!(chars.get(i), Some('4' | '8'))
            && chars.get(i + 1) == Some(&'0')
            && chars.get(i + 2) == Some(&'0')
        {
            let mut p = i + 3;
            if matches!(chars.get(p), Some('-' | ' ')) {
                p += 1;
            }
            if let Some(p2) = take_digits(chars, p, 3, 3) {
                let mut p3 = p2;
                if matches!(chars.get(p3), Some('-' | ' ')) {
                    p3 += 1;
                }
                if let Some(end) = take_digits(chars, p3, 4, 4) {
                    if has_word_end(chars, end) {
                        blank_range(chars, i, end);
                        i = end;
                        continue;
                    }
                }
            }
        }
        if has_alnum_boundary_before(chars, i) {
            let mut p = i;
            if chars.get(p) == Some(&'+') && chars.get(p + 1) == Some(&'8') && chars.get(p + 2) == Some(&'6') {
                p += 3;
                if matches!(chars.get(p), Some('-' | ' ')) {
                    p += 1;
                }
            } else if chars.get(p) == Some(&'8') && chars.get(p + 1) == Some(&'6') {
                let after = p + 2;
                let next = if matches!(chars.get(after), Some('-' | ' ')) {
                    after + 1
                } else {
                    after
                };
                if chars.get(next) == Some(&'1') {
                    p = next;
                }
            }
            if chars.get(p) == Some(&'1') && matches!(chars.get(p + 1), Some('3'..='9')) {
                if let Some(end) = take_digits(chars, p + 2, 9, 9) {
                    if has_alnum_boundary_after(chars, end) {
                        blank_range(chars, i, end);
                        i = end;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
}

fn mask_amounts_and_units(chars: &mut [char]) {
    let mut i = 0;
    while i < chars.len() {
        let currency_end = if matches!(chars[i], '¥' | '￥' | '$' | '€' | '£') {
            Some(i + 1)
        } else if has_word_start(chars, i) {
            CURRENCY_CODES.iter().find_map(|code| {
                matches_ci(chars, i, code).filter(|&end| has_word_end(chars, end))
            })
        } else {
            None
        };
        if let Some(c_end) = currency_end {
            let num_start = skip_spaces(chars, c_end);
            if let Some(mut end) = take_digits(chars, num_start, 1, 32) {
                while end < chars.len() && matches!(chars[end], '.' | ',') {
                    if let Some(next) = take_digits(chars, end + 1, 1, 32) {
                        end = next;
                    } else {
                        break;
                    }
                }
                blank_range(chars, i, end);
                i = end;
                continue;
            }
        }
        if has_word_start(chars, i) {
            if let Some(int_end) = take_digits(chars, i, 1, 32) {
                if chars.get(int_end) == Some(&'.') {
                    if let Some(frac_end) = take_digits(chars, int_end + 1, 1, 32) {
                        if has_word_end(chars, frac_end) {
                            blank_range(chars, i, frac_end);
                            i = frac_end;
                            continue;
                        }
                    }
                }
            }
        }
        if let Some(num_end) = take_digits(chars, i, 1, 32) {
            let u_start = skip_spaces(chars, num_end);
            if let Some(u_end) = UNIT_SUFFIXES.iter().find_map(|unit| matches_ci(chars, u_start, unit)) {
                blank_range(chars, i, u_end);
                i = u_end;
                continue;
            }
        }
        i += 1;
    }
}

fn mask_distractions(text: &str) -> Vec<char> {
    let mut chars: Vec<char> = text.chars().collect();
    mask_urls(&mut chars);
    mask_emails(&mut chars);
    mask_phrase_distractions(&mut chars);
    mask_dates_and_times(&mut chars);
    mask_phones(&mut chars);
    mask_amounts_and_units(&mut chars);
    chars
}

fn find_trigger_spans(chars: &[char]) -> Vec<Span> {
    let mut spans = Vec::new();
    for i in 0..chars.len() {
        for word in CN_TRIGGERS {
            if let Some(end) = matches_exact(chars, i, word) {
                spans.push(Span { start: i, end });
            }
        }
        if has_word_start(chars, i) {
            for prefix in EN_TRIGGER_PREFIXES {
                if let Some(after_prefix) = matches_ci(chars, i, prefix) {
                    let ws_end = skip_spaces(chars, after_prefix);
                    if ws_end > after_prefix {
                        for suffix in EN_TRIGGER_SUFFIXES {
                            if let Some(end) = matches_ci(chars, ws_end, suffix) {
                                if has_word_end(chars, end) {
                                    spans.push(Span { start: i, end });
                                }
                            }
                        }
                    }
                }
            }
            for solo in ["passcode", "otp"] {
                if let Some(end) = matches_ci(chars, i, solo) {
                    if has_word_end(chars, end) {
                        spans.push(Span { start: i, end });
                    }
                }
            }
            if let Some(after_your) = matches_ci(chars, i, "your") {
                let ws1 = skip_spaces(chars, after_your);
                if ws1 > after_your {
                    let mut candidates_pos = vec![ws1];
                    let mut mid = ws1;
                    while mid < chars.len() && mid - ws1 < 20 && (chars[mid].is_ascii_alphanumeric() || chars[mid] == '-') {
                        mid += 1;
                    }
                    if mid - ws1 >= 2 {
                        let ws2 = skip_spaces(chars, mid);
                        if ws2 > mid {
                            candidates_pos.push(ws2);
                        }
                    }
                    for code_pos in candidates_pos {
                        if let Some(after_code) = matches_ci(chars, code_pos, "code") {
                            let ws3 = skip_spaces(chars, after_code);
                            if ws3 > after_code {
                                if let Some(after_is) = matches_ci(chars, ws3, "is") {
                                    if has_word_end(chars, after_is) {
                                        spans.push(Span { start: i, end: after_is });
                                    }
                                }
                            }
                            if matches!(chars.get(ws3), Some(':' | '：')) {
                                spans.push(Span { start: i, end: ws3 + 1 });
                            }
                        }
                    }
                }
            }
            if let Some(after_code) = matches_ci(chars, i, "code") {
                let ws = skip_spaces(chars, after_code);
                if matches!(chars.get(ws), Some(':' | '：')) {
                    spans.push(Span { start: i, end: ws + 1 });
                }
            }
        }
    }
    spans
}

fn overlaps(candidates: &[Candidate], start: usize, end: usize) -> bool {
    candidates.iter().any(|item| start < item.end && end > item.start)
}

fn collect_candidates(chars: &[char]) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for i in 0..chars.len() {
        if has_alnum_boundary_before(chars, i)
            && chars[i] == 'G'
            && chars.get(i + 1) == Some(&'-')
        {
            if let Some(end) = take_digits(chars, i + 2, 6, 6) {
                if has_alnum_boundary_after(chars, end) {
                    let code: String = chars[i + 2..end].iter().collect();
                    candidates.push(Candidate { code, start: i, end });
                }
            }
        }
    }
    for i in 0..chars.len() {
        if !has_alnum_boundary_before(chars, i) {
            continue;
        }
        for half in [3usize, 4usize] {
            if let Some(first_end) = take_digits(chars, i, half, half) {
                if matches!(chars.get(first_end), Some('-' | ' ')) {
                    if let Some(end) = take_digits(chars, first_end + 1, half, half) {
                        if has_alnum_boundary_after(chars, end) && !overlaps(&candidates, i, end) {
                            let mut code = String::with_capacity(half * 2);
                            code.extend(&chars[i..first_end]);
                            code.extend(&chars[first_end + 1..end]);
                            candidates.push(Candidate { code, start: i, end });
                        }
                    }
                }
            }
        }
    }
    let mut i = 0;
    while i < chars.len() {
        if has_alnum_boundary_before(chars, i) && (chars[i].is_ascii_uppercase() || chars[i].is_ascii_digit()) {
            let mut end = i;
            while end < chars.len() && (chars[end].is_ascii_uppercase() || chars[end].is_ascii_digit()) {
                end += 1;
            }
            let len = end - i;
            if (4..=8).contains(&len)
                && has_alnum_boundary_after(chars, end)
                && !overlaps(&candidates, i, end)
            {
                let raw: String = chars[i..end].iter().collect();
                if raw.bytes().any(|b| b.is_ascii_digit()) && !TECH_TOKENS.contains(&raw.as_str()) {
                    candidates.push(Candidate { code: raw, start: i, end });
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    candidates
}

fn is_likely_year(code: &str) -> bool {
    code.len() == 4
        && code.bytes().all(|b| b.is_ascii_digit())
        && code.parse::<u32>().is_ok_and(|value| (1990..=2099).contains(&value))
}

fn clip_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &text[..byte_idx],
        None => text,
    }
}

fn extract_from_plain_text(raw: &str) -> Option<String> {
    let clipped = clip_chars(raw, MAX_SCAN_CHARS);
    if clipped.trim().is_empty() {
        return None;
    }
    let masked = mask_distractions(clipped);
    let triggers = find_trigger_spans(&masked);
    if triggers.is_empty() {
        return None;
    }
    let candidates = collect_candidates(&masked);
    if candidates.is_empty() {
        return None;
    }
    let mut best_code: Option<String> = None;
    let mut best_score = usize::MAX;
    for candidate in &candidates {
        for trigger in &triggers {
            let before = candidate.end <= trigger.start;
            let distance = if candidate.start >= trigger.end {
                candidate.start - trigger.end
            } else if before {
                trigger.start - candidate.end
            } else {
                0
            };
            if distance > MAX_TRIGGER_DISTANCE {
                continue;
            }
            if is_likely_year(&candidate.code) && distance > 16 {
                continue;
            }
            let score = distance + if before { 6 } else { 0 };
            if score < best_score {
                best_score = score;
                best_code = Some(candidate.code.clone());
            }
        }
    }
    best_code
}

pub(crate) use super::html::html_to_plain_text;

pub(crate) fn extract_verification_code(subject: &str, body: &str, is_html: bool) -> Option<String> {
    if let Some(code) = extract_from_plain_text(subject) {
        return Some(code);
    }
    if body.is_empty() {
        return None;
    }
    let plain_body = if is_html {
        html_to_plain_text(clip_chars(body, MAX_SCAN_CHARS * 4))
    } else {
        clip_chars(body, MAX_SCAN_CHARS).to_owned()
    };
    if plain_body.is_empty() {
        return None;
    }
    extract_from_plain_text(&format!("{subject}\n{plain_body}"))
}

fn contains_clue(text: &str) -> bool {
    if CN_CLUES.iter().any(|clue| text.contains(clue)) {
        return true;
    }
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        if !has_word_start(&chars, i) {
            continue;
        }
        for clue in EN_CLUES {
            if let Some(end) = matches_ci(&chars, i, clue) {
                if has_word_end(&chars, end) {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn has_verification_clue(subject: &str, sender: &str) -> bool {
    contains_clue(subject) || contains_clue(sender)
}
