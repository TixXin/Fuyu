use serde_json::Value;

const WORDS: [&str; 14] = [
    "password", "passwd", "token", "secret", "authcode", "apikey", "credential", "authorization", "cookie",
    "bearer", "webhook", "privatekey", "accesskey", "devicekey",
];
const LABELS: [&str; 3] = ["name", "key", "header"];

fn named(name: &str) -> bool {
    let plain: String = name.chars().filter(|c| *c != '-' && *c != '_').flat_map(char::to_lowercase).collect();
    WORDS.iter().any(|word| plain.contains(word))
}

fn can_hold_one(value: &Value) -> bool {
    match value {
        Value::String(text) => !text.is_empty(),
        Value::Object(_) | Value::Array(_) => true,
        _ => false,
    }
}

pub(crate) fn setting(key: &str, text: String) -> Option<String> {
    if named(key) {
        return None;
    }
    if written_as_json(&text) && serde_json::from_str::<Value>(&text).is_err() && named(&text) {
        return None;
    }
    Some(cleaned(&text).unwrap_or(text))
}

fn written_as_json(text: &str) -> bool {
    text.trim_start().starts_with(['{', '['])
}

fn cleaned(text: &str) -> Option<String> {
    if written_as_json(text) {
        return match serde_json::from_str::<Value>(text) {
            Ok(mut value) => clean(&mut value).then(|| value.to_string()),
            Err(_) => without_login(text),
        };
    }
    without_login(text)
}

fn clean(value: &mut Value) -> bool {
    match value {
        Value::Object(fields) => {
            let before = fields.len();
            let labelled = LABELS.iter().any(|label| fields.get(*label).and_then(Value::as_str).is_some_and(named));
            fields.retain(|name, held| !((named(name) || (labelled && name == "value")) && can_hold_one(held)));
            let mut changed = fields.len() != before;
            for held in fields.values_mut() {
                changed |= clean(held);
            }
            changed
        }
        Value::Array(items) => items.iter_mut().fold(false, |changed, item| clean(item) | changed),
        Value::String(text) => match cleaned(text) {
            Some(better) => {
                *text = better;
                true
            }
            None => false,
        },
        _ => false,
    }
}

fn scheme_before(prefix: &str) -> &str {
    let start = prefix
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
        .map_or(0, |at| at + 1);
    &prefix[start..]
}

fn strips_user_only(scheme: &str) -> bool {
    matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "webdav" | "webdavs" | "dav" | "davs" | "ftp" | "ftps" | "ws" | "wss" | "socks" | "socks4" | "socks5" | "socks5h"
    )
}

fn without_login(text: &str) -> Option<String> {
    let mut parts = text.split("://");
    let mut out = parts.next()?.to_owned();
    let mut changed = false;
    for rest in parts {
        let strip_bare_user = strips_user_only(scheme_before(&out));
        out.push_str("://");
        let end = rest
            .find(|c: char| {
                matches!(c, '/' | '?' | '#' | '"' | '\'' | ')' | ']' | '}' | '(' | '[' | '{' | ',' | ';' | '<' | '>' | '\\')
                    || c.is_whitespace()
            })
            .unwrap_or(rest.len());
        match rest[..end].rsplit_once('@') {
            Some((login, host)) if login.contains(':') || strip_bare_user => {
                out.push_str(host);
                out.push_str(&rest[end..]);
                changed = true;
            }
            _ => out.push_str(rest),
        }
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::setting;

    fn kept(value: Value) -> Value {
        serde_json::from_str(&setting("fuyu-settings", value.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn fields_that_can_hold_a_secret_are_taken_out_at_any_depth() {
        let held = json!({
            "apiKey": "k", "Access_Token": "t", "nested": [{ "auth-code": "a", "host": "h" }],
            "secrets": ["s"], "headers": { "Authorization": "Bearer x", "Accept": "*" },
            "passwordWarn": true, "contextTokens": 4096, "token": "", "password": null,
        });
        assert_eq!(
            kept(held),
            json!({
                "nested": [{ "host": "h" }], "headers": { "Accept": "*" },
                "passwordWarn": true, "contextTokens": 4096, "token": "", "password": null,
            })
        );
    }

    #[test]
    fn json_inside_a_string_and_a_login_inside_an_address_go_too() {
        let held = json!({ "values": { "config": "{\"token\":\"t\",\"city\":\"c\"}" }, "server": "https://me:pw@example.invalid/a@b?c=1" });
        assert_eq!(
            kept(held),
            json!({ "values": { "config": "{\"city\":\"c\"}" }, "server": "https://example.invalid/a@b?c=1" })
        );
        assert_eq!(setting("fuyu-save-directory", "http://u@example.invalid".into()).unwrap(), "http://example.invalid");
    }

    #[test]
    fn what_holds_no_secret_stays_word_for_word() {
        for text in ["en", "{ \"b\": 1, \"a\": \"me@example.invalid\" }", "{broken", "[1,2]", "mailto:me@example.invalid"] {
            assert_eq!(setting("fuyu-settings", text.to_owned()).unwrap(), text);
        }
        assert_eq!(setting("fuyu-sync-token", "x".into()), None);
    }

    #[test]
    fn every_word_the_old_sync_left_out_is_left_out_here() {
        let held = json!({ "Bearer": "a", "webhookUrl": "b", "private_key": "c", "accessKeyId": "d", "device-key": "e", "city": "c" });
        assert_eq!(kept(held), json!({ "city": "c" }));
    }

    #[test]
    fn a_value_named_beside_it_and_every_login_in_a_line_go_too() {
        let held = json!({
            "headers": [{ "name": "Authorization", "value": "Bearer x" }, { "key": "x-api-key", "value": "k" }, { "header": "Accept", "value": "*" }],
            "line": "curl https://a:b@one.invalid/x then https://c:d@two.invalid/y?page=1",
        });
        assert_eq!(
            kept(held),
            json!({
                "headers": [{ "name": "Authorization" }, { "key": "x-api-key" }, { "header": "Accept", "value": "*" }],
                "line": "curl https://one.invalid/x then https://two.invalid/y?page=1",
            })
        );
    }

    #[test]
    fn broken_json_that_names_a_secret_is_not_handed_over() {
        assert_eq!(setting("fuyu-settings", r#"{"apiKey":"sk-1234567890", broken"#.into()), None);
        assert_eq!(setting("fuyu-settings", r#"[{"token":"t""#.into()), None);
    }

    #[test]
    fn broken_json_strips_url_credentials_and_plain_text_after_urls_stays_intact() {
        assert_eq!(
            setting("fuyu-settings", r#"{"url":"https://u:pw@host.invalid/dav", broken"#.into()).unwrap(),
            r#"{"url":"https://host.invalid/dav", broken"#
        );
        let mention = "([文](https://a.invalid),@小王)";
        assert_eq!(setting("fuyu-settings", mention.into()).unwrap(), mention);
        let ssh = "ssh://git@github.invalid/a/b";
        assert_eq!(setting("fuyu-settings", ssh.into()).unwrap(), ssh);
        assert_eq!(
            setting("fuyu-settings", "ssh://git:pw@github.invalid/a/b".into()).unwrap(),
            "ssh://github.invalid/a/b"
        );
    }
}
