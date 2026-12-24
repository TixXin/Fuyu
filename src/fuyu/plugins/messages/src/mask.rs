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

fn is_word(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || letter == '_'
}

pub fn word_before(chars: &[char], at: usize) -> bool {
    at == 0 || !is_word(chars[at - 1])
}

pub fn word_after(chars: &[char], end: usize) -> bool {
    chars.get(end).is_none_or(|letter| !is_word(*letter))
}

pub fn alone_before(chars: &[char], at: usize) -> bool {
    at == 0 || !chars[at - 1].is_ascii_alphanumeric()
}

pub fn alone_after(chars: &[char], end: usize) -> bool {
    chars
        .get(end)
        .is_none_or(|letter| !letter.is_ascii_alphanumeric())
}

pub fn starts(chars: &[char], at: usize, words: &str) -> Option<usize> {
    let mut end = at;
    for wanted in words.chars() {
        if !chars.get(end)?.eq_ignore_ascii_case(&wanted) {
            return None;
        }
        end += 1;
    }
    Some(end)
}

pub fn spaces(chars: &[char], at: usize) -> usize {
    at + chars
        .iter()
        .skip(at)
        .take_while(|letter| letter.is_whitespace())
        .count()
}

pub fn digits(chars: &[char], at: usize, least: usize, most: usize) -> Option<usize> {
    let count = chars
        .iter()
        .skip(at)
        .take(most)
        .take_while(|letter| letter.is_ascii_digit())
        .count();
    (count >= least).then_some(at + count)
}

fn one_of(chars: &[char], at: usize, letters: &str) -> Option<usize> {
    chars
        .get(at)
        .filter(|letter| letters.contains(**letter))
        .map(|_| at + 1)
}

fn maybe(chars: &[char], at: usize, letters: &str) -> usize {
    one_of(chars, at, letters).unwrap_or(at)
}

fn address(chars: &[char], at: usize) -> Option<usize> {
    let after = ["https://", "http://", "www."]
        .iter()
        .find_map(|head| starts(chars, at, head))?;
    Some(
        after
            + chars[after..]
                .iter()
                .take_while(|letter| !letter.is_whitespace())
                .count(),
    )
}

fn mail(chars: &[char], at: usize) -> Option<usize> {
    let is_local = |letter: char| is_word(letter) || ".+-".contains(letter);
    if at > 0 && is_local(chars[at - 1]) {
        return None;
    }
    let local = chars[at..]
        .iter()
        .take_while(|letter| is_local(**letter))
        .count();
    let host = one_of(chars, at + local, "@").filter(|_| local > 0)?;
    let long = chars[host..]
        .iter()
        .take_while(|letter| is_word(**letter) || ".-".contains(**letter))
        .count();
    let name = &chars[host..host + long];
    let dot = name
        .iter()
        .rposition(|letter| *letter == '.')
        .filter(|dot| *dot > 0)?;
    let end = &name[dot + 1..];
    (end.len() >= 2 && end.iter().all(char::is_ascii_alphabetic)).then_some(host + long)
}

fn other_code(chars: &[char], at: usize) -> Option<usize> {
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
    named().or_else(|| {
        if word_before(chars, at) {
            OTHER_KINDS.iter().find_map(kind)
        } else {
            None
        }
    })
}

fn date(chars: &[char], at: usize) -> Option<usize> {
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

fn hour(chars: &[char], at: usize) -> Option<usize> {
    let pair = |at: usize| one_of(chars, at, ":").and_then(|at| digits(chars, at, 2, 2));
    let minutes = pair(digits(chars, at, 1, 2).filter(|_| word_before(chars, at))?)?;
    let end = pair(minutes).unwrap_or(minutes);
    word_after(chars, end).then_some(end)
}

fn phone(chars: &[char], at: usize) -> Option<usize> {
    let free = || {
        let head = starts(chars, at, "400")
            .or_else(|| starts(chars, at, "800"))
            .filter(|_| word_before(chars, at))?;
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
    let own = || {
        if alone_before(chars, at) {
            country().or_else(|| mobile(at))
        } else {
            None
        }
    };
    free().or_else(own)
}

fn amount(chars: &[char], at: usize) -> Option<usize> {
    let any = |at: usize| digits(chars, at, 1, usize::MAX);
    let code = |word: &&str| {
        starts(chars, at, word).filter(|end| word_before(chars, at) && word_after(chars, *end))
    };
    if let Some(sign) = one_of(chars, at, "¥￥$€£").or_else(|| CURRENCIES.iter().find_map(code))
    {
        let mut end = any(spaces(chars, sign))?;
        while let Some(more) = one_of(chars, end, ".,").and_then(any) {
            end = more;
        }
        return Some(end);
    }
    let whole = any(at)?;
    let part = one_of(chars, whole, ".")
        .and_then(any)
        .filter(|end| word_before(chars, at) && word_after(chars, *end));
    part.or_else(|| {
        UNITS
            .iter()
            .find_map(|unit| starts(chars, spaces(chars, whole), unit))
    })
}

pub fn masked(mut chars: Vec<char>) -> Vec<char> {
    for finds in [address, mail, other_code, date, hour, phone, amount] {
        let mut at = 0;
        while at < chars.len() {
            match finds(&chars, at) {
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
