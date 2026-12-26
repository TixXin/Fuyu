const HIDDEN: &str = "[REDACTED]";

const PREFIXES: [(&str, usize); 11] = [
    ("Bearer ", 12),
    ("sk-ant-", 12),
    ("sk-proj-", 12),
    ("sk-", 20),
    ("ghp_", 16),
    ("gho_", 16),
    ("github_pat_", 16),
    ("AIza", 20),
    ("xoxb-", 16),
    ("xoxp-", 16),
    ("AKIA", 12),
];

const NAMES: [&str; 11] = [
    "API_KEY",
    "APIKEY",
    "SECRET",
    "TOKEN",
    "PASSWORD",
    "PASSWD",
    "PRIVATE_KEY",
    "ACCESS_KEY",
    "AUTHORIZATION",
    "AUTH_HEADER",
    "COOKIE",
];

fn secret_name(word: &str) -> bool {
    let upper = word.to_ascii_uppercase();
    NAMES.iter().any(|name| upper.contains(name))
}

fn in_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

fn in_key(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+' | '/' | '=')
}

fn prefixed(text: &str) -> Option<(usize, usize)> {
    PREFIXES.iter().find_map(|(prefix, least)| {
        let after = text.strip_prefix(prefix)?;
        let long = after.find(|c| !in_key(c)).unwrap_or(after.len());
        let shown = if *prefix == "Bearer " { prefix.len() } else { 0 };
        (long >= *least).then_some((shown, prefix.len() + long))
    })
}

fn assigned(after: &str) -> Option<(usize, usize)> {
    let quoted = after.strip_prefix('"');
    let rest = quoted.unwrap_or(after).trim_start_matches([' ', '\t']);
    let mark = if quoted.is_some() { rest.strip_prefix([':', '=']) } else { rest.strip_prefix('=') }?;
    let value = if quoted.is_some() { mark.trim_start_matches([' ', '\t']) } else { mark };
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
    let value = &value[quote.map_or(0, char::len_utf8)..];
    let long = match quote {
        Some(quote) => value.find([quote, '\n']),
        None => value.find(|c: char| c.is_whitespace() || matches!(c, ';' | ',' | ')' | ']' | '}')),
    }
    .unwrap_or(value.len());
    (long > 0).then_some((after.len() - value.len(), after.len() - value.len() + long))
}

/// The text with what looks like a key or a password replaced.
pub fn mask(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut inside = false;
    while let Some(c) = rest.chars().next() {
        if !inside && let Some((shown, long)) = prefixed(rest) {
            out.push_str(&rest[..shown]);
            out.push_str(HIDDEN);
            rest = &rest[long..];
            continue;
        }
        if !inside && in_name(c) {
            let long = rest.find(|c| !in_name(c)).unwrap_or(rest.len());
            let (word, after) = rest.split_at(long);
            if secret_name(word) && let Some((from, to)) = assigned(after) {
                out.push_str(word);
                out.push_str(&after[..from]);
                out.push_str(HIDDEN);
                rest = &after[to..];
                continue;
            }
        }
        inside = in_name(c);
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn keys_and_passwords_are_hidden_and_the_rest_stays() {
        let cases = [
            ("export OPENAI_API_KEY=abc123 && run", "export OPENAI_API_KEY=[REDACTED] && run"),
            ("password='open sesame';", "password='[REDACTED]';"),
            (r#"{"access_token": "abcd", "name": "甲"}"#, r#"{"access_token": "[REDACTED]", "name": "甲"}"#),
            ("Authorization: Bearer abcdefghijkl.mnop", "Authorization: Bearer [REDACTED]"),
            ("用 sk-ant-api03-abcdefghijkl 试试", "用 [REDACTED] 试试"),
            ("a task-force of risk-takers", "a task-force of risk-takers"),
            ("the token count is 12, password: ask", "the token count is 12, password: ask"),
            ("TOKEN=", "TOKEN="),
        ];
        for (text, shown) in cases {
            assert_eq!(mask(text), shown, "{text}");
        }
    }
}
