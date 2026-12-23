use serde_json::{Map, Value};

const MAX_LISTED: usize = 32;
const MAX_NAME: usize = 128;

const LOCAL_WORDS: [&str; 27] = [
    "path", "paths", "pathname", "dir", "dirs", "directory", "directories", "folder", "folders", "cwd", "command", "commands", "cmd", "commandline", "cmdline", "exe", "exec", "executable", "executables",
    "program", "binary", "binaries", "args", "argv", "arguments", "script", "scripts",
];
const LOCAL_ENDINGS: [&str; 5] = ["path", "paths", "dir", "folder", "exe"];
const LOCAL_ROOTS: [&str; 13] = ["~/", "/Users/", "/home/", "/Applications/", "/Volumes/", "/Library/", "/opt/", "/usr/", "/bin/", "/tmp/", "/private/", "/var/", "/etc/"];

pub fn key_words(key: &str) -> Vec<String> {
    let chars: Vec<char> = key.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (at, ch) in chars.iter().enumerate() {
        let separator = !ch.is_alphanumeric();
        let previous_upper = at > 0 && chars[at - 1].is_ascii_uppercase();
        let next_lower = chars.get(at + 1).is_some_and(char::is_ascii_lowercase);
        let starts_word = ch.is_ascii_uppercase() && (!previous_upper || next_lower);
        if (separator || starts_word) && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        if !separator {
            current.push(ch.to_ascii_lowercase());
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn names_local(key: &str) -> bool {
    let words = key_words(key);
    words.iter().any(|word| LOCAL_WORDS.contains(&word.as_str()) || LOCAL_ENDINGS.iter().any(|ending| word.ends_with(ending))) || words.last().is_some_and(|word| word == "file" || word == "files")
}

fn is_local_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive = bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/');
    drive || text.starts_with("\\\\") || text.to_ascii_lowercase().starts_with("file://") || LOCAL_ROOTS.iter().any(|root| text.starts_with(root))
}

fn is_local(key: &str, value: &Value) -> bool {
    !matches!(value, Value::Bool(_) | Value::Number(_)) && (names_local(key) || holds_local(value))
}

fn object_has_local(fields: &Map<String, Value>) -> bool {
    fields.iter().any(|(key, inner)| is_local(key, inner) || inner.as_object().is_some_and(object_has_local))
}

fn holds_local(value: &Value) -> bool {
    match value {
        Value::String(text) => is_local_path(text),
        Value::Array(items) => items.iter().any(|item| holds_local(item) || item.as_object().is_some_and(object_has_local)),
        _ => false,
    }
}

fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

fn take_from(fields: &mut Map<String, Value>, prefix: &str, taken: &mut Vec<String>) {
    fields.retain(|key, value| {
        let name = format!("{prefix}{key}");
        if is_local(key, value) {
            if !is_blank(value) {
                taken.push(name);
            }
            return false;
        }
        if let Value::Object(inner) = value {
            let had_fields = !inner.is_empty();
            take_from(inner, &format!("{name}."), taken);
            return !(had_fields && inner.is_empty());
        }
        true
    });
}

pub fn take_local(config: &mut Value) -> Vec<String> {
    let mut taken = Vec::new();
    if let Value::Object(fields) = config {
        take_from(fields, "", &mut taken);
    }
    taken
}

pub fn listed(raw: Option<&Value>, taken: Vec<String>) -> Vec<String> {
    let stated = raw.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned);
    let mut names: Vec<String> = stated.chain(taken).filter(|name| !name.is_empty() && name.chars().count() <= MAX_NAME).collect();
    names.sort();
    names.dedup();
    names.truncate(MAX_LISTED);
    names
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::{key_words, listed, take_local};

    const CASES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../../tests/fixtures/plugin-config-keys.json"));

    #[test]
    fn paths_commands_and_programs_are_told_apart_like_in_the_windows() {
        let cases: Value = serde_json::from_str(CASES).expect("cases");
        for case in cases["local"].as_array().expect("local") {
            let mut config = case.clone();
            assert_eq!(take_local(&mut config).len(), 1, "{case} should stay on this computer");
            assert_eq!(config, json!({}), "{case}");
        }
        for case in cases["travels"].as_array().expect("travels") {
            let mut config = case.clone();
            assert!(take_local(&mut config).is_empty(), "{case} should travel");
            assert_eq!(&config, case);
        }
        for case in cases["parts"].as_array().expect("parts") {
            let mut config = case["config"].clone();
            assert_eq!(json!(take_local(&mut config)), case["local"]);
            assert_eq!(config, case["kept"]);
        }
    }

    #[test]
    fn the_same_field_names_count_as_secrets_as_in_the_windows() {
        let cases: Value = serde_json::from_str(CASES).expect("cases");
        assert_eq!(json!(crate::sync::categories::settings::SECRET_WORDS), cases["secrets"]);
    }

    #[test]
    fn words_split_at_capitals_and_keep_abbreviations_whole() {
        assert_eq!(key_words("apiURL"), ["api", "url"]);
        assert_eq!(key_words("CLIPath"), ["cli", "path"]);
        assert_eq!(key_words("log_file-name"), ["log", "file", "name"]);
    }

    #[test]
    fn the_list_of_left_out_keys_is_short_and_free_of_repeats() {
        assert_eq!(listed(Some(&json!(["b", 3, "a", ""])), vec!["b".into(), "c".into()]), ["a", "b", "c"]);
        assert_eq!(listed(Some(&json!((0..90).map(|at| format!("k{at}")).collect::<Vec<_>>())), Vec::new()).len(), 32);
    }
}
