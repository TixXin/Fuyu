use serde_json::{Map, Number, Value};

const BLANK: u8 = b'x';
const WORD: usize = 40;
const HEAD: usize = 24;
const CLEAR: [&str; 14] = [
    "id",
    "protocol",
    "locale",
    "utc_offset_min",
    "system",
    "service",
    "method",
    "caller",
    "watch",
    "seq",
    "from",
    "to",
    "visible",
    "command",
];

pub fn bytes(all: &mut [u8]) {
    all.fill(BLANK);
}

pub fn names(mut entries: &mut [u8]) {
    while entries.len() > HEAD {
        let (head, rest) = entries.split_at_mut(HEAD);
        let mut length = [0; 4];
        length.copy_from_slice(&head[16..20]);
        head[8..16].copy_from_slice(&1u64.to_le_bytes());
        let end = rest.len().min(u32::from_le_bytes(length) as usize);
        let (name, after) = rest.split_at_mut(end);
        if !matches!(&*name, b"." | b"..") {
            bytes(name);
        }
        entries = after;
    }
    let end = entries.len().min(16);
    if let Some(mark) = entries.get_mut(8..end) {
        mark.fill(0);
    }
}

fn is_word(text: &str) -> bool {
    text.len() <= WORD
        && text.starts_with(|first: char| first.is_ascii_lowercase())
        && text
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || matches!(one, '_' | '-'))
}

fn blank(text: &str) -> String {
    char::from(BLANK).to_string().repeat(text.len())
}

fn number(real: &Number) -> Number {
    if real.is_f64() {
        return Number::from_f64(0.5).unwrap_or_else(|| 0.into());
    }
    let ones = |digit: char| if digit == '-' { '-' } else { '1' };
    let made: String = real.to_string().chars().map(ones).collect();
    serde_json::from_str(&made).unwrap_or_else(|_| 1.into())
}

fn veiled(value: Value) -> Value {
    match value {
        Value::String(text) => Value::String(blank(&text)),
        Value::Number(real) => Value::Number(number(&real)),
        Value::Array(all) => Value::Array(all.into_iter().map(veiled).collect()),
        Value::Object(fields) => each(fields, |_, value| veiled(value)),
        plain @ (Value::Null | Value::Bool(_)) => plain,
    }
}

fn each(fields: Map<String, Value>, change: impl Fn(&str, Value) -> Value) -> Value {
    let changed = fields.into_iter().map(|(name, value)| {
        let value = change(&name, value);
        let name = if is_word(&name) { name } else { blank(&name) };
        (name, value)
    });
    Value::Object(changed.collect())
}

fn word(value: Value) -> Value {
    match value {
        Value::String(text) if is_word(&text) => Value::String(text),
        other => veiled(other),
    }
}

fn part(name: &str, value: Value) -> Value {
    match (name, value) {
        ("surface", Value::Object(surface)) => each(surface, |name, value| match name {
            "point" => value,
            _ => word(value),
        }),
        ("frame", Value::Object(frame)) => each(frame, |name, value| match name {
            "width" | "height" | "dark" => value,
            "widget" => match value {
                Value::Object(widget) => each(widget, |name, value| match name {
                    "instance" | "place" | "size" => word(value),
                    "revision" => value,
                    _ => veiled(value),
                }),
                other => veiled(other),
            },
            _ => veiled(value),
        }),
        ("failure", Value::Object(failure)) => each(failure, |name, value| match name {
            "code" => word(value),
            _ => veiled(value),
        }),
        ("view_nodes" | "view_features", Value::Array(items)) => {
            Value::Array(items.into_iter().map(word).collect())
        }
        ("list" | "why", value) => word(value),
        (name, value) if CLEAR.contains(&name) => value,
        (_, value) => veiled(value),
    }
}

