use std::collections::BTreeMap;

const MARKS: [&str; 5] = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD"];
const NOT_SECRET: [&str; 6] = ["HOTKEY", "KEYMAP", "KEYBOARD", "KEYLAYOUT", "KEYFRAME", "KEYINT"];
const COUNTS: [&str; 9] = [
    "MAX", "MIN", "LIMIT", "COUNT", "BUDGET", "SIZE", "LENGTH", "BITS", "TIMEOUT",
];
const PLACES: [&str; 4] = ["FILE", "PATH", "DIR", "FOLDER"];
const HIDDEN: &str = "***";

fn secret(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    MARKS.iter().any(|mark| upper.contains(mark))
}

pub(super) fn named(env: &BTreeMap<String, String>, names: &[String]) -> BTreeMap<String, String> {
    let same = |have: &str, want: &str| match cfg!(windows) {
        true => have.eq_ignore_ascii_case(want),
        false => have == want,
    };
    names
        .iter()
        .filter(|name| !secret(name))
        .filter_map(|name| {
            let (_, value) = env.iter().find(|(have, _)| same(have, name))?;
            Some((name.clone(), value.clone()))
        })
        .collect()
}

fn hides(name: &str, value: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let rest = NOT_SECRET
        .iter()
        .fold(upper, |rest, word| rest.replace(word, "_"));
    secret(&rest) && !plainly_harmless(name, value)
}

fn plainly_harmless(name: &str, value: &str) -> bool {
    let value = value.trim_matches(['"', '\'']);
    let words = words(name);
    let is_number = !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
    let counts = is_number && words.iter().any(|word| COUNTS.contains(&word.as_str()));
    let is_a_place = value.contains(['/', '\\'])
        && words.last().is_some_and(|word| PLACES.contains(&word.as_str()));
    counts || is_a_place
}

fn words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut after_small = false;
    for letter in name.chars() {
        let parts = !letter.is_ascii_alphanumeric() || (after_small && letter.is_ascii_uppercase());
        if parts {
            words.push(String::new());
        }
        if letter.is_ascii_alphanumeric()
            && let Some(word) = words.last_mut()
        {
            word.push(letter.to_ascii_uppercase());
        }
        after_small = letter.is_ascii_lowercase() || letter.is_ascii_digit();
    }
    words.retain(|word| !word.is_empty());
    words
}

pub(super) fn arguments(args: Vec<String>) -> Vec<String> {
    let mut waiting = None;
    args.iter()
        .map(|arg| split_tokens(arg, &mut waiting))
        .collect()
}

fn split_tokens(arg: &str, waiting: &mut Option<String>) -> String {
    let mut out = String::with_capacity(arg.len());
    let mut rest = arg;
    while !rest.is_empty() {
        let gap = rest
            .find(|letter: char| !letter.is_whitespace())
            .unwrap_or(rest.len());
        if gap > 0 {
            out.push_str(&rest[..gap]);
            rest = &rest[gap..];
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end > 0 {
            out.push_str(&one(&rest[..end], waiting));
            rest = &rest[end..];
        }
    }
    out
}

fn looks_like_option(word: &str) -> bool {
    if !word.starts_with('-') {
        return false;
    }
    if word.contains('=') {
        return true;
    }
    let bare = word.trim_start_matches('-');
    let flag_name = bare.split(':').next().unwrap_or("");
    let plain_flag = flag_name.starts_with(|letter: char| letter.is_ascii_alphabetic())
        && flag_name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || matches!(byte, b'-' | b'_'));
    if plain_flag && secret(flag_name) {
        return true;
    }
    if let Some(rest) = word.strip_prefix("--") {
        let name = rest.split(['=', ':']).next().unwrap_or("");
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !first.is_ascii_alphabetic() || name.len() < 2 {
            return false;
        }
        let valid = name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
        let has_digit = name.bytes().any(|byte| byte.is_ascii_digit());
        let has_underscore = name.contains('_');
        let has_upper = name.bytes().any(|byte| byte.is_ascii_uppercase());
        let has_mixed =
            (has_upper && (has_digit || has_underscore)) || (has_underscore && has_digit);
        return valid && !has_mixed;
    }
    if let Some(rest) = word.strip_prefix('-') {
        let mut chars = rest.chars();
        return chars.next().is_some_and(|letter| letter.is_ascii_alphabetic())
            && chars.next().is_none();
    }
    false
}

