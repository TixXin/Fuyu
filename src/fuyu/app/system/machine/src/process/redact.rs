use std::collections::BTreeMap;

const MARKS: [&str; 5] = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD"];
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

pub(super) fn arguments(args: Vec<String>) -> Vec<String> {
    let mut next_is_secret = false;
    args.iter()
        .map(|arg| {
            let words: Vec<String> = arg
                .split(' ')
                .map(|word| one(word, &mut next_is_secret))
                .collect();
            words.join(" ")
        })
        .collect()
}

fn one(word: &str, next_is_secret: &mut bool) -> String {
    if word.is_empty() {
        return String::new();
    }
    if std::mem::take(next_is_secret) && !word.starts_with('-') {
        return HIDDEN.to_owned();
    }
    if let Some(cleared) = without_login(word) {
        return cleared;
    }
    if word.contains('=') {
        return word.split_inclusive(['&', '?', ';']).map(pair).collect();
    }
    let flag = word.starts_with('-') || word.starts_with('/');
    if flag
        && let Some((name, _)) = word.split_once(':')
        && secret(name)
    {
        return format!("{name}:{HIDDEN}");
    }
    let bare = word.trim_start_matches(['-', '/']);
    *next_is_secret = word.eq_ignore_ascii_case("bearer")
        || (word.ends_with(':') && secret(word))
        || (flag && !bare.contains(['/', '\\']) && secret(bare));
    word.to_owned()
}

fn pair(part: &str) -> String {
    let (body, end) = match part.strip_suffix(['&', '?', ';']) {
        Some(body) => (body, &part[body.len()..]),
        None => (part, ""),
    };
    match body.split_once('=') {
        Some((name, value)) if !value.is_empty() && secret(name) => format!("{name}={HIDDEN}{end}"),
        _ => part.to_owned(),
    }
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
