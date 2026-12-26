use crate::mask::{
    alone_after, alone_before, digits, masked, spaces, starts, word_after, word_before,
};

const LONGEST: usize = 12_000;
const FARTHEST: usize = 80;
const FARTHEST_YEAR: usize = 16;
const BEFORE_COSTS: usize = 6;

const NOT_CODES: [&str; 25] = [
    "2FA", "MFA", "UTF8", "SHA1", "SHA256", "SHA512", "BASE64", "HTML5", "CSS3", "HTTP2", "HTTP3",
    "IPV4", "IPV6", "POP3", "IMAP4", "SMTP", "TLS12", "TLS13", "OAUTH2", "WEB3", "ARM64", "WIN10",
    "WIN11", "H264", "H265",
];

const NAMED: [&str; 15] = [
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

const KINDS: [&str; 19] = [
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

const THINGS: [&str; 4] = ["code", "password", "passcode", "pin"];

type Span = (usize, usize);

struct Found {
    code: String,
    at: Span,
}

fn colon(chars: &[char], at: usize) -> Option<usize> {
    matches!(chars.get(at), Some(':' | '：')).then_some(at + 1)
}

fn your_code(chars: &[char], at: usize) -> Option<usize> {
    let after = starts(chars, at, "your")?;
    let first = spaces(chars, after);
    if first == after {
        return None;
    }
    let word = chars[first..]
        .iter()
        .take(20)
        .take_while(|letter| letter.is_ascii_alphanumeric() || **letter == '-')
        .count();
    let second = spaces(chars, first + word);
    let second = (word >= 2 && second > first + word).then_some(second);
    [Some(first), second].into_iter().flatten().find_map(|at| {
        let after = starts(chars, at, "code")?;
        let next = spaces(chars, after);
        let is = || {
            (next > after)
                .then(|| starts(chars, next, "is"))
                .flatten()
                .filter(|end| word_after(chars, *end))
        };
        colon(chars, next).or_else(is)
    })
}

fn triggers(chars: &[char]) -> Vec<Span> {
    let mut spans = Vec::new();
    for at in 0..chars.len() {
        spans.extend(
            NAMED
                .iter()
                .filter_map(|word| starts(chars, at, word))
                .map(|end| (at, end)),
        );
        if !word_before(chars, at) {
            continue;
        }
        for kind in KINDS {
            let Some(after) = starts(chars, at, kind) else {
                continue;
            };
            let next = spaces(chars, after);
            let ends = THINGS
                .iter()
                .filter_map(|thing| starts(chars, next, thing))
                .filter(|end| next > after && word_after(chars, *end));
            spans.extend(ends.map(|end| (at, end)));
        }
        let alone = ["passcode", "otp"]
            .iter()
            .filter_map(|word| starts(chars, at, word))
            .filter(|end| word_after(chars, *end));
        spans.extend(alone.map(|end| (at, end)));
        spans.extend(your_code(chars, at).map(|end| (at, end)));
        let code = starts(chars, at, "code").and_then(|after| colon(chars, spaces(chars, after)));
        spans.extend(code.map(|end| (at, end)));
    }
    spans
}

fn halves(chars: &[char], at: usize, half: usize) -> Option<Found> {
    let middle = digits(chars, at, half, half)?;
    let end = digits(chars, middle + 1, half, half)
        .filter(|_| matches!(chars.get(middle), Some('-' | ' ')))?;
    let code = chars[at..middle]
        .iter()
        .chain(&chars[middle + 1..end])
        .collect();
    alone_after(chars, end).then_some(Found {
        code,
        at: (at, end),
    })
}

fn google(chars: &[char], at: usize) -> Option<Found> {
    let end = (chars[at] == 'G' && chars.get(at + 1) == Some(&'-'))
        .then(|| digits(chars, at + 2, 6, 6))
        .flatten()?;
    alone_after(chars, end).then(|| Found {
        code: chars[at + 2..end].iter().collect(),
        at: (at, end),
    })
}

fn plain(chars: &[char], at: usize) -> Option<Found> {
    let long = chars[at..]
        .iter()
        .take_while(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit())
        .count();
    let code: String = chars[at..at + long].iter().collect();
    let fits = (4..=8).contains(&long) && alone_after(chars, at + long);
    let is_code =
        code.bytes().any(|letter| letter.is_ascii_digit()) && !NOT_CODES.contains(&code.as_str());
    (fits && is_code).then_some(Found {
        code,
        at: (at, at + long),
    })
}

fn candidates(chars: &[char]) -> Vec<Found> {
    let starts: Vec<usize> = (0..chars.len())
        .filter(|at| alone_before(chars, *at))
        .collect();
    let mut found: Vec<Found> = Vec::new();
    let ways: [&dyn Fn(usize) -> Option<Found>; 3] = [
        &|at| google(chars, at),
        &|at| halves(chars, at, 3).or_else(|| halves(chars, at, 4)),
        &|at| plain(chars, at),
    ];
    for way in ways {
        for one in starts.iter().filter_map(|at| way(*at)) {
            if !found
                .iter()
                .any(|known| one.at.0 < known.at.1 && one.at.1 > known.at.0)
            {
                found.push(one);
            }
        }
    }
    found
}

fn is_year(code: &str) -> bool {
    code.len() == 4
        && code
            .parse::<u32>()
            .is_ok_and(|value| (1990..=2099).contains(&value))
}

fn in_text(text: &str) -> Option<String> {
    let chars = masked(text.chars().take(LONGEST).collect());
    let triggers = triggers(&chars);
    if triggers.is_empty() {
        return None;
    }
    let mut best: Option<(usize, String)> = None;
    for Found { code, at } in candidates(&chars) {
        for &(start, end) in &triggers {
            let before = at.1 <= start;
            let far = if before {
                start - at.1
            } else {
                at.0.saturating_sub(end)
            };
            if far
                > if is_year(&code) {
                    FARTHEST_YEAR
                } else {
                    FARTHEST
                }
            {
                continue;
            }
            let cost = far + if before { BEFORE_COSTS } else { 0 };
            if best.as_ref().is_none_or(|(least, _)| cost < *least) {
                best = Some((cost, code.clone()));
            }
        }
    }
    best.map(|(_, code)| code)
}

pub fn find(title: &str, body: &str) -> Option<String> {
    in_text(title).or_else(|| {
        if body.is_empty() {
            None
        } else {
            in_text(&format!("{title}\n{body}"))
        }
    })
}