fn unquote(word: &str) -> (&str, &str, &str) {
    let after_open = word.trim_start_matches(['"', '\'']);
    let open = &word[..word.len() - after_open.len()];
    let inner = after_open.trim_end_matches(['"', '\'']);
    let close = &after_open[inner.len()..];
    (open, inner, close)
}

fn one(word: &str, waiting: &mut Option<String>) -> String {
    if word.is_empty() {
        return String::new();
    }
    let (open, inner, close) = unquote(word);
    if let Some(name) = waiting.take()
        && !inner.is_empty()
        && !looks_like_option(inner)
        && hides(&name, inner)
    {
        return format!("{open}{HIDDEN}{close}");
    }
    if let Some(cleared) = without_login(word) {
        return cleared;
    }
    if word.contains('=') {
        return word
            .split_inclusive(['&', '?', ';'])
            .map(|part| pair(part, waiting))
            .collect();
    }
    let flag = word.starts_with('-') || word.starts_with('/');
    if flag
        && let Some((name, value)) = word.split_once(':')
        && secret(name)
    {
        return match hides(name, value) {
            true => format!("{name}:{HIDDEN}"),
            false => word.to_owned(),
        };
    }
    if let Some((name, value)) = word.split_once(':')
        && !name.is_empty()
        && !value.is_empty()
        && !name.contains(['/', '\\'])
        && hides(name, value)
    {
        return format!("{name}:{HIDDEN}");
    }
    let bare = word.trim_start_matches(['-', '/']);
    if word.eq_ignore_ascii_case("bearer") {
        *waiting = Some("token".to_owned());
    } else if (word.ends_with(':') && secret(word))
        || (flag && !bare.contains(['/', '\\']) && secret(bare))
    {
        *waiting = Some(bare.to_owned());
    }
    word.to_owned()
}

fn pair(part: &str, waiting: &mut Option<String>) -> String {
    let (body, end) = match part.strip_suffix(['&', '?', ';']) {
        Some(body) => (body, &part[body.len()..]),
        None => (part, ""),
    };
    match body.split_once('=') {
        Some((name, value)) if !value.is_empty() => {
            let (open, inner, close) = unquote(value);
            if !inner.is_empty() && hides(name, inner) {
                format!("{name}={open}{HIDDEN}{close}{end}")
            } else {
                format!("{name}={}{end}", nested(value, waiting))
            }
        }
        _ => part.to_owned(),
    }
}

fn nested(value: &str, waiting: &mut Option<String>) -> String {
    let (open, inner, close) = match (value.as_bytes().first(), value.as_bytes().last()) {
        (Some(b'"'), Some(b'"')) if value.len() >= 2 => ("\"", &value[1..value.len() - 1], "\""),
        (Some(b'\''), Some(b'\'')) if value.len() >= 2 => ("'", &value[1..value.len() - 1], "'"),
        (Some(b'"'), _) => ("\"", &value[1..], ""),
        (Some(b'\''), _) => ("'", &value[1..], ""),
        _ => ("", value, ""),
    };
    let cleared = if let Some(cleared) = without_login(inner) {
        cleared
    } else if inner.contains('=') {
        inner
            .split_inclusive(['&', '?', ';'])
            .map(|part| pair(part, waiting))
            .collect()
    } else if let Some((name, val)) = inner.split_once(':') {
        if val.is_empty() && secret(name) {
            *waiting = Some(name.to_owned());
            inner.to_owned()
        } else if !val.is_empty() && !name.contains(['/', '\\']) && hides(name, val) {
            format!("{name}:{HIDDEN}")
        } else {
            inner.to_owned()
        }
    } else {
        inner.to_owned()
    };
    format!("{open}{cleared}{close}")
}

