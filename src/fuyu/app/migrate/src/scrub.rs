use serde_json::Value;

const WORDS: [&str; 9] =
    ["password", "passwd", "token", "secret", "authcode", "apikey", "credential", "authorization", "cookie"];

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
    Some(cleaned(&text).unwrap_or(text))
}

fn cleaned(text: &str) -> Option<String> {
    if text.trim_start().starts_with(['{', '[']) {
        let mut value: Value = serde_json::from_str(text).ok()?;
        return clean(&mut value).then(|| value.to_string());
    }
    without_login(text)
}

fn clean(value: &mut Value) -> bool {
    match value {
        Value::Object(fields) => {
            let before = fields.len();
            fields.retain(|name, held| !(named(name) && can_hold_one(held)));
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

fn without_login(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (_, host) = rest[..end].rsplit_once('@')?;
    Some(format!("{scheme}://{host}{}", &rest[end..]))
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
}
