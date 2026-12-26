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

const OTHER_CODES: [&str; 7] = [
    "邮政编码",
    "错误码",
    "状态码",
    "优惠码",
    "折扣码",
    "邀请码",
    "推荐码",
];

const OTHER_KINDS: [&str; 16] = [
    "error", "exit", "status", "http", "postal", "zip", "area", "promo", "discount", "coupon",
    "invite", "referral", "qr", "source", "country", "currency",
];

const UNITS: [&str; 25] = [
    "美元", "分钟", "小时", "秒钟", "个月", "元", "块", "秒", "天", "周", "年", "月", "日", "号",
    "个", "条", "封", "次", "位", "折", "gb", "mb", "kb", "tb", "%",
];

const CURRENCIES: [&str; 5] = ["rmb", "usd", "cny", "hkd", "eur"];

type Span = (usize, usize);

struct Found {
    code: String,
    at: Span,
}

fn is_word(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || letter == '_'
}

fn word_before(chars: &[char], at: usize) -> bool {
    at == 0 || !is_word(chars[at - 1])
}

fn word_after(chars: &[char], end: usize) -> bool {
    chars.get(end).is_none_or(|letter| !is_word(*letter))
}

fn alone_before(chars: &[char], at: usize) -> bool {
    at == 0 || !chars[at - 1].is_ascii_alphanumeric()
}

fn alone_after(chars: &[char], end: usize) -> bool {
    chars.get(end).is_none_or(|letter| !letter.is_ascii_alphanumeric())
}

fn starts(chars: &[char], at: usize, words: &str) -> Option<usize> {
    let mut end = at;
    for wanted in words.chars() {
        if !chars.get(end)?.eq_ignore_ascii_case(&wanted) {
            return None;
        }
        end += 1;
    }
    Some(end)
}

fn spaces(chars: &[char], at: usize) -> usize {
    at + chars.iter().skip(at).take_while(|letter| letter.is_whitespace()).count()
}

fn digits(chars: &[char], at: usize, least: usize, most: usize) -> Option<usize> {
    let count = chars.iter().skip(at).take(most).take_while(|letter| letter.is_ascii_digit()).count();
    (count >= least).then_some(at + count)
}

fn one_of(chars: &[char], at: usize, letters: &str) -> Option<usize> {
    chars.get(at).filter(|letter| letters.contains(**letter)).map(|_| at + 1)
}

fn maybe(chars: &[char], at: usize, letters: &str) -> usize {
    one_of(chars, at, letters).unwrap_or(at)
}

fn mask_url(chars: &[char], at: usize) -> Option<usize> {
    let after = ["https://", "http://", "www."].iter().find_map(|head| starts(chars, at, head))?;
    Some(after + chars[after..].iter().take_while(|letter| !letter.is_whitespace()).count())
}

fn mask_email(chars: &[char], at: usize) -> Option<usize> {
    let is_local = |letter: char| is_word(letter) || ".+-".contains(letter);
    if at > 0 && is_local(chars[at - 1]) {
        return None;
    }
    let local = chars[at..].iter().take_while(|letter| is_local(**letter)).count();
    let host = one_of(chars, at + local, "@").filter(|_| local > 0)?;
    let long = chars[host..].iter().take_while(|letter| is_word(**letter) || ".-".contains(**letter)).count();
    let name = &chars[host..host + long];
    let dot = name.iter().rposition(|letter| *letter == '.').filter(|dot| *dot > 0)?;
    let end = &name[dot + 1..];
    (end.len() >= 2 && end.iter().all(char::is_ascii_alphabetic)).then_some(host + long)
}

fn mask_other_code(chars: &[char], at: usize) -> Option<usize> {
    let named = || OTHER_CODES.iter().find_map(|word| starts(chars, at, word));
    let kind = |word: &&str| {
        let after = starts(chars, at, word)?;
        let next = spaces(chars, after);
        let end = ["codes", "code"]
            .iter()
            .filter_map(|thing| starts(chars, next, thing))
            .find(|end| word_after(chars, *end));
        end.filter(|_| next > after)
    };
    named().or_else(|| if word_before(chars, at) { OTHER_KINDS.iter().find_map(kind) } else { None })
}

fn mask_date(chars: &[char], at: usize) -> Option<usize> {
    let year = digits(chars, at, 4, 4)?;
    if let Some(month) = starts(chars, year, "年")
        .and_then(|at| digits(chars, at, 1, 2))
        .and_then(|at| starts(chars, at, "月"))
    {
        let day = digits(chars, month, 1, 2).and_then(|at| starts(chars, at, "日"));
        return Some(day.unwrap_or(month));
    }
    let month = one_of(chars, year, "-/.").and_then(|at| digits(chars, at, 1, 2))?;
    let day = one_of(chars, month, "-/.").and_then(|at| digits(chars, at, 1, 2));
    let end = day.unwrap_or(month);
    (word_before(chars, at) && word_after(chars, end)).then_some(end)
}