fn without_login(word: &str) -> Option<String> {
    let (scheme, rest) = word.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let at = rest[..end].rfind('@')?;
    Some(format!("{scheme}://{HIDDEN}{}", &rest[at..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden(args: &[&str]) -> Vec<String> {
        arguments(args.iter().map(|arg| (*arg).to_owned()).collect())
    }

    #[test]
    fn values_that_look_like_secrets_are_replaced() {
        assert_eq!(
            hidden(&[
                "--token",
                "abc",
                "--csrf_token=abc",
                "key=abc",
                "/password:abc"
            ]),
            [
                "--token",
                "***",
                "--csrf_token=***",
                "key=***",
                "/password:***"
            ]
        );
        assert_eq!(
            hidden(&["-H", "Authorization: Bearer abc", "x-api-key: abc"]),
            ["-H", "Authorization: Bearer ***", "x-api-key: ***"]
        );
        assert_eq!(
            hidden(&["https://me:pw@host/a", "tool --secret abc"]),
            ["https://***@host/a", "tool --secret ***"]
        );
        assert_eq!(
            hidden(&["https://host/a?page=2&access_token=abc&x=1"]),
            ["https://host/a?page=2&access_token=***&x=1"]
        );
    }

    #[test]
    fn a_name_that_only_looks_like_a_secret_keeps_its_value() {
        let plain = [
            "--max-tokens",
            "4096",
            "--maxTokens=2048",
            "--token-limit=1024",
            "--hotkey",
            "Ctrl+C",
            "--keymap=us",
            "--key-file=/home/me/id",
            "--password-file",
            "C:\\secrets\\db",
            "/max-tokens:100",
            "hello",
        ];
        assert_eq!(hidden(&plain), plain);
    }

    #[test]
    fn narrowing_the_rule_lets_no_secret_through() {
        assert_eq!(
            hidden(&[
                "--apikey=abc",
                "PGPASSWORD=abc",
                "--max-tokens=abc",
                "--admin_token=123",
                "--password",
                "1234",
                "--keystore-pass=abc",
                "--hotkey-secret=abc",
                "--token-file=abc",
                "--csrf_token",
                "abc",
            ]),
            [
                "--apikey=***",
                "PGPASSWORD=***",
                "--max-tokens=***",
                "--admin_token=***",
                "--password",
                "***",
                "--keystore-pass=***",
                "--hotkey-secret=***",
                "--token-file=***",
                "--csrf_token",
                "***",
            ]
        );
    }

    #[test]
    fn ordinary_arguments_are_left_alone() {
        let plain = [
            "--port",
            "8080",
            "/home/me/keys",
            "a.txt",
            "name=fuyu",
            "--token",
            "--next",
        ];
        assert_eq!(hidden(&plain), plain);
    }

    #[test]
    fn dash_tokens_whitespace_and_nested_pairs_are_redacted() {
        assert_eq!(hidden(&["--token", "-9fK2_abc", "--secret", "-abc_123", "--key", "--sk_live_123"]), ["--token", "***", "--secret", "***", "--key", "***"]);
        assert_eq!(
            hidden(&["sh", "-c", "tool\n--token\nsk-123\t--password\tpw"]),
            ["sh", "-c", "tool\n--token\n***\t--password\t***"]
        );
        assert_eq!(
            hidden(&["--header=\"x-api-key:sk-123\"", "--header=\"x-api-key: sk-456\"", "--env=API_KEY=sk-789", "--url=https://me:pw@host/a"]),
            ["--header=\"x-api-key:***\"", "--header=\"x-api-key: ***\"", "--env=API_KEY=***", "--url=https://***@host/a"]
        );
        assert_eq!(hidden(&["--token", "-v", "-use-key", "-api-key", "sk-123"]), ["--token", "-v", "-use-key", "-api-key", "***"]);
    }

    #[test]
    fn only_the_named_variables_come_back_and_never_a_secret() {
        let env: BTreeMap<String, String> = [
            ("TMUX", "1"),
            ("HOME", "2"),
            ("API_KEY", "3"),
            ("DB_PASSWORD", "4"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .into();
        let asked = ["TMUX", "API_KEY", "DB_PASSWORD", "MISSING"].map(str::to_owned);
        assert_eq!(
            named(&env, &asked),
            BTreeMap::from([("TMUX".to_owned(), "1".to_owned())])
        );
        assert!(named(&env, &[]).is_empty());
    }
}