fn message(value: Value) -> Value {
    match value {
        Value::Object(kinds) => each(kinds, |kind, body| match body {
            Value::Object(fields) if kind == "delivery" => each(fields, |name, value| match name {
                "state" => word(value),
                "revision" => value,
                _ => part(name, value),
            }),
            Value::Object(fields) => each(fields, part),
            other => veiled(other),
        }),
        other => veiled(other),
    }
}

pub fn batch(batch: &[u8]) -> Vec<u8> {
    let read = serde_json::from_slice(batch).ok();
    let kept = read.and_then(|value| match value {
        Value::Array(all) => {
            serde_json::to_vec(&all.into_iter().map(message).collect::<Vec<_>>()).ok()
        }
        _ => None,
    });
    kept.unwrap_or_else(|| vec![BLANK; batch.len()])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SECRET: &str = "hunter2-密码";

    #[test]
    fn a_batch_keeps_who_and_what_and_loses_every_content() {
        let real = json!([
            { "start": { "id": 1, "locale": "zh-CN", "data_dir": SECRET,
                "settings": { "token": SECRET, "size": 420 }, "state": { SECRET: [SECRET, 1.25, true] }, "memory": SECRET } },
            { "memory": { "body": { "text": SECRET } } },
            { "done": { "id": 4207, "body": { "status": 200, "body": SECRET, "none": null } } },
            { "failed": { "id": 9, "failure": { "code": "denied", "message": SECRET } } },
            { "call": { "id": 3, "service": "@a/b:todos/v1", "method": "add", "caller": ["@a/c"], "body": SECRET } },
            { "act": { "surface": { "point": "island.page/v2", "id": "main" },
                "act": { "action": SECRET, "row": SECRET, "value": SECRET } } },
            { "visible": { "surface": { "point": "island.page/v2", "id": SECRET }, "visible": true } },
            { "command": { "id": 5, "command": "translate", "input": { "text": SECRET } } },
            SECRET
        ]);
        let kept = batch(real.to_string().as_bytes());
        let gone = "x".repeat(SECRET.len());
        assert_eq!(
            serde_json::from_slice::<Value>(&kept).unwrap(),
            json!([
                { "start": { "id": 1, "locale": "zh-CN", "data_dir": gone,
                    "settings": { "token": gone, "size": 111 }, "state": { gone.clone(): [gone, 0.5, true] }, "memory": gone } },
                { "memory": { "body": { "text": gone } } },
                { "done": { "id": 4207, "body": { "status": 111, "body": gone, "none": null } } },
                { "failed": { "id": 9, "failure": { "code": "denied", "message": gone } } },
                { "call": { "id": 3, "service": "@a/b:todos/v1", "method": "add", "caller": ["@a/c"], "body": gone } },
                { "act": { "surface": { "point": "island.page/v2", "id": "main" },
                    "act": { "action": gone, "row": gone, "value": gone } } },
                { "visible": { "surface": { "point": "island.page/v2", "id": gone }, "visible": true } },
                { "command": { "id": 5, "command": "translate", "input": { "text": gone } } },
                gone
            ])
        );
        assert_eq!(batch(SECRET.as_bytes()), gone.as_bytes());
    }

    #[test]
    fn numbers_keep_their_sign_and_their_length() {
        let veil = |text: &str| veiled(serde_json::from_str(text).unwrap()).to_string();
        assert_eq!(veil("-4207"), "-1111");
        assert_eq!(veil("18446744073709551615"), "11111111111111111111");
        assert_eq!(veil("0.75"), "0.5");
    }

    #[test]
    fn a_folder_keeps_its_shape_and_loses_the_names() {
        let entry = |name: &str| {
            let mut bytes = vec![7; HEAD];
            bytes[16..20].copy_from_slice(&(name.len() as u32).to_le_bytes());
            bytes.extend_from_slice(name.as_bytes());
            bytes
        };
        let mut all = [entry("."), entry(SECRET), entry(SECRET)].concat();
        all.truncate(all.len() - 3);
        let length = all.len();
        names(&mut all);
        assert_eq!((all.len(), all[HEAD]), (length, b'.'));
        assert!(
            !all.windows(4)
                .any(|part| SECRET.as_bytes().starts_with(part))
        );
        let second = HEAD + 1;
        assert_eq!(all[second..second + 8], [7; 8]);
        assert_eq!(all[second + 16], SECRET.len() as u8);
        assert!(all[second + HEAD..].starts_with(&vec![BLANK; SECRET.len()]));
    }

    #[test]
    fn every_inbound_message_kind_can_still_be_read_after_veiling() {
        let real = json!([
            { "closed": { "surface": { "point": "island.banner/v2", "id": "remind" }, "why": "handed-back" } },
            { "rows": { "id": 2, "surface": { "point": "island.page/v2", "id": "main" }, "list": "items", "from": 0, "to": 20 } },
            { "render": { "id": 3, "surface": { "point": "island.page/v2", "id": "main" }, "frame": { "width": 360, "height": 420, "dark": true } } },
            { "signal": { "watch": 4, "seq": 5, "body": { "secret": SECRET } } },
            { "part": { "id": 6, "body": SECRET } },
            { "cancel": { "id": 7 } },
            { "settings": { "values": { "token": SECRET } } },
            { "stop": { "id": 8 } }
        ]);
        let kept = batch(real.to_string().as_bytes());
        assert!(!String::from_utf8_lossy(&kept).contains("hunter"));
        let decoded = fuyu_api::read_batch::<fuyu_api::Inbound>(&kept);
        assert_eq!(decoded.len(), 8);
        for (index, item) in decoded.iter().enumerate() {
            assert!(item.is_ok(), "message {index} failed: {item:?}");
        }
    }

    #[test]
    fn render_widget_config_is_veiled_while_start_capabilities_and_numbered_words_survive() {
        let real = json!([
            { "start": { "id": 1, "protocol": 1, "locale": "zh-CN", "utc_offset_min": 480,
                "data_dir": SECRET, "settings": {}, "view_nodes": ["text", "h1"], "view_features": ["live"] } },
            { "render": { "id": 2, "surface": { "point": "widget/v2", "id": "tab-1" },
                "frame": { "width": 320, "height": 180, "dark": true,
                    "widget": { "instance": "w-1", "place": "desktop", "size": "medium",
                        "config": { "token": SECRET, "note": "private" }, "revision": 3 } } } },
            { "visible": { "surface": { "point": "island.page/v2", "id": "tab-2" }, "visible": true } }
        ]);
        let kept = batch(real.to_string().as_bytes());
        let text = String::from_utf8_lossy(&kept);
        assert!(!text.contains("hunter") && !text.contains("private"), "{text}");
        let parsed: Value = serde_json::from_slice(&kept).unwrap();
        assert_eq!(parsed[0]["start"]["view_nodes"], json!(["text", "h1"]));
        assert_eq!(parsed[0]["start"]["view_features"], json!(["live"]));
        assert_eq!(parsed[1]["render"]["surface"]["id"], "tab-1");
        assert_eq!(parsed[1]["render"]["frame"]["width"], 320);
        assert_eq!(parsed[1]["render"]["frame"]["widget"]["instance"], "w-1");
        assert_eq!(parsed[1]["render"]["frame"]["widget"]["revision"], 3);
        assert_eq!(
            parsed[1]["render"]["frame"]["widget"]["config"]["token"],
            "x".repeat(SECRET.len())
        );
        assert_eq!(parsed[1]["render"]["frame"]["widget"]["config"]["note"], "xxxxxxx");
        assert_eq!(parsed[2]["visible"]["surface"]["id"], "tab-2");
        let decoded = fuyu_api::read_batch::<fuyu_api::Inbound>(&kept);
        assert_eq!(decoded.len(), 3);
        for (index, item) in decoded.iter().enumerate() {
            assert!(item.is_ok(), "message {index} failed: {item:?}");
        }
    }
}