fn mask_hour(chars: &[char], at: usize) -> Option<usize> {
    let pair = |at: usize| one_of(chars, at, ":").and_then(|at| digits(chars, at, 2, 2));
    let minutes = pair(digits(chars, at, 1, 2).filter(|_| word_before(chars, at))?)?;
    let end = pair(minutes).unwrap_or(minutes);
    word_after(chars, end).then_some(end)
}

fn mask_phone(chars: &[char], at: usize) -> Option<usize> {
    let free = || {
        let head = starts(chars, at, "400").or_else(|| starts(chars, at, "800")).filter(|_| word_before(chars, at))?;
        let middle = digits(chars, maybe(chars, head, "- "), 3, 3)?;
        digits(chars, maybe(chars, middle, "- "), 4, 4).filter(|end| word_after(chars, *end))
    };
    let mobile = |at: usize| {
        let second = one_of(chars, at, "1").and_then(|at| one_of(chars, at, "3456789"))?;
        digits(chars, second, 9, 9).filter(|end| alone_after(chars, *end))
    };
    let country = || {
        let after = starts(chars, maybe(chars, at, "+"), "86")?;
        mobile(maybe(chars, after, "- "))
    };
    free().or_else(|| if alone_before(chars, at) { country().or_else(|| mobile(at)) } else { None })
}

fn mask_amount(chars: &[char], at: usize) -> Option<usize> {
    let any = |at: usize| digits(chars, at, 1, usize::MAX);
    let code = |word: &&str| starts(chars, at, word).filter(|end| word_before(chars, at) && word_after(chars, *end));
    if let Some(sign) = one_of(chars, at, "¥￥$€£").or_else(|| CURRENCIES.iter().find_map(code)) {
        let mut end = any(spaces(chars, sign))?;
        while let Some(more) = one_of(chars, end, ".,").and_then(any) {
            end = more;
        }
        return Some(end);
    }
    let whole = any(at)?;
    let part = one_of(chars, whole, ".").and_then(any).filter(|end| word_before(chars, at) && word_after(chars, *end));
    part.or_else(|| UNITS.iter().find_map(|unit| starts(chars, spaces(chars, whole), unit)))
}

fn masked(mut chars: Vec<char>) -> Vec<char> {
    for finder in [mask_url, mask_email, mask_other_code, mask_date, mask_hour, mask_phone, mask_amount] {
        let mut at = 0;
        while at < chars.len() {
            match finder(&chars, at) {
                Some(end) if end > at => {
                    chars[at..end].fill(' ');
                    at = end;
                }
                _ => at += 1,
            }
        }
    }
    chars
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
        let is = || (next > after).then(|| starts(chars, next, "is")).flatten().filter(|end| word_after(chars, *end));
        colon(chars, next).or_else(is)
    })
}

fn triggers(chars: &[char]) -> Vec<Span> {
    let mut spans = Vec::new();
    for at in 0..chars.len() {
        spans.extend(NAMED.iter().filter_map(|word| starts(chars, at, word)).map(|end| (at, end)));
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
    let end = digits(chars, middle + 1, half, half).filter(|_| matches!(chars.get(middle), Some('-' | ' ')))?;
    let code = chars[at..middle].iter().chain(&chars[middle + 1..end]).collect();
    alone_after(chars, end).then_some(Found { code, at: (at, end) })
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
    let is_code = code.bytes().any(|letter| letter.is_ascii_digit()) && !NOT_CODES.contains(&code.as_str());
    (fits && is_code).then_some(Found { code, at: (at, at + long) })
}

fn candidates(chars: &[char]) -> Vec<Found> {
    let starts: Vec<usize> = (0..chars.len()).filter(|at| alone_before(chars, *at)).collect();
    let mut found: Vec<Found> = Vec::new();
    let ways: [&dyn Fn(usize) -> Option<Found>; 3] = [
        &|at| google(chars, at),
        &|at| halves(chars, at, 3).or_else(|| halves(chars, at, 4)),
        &|at| plain(chars, at),
    ];
    for way in ways {
        for one in starts.iter().filter_map(|at| way(*at)) {
            if !found.iter().any(|known| one.at.0 < known.at.1 && one.at.1 > known.at.0) {
                found.push(one);
            }
        }
    }
    found
}

fn is_year(code: &str) -> bool {
    code.len() == 4 && code.parse::<u32>().is_ok_and(|value| (1990..=2099).contains(&value))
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
            let far = if before { start - at.1 } else { at.0.saturating_sub(end) };
            if far > if is_year(&code) { FARTHEST_YEAR } else { FARTHEST } {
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

pub fn find_otp(subject: &str, body: &str) -> Option<String> {
    in_text(subject).or_else(|| {
        if body.is_empty() {
            None
        } else {
            in_text(&format!("{subject}\n{body}"))
        }
    })
}

pub fn has_verification_clue(sender: &str, subject: &str) -> bool {
    let combined = format!("{sender}\n{subject}");
    let chars = masked(combined.chars().take(LONGEST).collect());
    !triggers(&chars).is_empty()
}
