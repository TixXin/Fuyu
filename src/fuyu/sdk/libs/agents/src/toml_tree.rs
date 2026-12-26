use serde_json::{Map, Value};
use toml::de::{DeTable, DeValue};

/// Reads a TOML document into JSON values, so that no second tree of values is compiled in.
/// What TOML has and JSON lacks is written as `[null, text]`, which TOML cannot produce.
pub fn toml_table(text: &str) -> Option<Map<String, Value>> {
    fields(DeTable::parse(text).ok()?.into_inner())
}

fn fields(table: DeTable<'_>) -> Option<Map<String, Value>> {
    table.into_iter().map(|(key, value)| Some((key.into_inner().into_owned(), plain(value.into_inner())?))).collect()
}

fn plain(value: DeValue<'_>) -> Option<Value> {
    Some(match value {
        DeValue::String(text) => Value::String(text.into_owned()),
        DeValue::Integer(number) => i64::from_str_radix(number.as_str(), number.radix()).ok()?.into(),
        DeValue::Float(number) => float(number.as_str())?,
        DeValue::Boolean(flag) => Value::Bool(flag),
        DeValue::Datetime(time) => foreign(time.to_string()),
        DeValue::Array(items) => {
            Value::Array(items.into_iter().map(|item| plain(item.into_inner())).collect::<Option<_>>()?)
        }
        DeValue::Table(table) => Value::Object(fields(table)?),
    })
}

fn float(text: &str) -> Option<Value> {
    let text = text.strip_prefix('+').unwrap_or(text);
    match serde_json::from_str::<f64>(text) {
        Ok(number) => Some(Value::from(number)),
        Err(_) => (text.ends_with("inf") || text.ends_with("nan")).then(|| foreign(text.to_owned())),
    }
}

fn foreign(text: String) -> Value {
    Value::Array(vec![Value::Null, Value::String(text)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_accepted_is_what_the_toml_crate_accepts() {
        let samples = [
            "",
            "a = 1",
            "a = 1\na = 2",
            "[a]\n[a]",
            "a.b = 1\n[a]",
            "[[h]]\nx = 1\n[h]",
            "a = [1, \"two\", { b = 3 }]",
            "a = 9223372036854775807",
            "a = 9223372036854775808",
            "a = -9223372036854775808",
            "a = 1e999",
            "a = inf\nb = -nan\nc = +1.5\nd = 6.02e+23",
            "a = 1979-05-27T07:32:00Z\nb = 07:32:00",
            "a = 1979-13-01",
            "a = 0x1F\nb = 0o17\nc = 0b11\nd = 1_000",
            "a = 01",
            "a = \"\"\"\nx\n\"\"\"",
            "a = ",
            "a = { b = 1, b = 2 }",
            "[a",
            "model = \"x\"\n[mcp_servers.one]\nargs = []",
        ];
        for sample in samples {
            let known = toml::from_str::<toml::Table>(sample).is_ok();
            assert_eq!(toml_table(sample).is_some(), known, "{sample:?}");
        }
    }

    #[test]
    fn documents_are_equal_when_they_say_the_same_in_another_way() {
        let equal = |one: &str, other: &str| {
            assert_eq!(toml_table(one).unwrap(), toml_table(other).unwrap(), "{one} / {other}")
        };
        let differ = |one: &str, other: &str| {
            assert_ne!(toml_table(one).unwrap(), toml_table(other).unwrap(), "{one} / {other}")
        };
        equal("a = 1000\nb = 'x'", "b = \"x\"\na = 1_000");
        equal("a = 16", "a = 0x10");
        equal("a = 1.0", "a = +1.00");
        equal("[t]\nk = 1", "t = { k = 1 }");
        differ("a = 1", "a = 1.0");
        differ("a = 1979-05-27", "a = \"1979-05-27\"");
        differ("a = inf", "a = \"inf\"");
        differ("a = [1, 2]", "a = [2, 1]");
    }
}
