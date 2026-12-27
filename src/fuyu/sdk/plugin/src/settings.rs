use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use fuyu_api::SettingKind;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Env, Failure};

type RecordRow = BTreeMap<String, Value>;
type ColumnSpec = (&'static str, SettingKind, Option<&'static str>, Option<&'static str>);

struct ParsedColumn<'a> {
    key: &'a str,
    kind: SettingKind,
    default: Option<Value>,
    options: Option<Vec<Value>>,
}

fn bad_setting(key: &str) -> Failure {
    Failure::new(Failure::BAD_PARAMS, format!("invalid setting {key}"))
}

fn read<T: DeserializeOwned>(key: &str, value: &Value) -> Result<T, Failure> {
    if let Ok(value) = serde_json::from_value(value.clone()) {
        return Ok(value);
    }
    let converted = match value {
        Value::String(text) => {
            let trimmed = text.trim();
            trimmed.parse::<i64>().map(Value::from).ok()
                .or_else(|| trimmed.parse::<u64>().map(Value::from).ok())
                .or_else(|| {
                    if !trimmed.contains(['.', 'e', 'E']) {
                        return None;
                    }
                    trimmed.parse::<f64>().ok().and_then(serde_json::Number::from_f64).map(Value::Number)
                })
        }
        Value::Number(number) => Some(Value::String(number.to_string())),
        _ => None,
    };
    converted.and_then(|old| serde_json::from_value(old).ok())
        .ok_or_else(|| bad_setting(key))
}

fn read_paths(key: &str, value: &Value) -> Result<Vec<String>, Failure> {
    let items = value.as_array().ok_or_else(|| bad_setting(key))?;
    let mut paths = Vec::with_capacity(items.len());
    for item in items {
        let path = item.as_str().filter(|s| !s.is_empty() && !s.contains('\0')).ok_or_else(|| bad_setting(key))?;
        paths.push(path.to_owned());
    }
    Ok(paths)
}

fn json_scalar(value: &Value) -> bool {
    value.is_string() || value.is_boolean() || value.as_f64().is_some_and(f64::is_finite)
}

fn scalar_key(value: &Value) -> Option<String> {
    match value {
        Value::Bool(flag) => Some(format!("b:{flag}")),
        Value::String(text) => Some(format!("s:{text}")),
        Value::Number(num) => {
            if let Some(i) = num.as_i64() {
                Some(format!("n:{i}"))
            } else if let Some(u) = num.as_u64() {
                Some(format!("n:{u}"))
            } else if let Some(f) = num.as_f64().filter(|v| v.is_finite()) {
                if f == 0.0 {
                    Some("n:0".to_owned())
                } else if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
                    Some(format!("n:{}", f as i64))
                } else {
                    Some(format!("n:{f}"))
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn same_scalar(one: &Value, other: &Value) -> bool {
    one == other || one.as_f64().zip(other.as_f64()).is_some_and(|(a, b)| a == b)
}

fn same_scalar_kind(sample: &Value, value: &Value) -> bool {
    match sample {
        Value::Bool(_) => value.is_boolean(),
        Value::Number(_) => value.as_f64().is_some_and(f64::is_finite),
        Value::String(_) => value.is_string(),
        _ => false,
    }
}

fn check_option_values(options: &[Value]) -> bool {
    if options.is_empty() {
        return false;
    }
    let mut seen = BTreeSet::new();
    for item in options {
        let val = item.get("value").unwrap_or(item);
        let Some(token) = scalar_key(val) else { return false };
        if !seen.insert(token) {
            return false;
        }
    }
    true
}

fn check_choice_item(options: Option<&[Value]>, default: Option<&Value>, kind: SettingKind, value: &Value) -> bool {
    if !json_scalar(value) {
        return false;
    }
    if let Some(opts) = options {
        return opts.iter().any(|item| same_scalar(item.get("value").unwrap_or(item), value));
    }
    let Some(def) = default else { return true };
    if kind == SettingKind::Multi {
        def.as_array().is_some_and(|list| list.first().is_none_or(|first| same_scalar_kind(first, value)))
    } else {
        same_scalar_kind(def, value)
    }
}

fn check_column_value(kind: SettingKind, options: Option<&[Value]>, default: Option<&Value>, value: &Value) -> bool {
    match kind {
        SettingKind::Toggle => value.is_boolean(),
        SettingKind::Number | SettingKind::Slider => value.as_f64().is_some_and(f64::is_finite),
        SettingKind::Text | SettingKind::Multiline | SettingKind::Color
        | SettingKind::Hotkey | SettingKind::Time | SettingKind::Date => value.is_string(),
        SettingKind::Weekday => value.as_array().is_some_and(|items| {
            items.iter().all(|d| {
                d.as_u64().is_some_and(|n| (1..=7).contains(&n))
                    || d.as_f64().is_some_and(|n| n.is_finite() && n.fract() == 0.0 && (1.0..=7.0).contains(&n))
            })
        }),
        SettingKind::Choice | SettingKind::Select => check_choice_item(options, default, kind, value),
        SettingKind::Multi => value.as_array().is_some_and(|items| {
            items.iter().all(|item| check_choice_item(options, default, kind, item))
        }),
        _ => false,
    }
}

fn valid_key_name(id: &str) -> bool {
    !id.is_empty() && !id.contains(|c: char| c.is_whitespace() || c.is_control())
}

fn read_records_checked(
    key: &str,
    value: &Value,
    id_key: &str,
    unique_by: &str,
    parsed_cols: &[ParsedColumn<'_>],
) -> Result<Vec<RecordRow>, Failure> {
    if parsed_cols.is_empty() {
        return Err(bad_setting(key));
    }
    let mut seen_cols = BTreeSet::new();
    for col in parsed_cols {
        if !valid_key_name(col.key) || !seen_cols.insert(col.key) {
            return Err(bad_setting(key));
        }
        if matches!(
            col.kind,
            SettingKind::Password | SettingKind::List | SettingKind::File | SettingKind::Folder | SettingKind::Unknown
        ) {
            return Err(bad_setting(key));
        }
        if let Some(opts) = &col.options
            && (!matches!(col.kind, SettingKind::Choice | SettingKind::Select | SettingKind::Multi)
                || !check_option_values(opts))
        {
            return Err(bad_setting(key));
        }
        if let Some(def) = &col.default
            && !check_column_value(col.kind, col.options.as_deref(), Some(def), def)
        {
            return Err(bad_setting(key));
        }
    }
    if id_key.is_empty() || !parsed_cols.iter().any(|col| col.key == id_key && col.kind == SettingKind::Text) {
        return Err(bad_setting(key));
    }
    if !unique_by.is_empty() && !parsed_cols.iter().any(|col| {
        col.key == unique_by && !matches!(col.kind, SettingKind::Multi | SettingKind::Weekday)
    }) {
        return Err(bad_setting(key));
    }
    let rows = value.as_array().ok_or_else(|| bad_setting(key))?;
    let mut ids = BTreeSet::new();
    let mut unique = BTreeSet::new();
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let obj = row.as_object().ok_or_else(|| bad_setting(key))?;
        let id = obj.get(id_key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(|| bad_setting(key))?;
        if !ids.insert(id.to_owned()) {
            return Err(bad_setting(key));
        }
        let mut record: RecordRow = obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for col in parsed_cols {
            match obj.get(col.key) {
                Some(present) => {
                    if !check_column_value(col.kind, col.options.as_deref(), col.default.as_ref(), present) {
                        return Err(bad_setting(key));
                    }
                }
                None => {
                    let Some(def) = &col.default else { return Err(bad_setting(key)) };
                    record.insert(col.key.to_owned(), def.clone());
                }
            }
        }
        if !unique_by.is_empty() {
            let val = record.get(unique_by).ok_or_else(|| bad_setting(key))?;
            let Some(token) = scalar_key(val) else { return Err(bad_setting(key)) };
            if !unique.insert(token) {
                return Err(bad_setting(key));
            }
        }
        out.push(record);
    }
    Ok(out)
}

fn read_records(
    key: &str,
    value: &Value,
    id_key: &str,
    unique_by: &str,
    columns: &[ColumnSpec],
) -> Result<Vec<RecordRow>, Failure> {
    let mut parsed_cols = Vec::with_capacity(columns.len());
    for &(col_key, col_kind, col_default, col_options) in columns {
        let default = match col_default {
            Some(raw) => Some(serde_json::from_str::<Value>(raw).map_err(|_| bad_setting(key))?),
            None => None,
        };
        let options = match col_options {
            Some(raw) => Some(serde_json::from_str::<Vec<Value>>(raw).map_err(|_| bad_setting(key))?),
            None => None,
        };
        parsed_cols.push(ParsedColumn { key: col_key, kind: col_kind, default, options });
    }
    read_records_checked(key, value, id_key, unique_by, &parsed_cols)
}

impl Env {
    /// 缺键返回 Ok(None)。值写错返回错误。数字和数字字符串可以互读。
    pub fn try_setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, Failure> {
        self.settings.get(key).map(|value| read(key, value)).transpose()
    }
}

#[derive(Clone, Copy)]
enum Shape<T> {
    Plain(fn(&str, &Value) -> Result<T, Failure>),
    Records {
        id_key: &'static str,
        unique_by: &'static str,
        columns: &'static [ColumnSpec],
        convert: fn(Vec<RecordRow>) -> T,
    },
}

/// 指定了类型和清单默认值的设置键。
pub struct SettingKey<T> {
    key: &'static str,
    default: Option<&'static str>,
    shape: Shape<T>,
    kind: PhantomData<fn() -> T>,
}

impl SettingKey<Vec<String>> {
    /// 多选文件或目录的设置键。每项必须是非空且不含空字节的路径字符串。
    pub const fn paths(key: &'static str, default: Option<&'static str>) -> Self {
        Self { key, default, shape: Shape::Plain(read_paths), kind: PhantomData }
    }
}

impl SettingKey<Vec<RecordRow>> {
    /// 带列定义的对象列表设置键。校验行号唯一与列类型，保留顺序与附加列，并补齐缺省可选列。
    pub const fn records(
        key: &'static str,
        default: Option<&'static str>,
        id_key: &'static str,
        unique_by: &'static str,
        columns: &'static [ColumnSpec],
    ) -> Self {
        Self {
            key,
            default,
            shape: Shape::Records { id_key, unique_by, columns, convert: std::convert::identity },
            kind: PhantomData,
        }
    }
}

impl<T: DeserializeOwned> SettingKey<T> {
    /// 创建普通设置键。
    pub const fn new(key: &'static str, default: Option<&'static str>) -> Self {
        Self { key, default, shape: Shape::Plain(read), kind: PhantomData }
    }

    /// 只有缺键时才回退到清单默认值。两者都没有时返回 not-found。
    pub fn read(&self, env: &Env) -> Result<T, Failure> {
        if let Some(value) = env.settings.get(self.key) {
            return self.decode(value);
        }
        let default = self.default.ok_or_else(|| Failure::new(Failure::NOT_FOUND, self.key))?;
        let value = serde_json::from_str(default).map_err(|_| bad_setting(self.key))?;
        self.decode(&value)
    }

    fn decode(&self, value: &Value) -> Result<T, Failure> {
        match self.shape {
            Shape::Plain(reader) => reader(self.key, value),
            Shape::Records { id_key, unique_by, columns, convert } => {
                read_records(self.key, value, id_key, unique_by, columns).map(convert)
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn value_type(setting: &fuyu_api::Setting) -> Result<&'static str, Failure> {
    use fuyu_api::SettingKind::*;
    let option = setting.options.first().map(|v| v.get("value").unwrap_or(v));
    let example = match &setting.default {
        Value::Null => option,
        Value::Array(list) => list.first().or(option),
        value => Some(value),
    };
    let scalar = match example {
        Some(Value::Bool(_)) => "bool",
        Some(Value::Number(n)) if n.is_i64() => "i64",
        Some(Value::Number(_)) => "f64",
        _ => "String",
    };
    Ok(match setting.kind {
        Toggle => "bool",
        Number | Slider => "f64",
        Choice | Select => scalar,
        Weekday => "Vec<u8>",
        List => "Vec<String>",
        Multi => match scalar {
            "i64" => "Vec<i64>",
            "f64" => "Vec<f64>",
            "bool" => "Vec<bool>",
            _ => "Vec<String>",
        },
        Text | Multiline | Password | Color | File | Folder | Hotkey | Time | Date => "String",
        _ => return Err(Failure::new(Failure::UNSUPPORTED, &setting.key)),
    })
}

#[cfg(not(target_family = "wasm"))]
fn kind_variant(kind: SettingKind) -> Option<&'static str> {
    Some(match kind {
        SettingKind::Toggle => "Toggle",
        SettingKind::Number => "Number",
        SettingKind::Slider => "Slider",
        SettingKind::Choice => "Choice",
        SettingKind::Multi => "Multi",
        SettingKind::Select => "Select",
        SettingKind::Text => "Text",
        SettingKind::Multiline => "Multiline",
        SettingKind::Color => "Color",
        SettingKind::Hotkey => "Hotkey",
        SettingKind::Time => "Time",
        SettingKind::Weekday => "Weekday",
        SettingKind::Date => "Date",
        _ => return None,
    })
}

#[cfg(not(target_family = "wasm"))]
fn check_plain_default(field: &fuyu_api::Setting, rust_type: &str) -> Result<(), Failure> {
    if field.default.is_null() {
        return Ok(());
    }
    let key = &field.key;
    let valid = match field.kind {
        SettingKind::File | SettingKind::Folder => field.default.as_str().is_some_and(|s| !s.contains('\0')),
        SettingKind::List => field.default.as_array().is_some_and(|items| items.iter().all(Value::is_string)),
        SettingKind::Password => false,
        _ => match rust_type {
            "bool" => read::<bool>(key, &field.default).is_ok(),
            "i64" => read::<i64>(key, &field.default).is_ok(),
            "f64" => read::<f64>(key, &field.default).is_ok(),
            "String" => read::<String>(key, &field.default).is_ok(),
            "Vec<u8>" => read::<Vec<u8>>(key, &field.default).is_ok(),
            "Vec<i64>" => read::<Vec<i64>>(key, &field.default).is_ok(),
            "Vec<f64>" => read::<Vec<f64>>(key, &field.default).is_ok(),
            "Vec<bool>" => read::<Vec<bool>>(key, &field.default).is_ok(),
            "Vec<String>" => read::<Vec<String>>(key, &field.default).is_ok(),
            _ => false,
        },
    };
    if valid { Ok(()) } else { Err(bad_setting(key)) }
}

/// 在 build.rs 中把 Cargo.toml 的设置生成一组 SettingKey 常量。只在构建机上读 TOML。
#[cfg(not(target_family = "wasm"))]
pub fn generate_settings(cargo: &str) -> Result<String, Failure> {
    let bad = |reason: String| Failure::new(Failure::BAD_PARAMS, reason);
    let doc: toml::Table = toml::from_str(cargo).map_err(|e| bad(e.to_string()))?;
    let fuyu = doc.get("package").and_then(|v| v.get("metadata")).and_then(|v| v.get("fuyu"))
        .ok_or_else(|| bad("missing package.metadata.fuyu".into()))?;
    let Some(raw_settings) = fuyu.get("settings") else { return Ok(String::new()) };
    let items = raw_settings.as_array()
        .ok_or_else(|| bad("package.metadata.fuyu.settings must be an array".into()))?;
    let mut names = BTreeSet::new();
    let mut output = String::new();
    for (index, item) in items.iter().enumerate() {
        let label = item.get("key").and_then(toml::Value::as_str).filter(|k| !k.is_empty())
            .map_or_else(|| format!("settings[{index}]"), str::to_owned);
        let field: fuyu_api::Setting = item.clone().try_into()
            .map_err(|e: toml::de::Error| bad(format!("invalid setting {label}: {e}")))?;
        if !valid_key_name(&field.key) {
            return Err(bad(format!("invalid or duplicate setting key {}", field.key)));
        }
        let mut name = String::new();
        for ch in field.key.chars() {
            if ch.is_ascii_uppercase() && !name.is_empty() {
                name.push('_');
            }
            name.push(if ch.is_ascii_alphanumeric() { ch.to_ascii_uppercase() } else { '_' });
        }
        if name.is_empty() || name.chars().all(|c| c == '_') || name.starts_with(|c: char| c.is_ascii_digit()) || !names.insert(name.clone()) {
            return Err(bad(format!("invalid or duplicate setting key {}", field.key)));
        }
        if field.kind == SettingKind::Unknown {
            return Err(Failure::new(Failure::UNSUPPORTED, &field.key));
        }
        let details = field.details().map_err(|why| bad(format!("invalid setting {}: {why}", field.key)))?;
        if field.extra.contains_key("multiple") && !matches!(field.kind, SettingKind::File | SettingKind::Folder) {
            return Err(bad(format!("invalid multiple on setting {}", field.key)));
        }
        if details.multiple && details.mode == "save" {
            return Err(bad(format!("invalid save mode with multiple on setting {}", field.key)));
        }
        let has_record_meta = field.extra.contains_key("item_fields") || !details.id_key.is_empty() || !details.unique_by.is_empty();
        if has_record_meta && field.kind != SettingKind::List {
            return Err(bad(format!("invalid record declaration on setting {}", field.key)));
        }
        if field.kind == SettingKind::List && details.item_fields.is_empty() && has_record_meta {
            return Err(bad(format!("empty item_fields on setting {}", field.key)));
        }
        let default = (!field.default.is_null()).then(|| field.default.to_string());
        if matches!(field.kind, SettingKind::File | SettingKind::Folder) && details.multiple {
            if !field.default.is_null() {
                read_paths(&field.key, &field.default)?;
            }
            output.push_str(&format!(
                "pub const {name}: ::fuyu_plugin::SettingKey<Vec<String>> = ::fuyu_plugin::SettingKey::paths({:?}, {default:?});\n",
                field.key
            ));
        } else if field.kind == SettingKind::List && !details.item_fields.is_empty() {
            let mut parsed_cols = Vec::with_capacity(details.item_fields.len());
            let mut col_tokens = Vec::with_capacity(details.item_fields.len());
            for col in &details.item_fields {
                if col.kind == SettingKind::Unknown {
                    return Err(Failure::new(Failure::UNSUPPORTED, format!("{}: {}", field.key, col.key)));
                }
                let col_details = col.details().map_err(|why| bad(format!("invalid setting {}.{}: {why}", field.key, col.key)))?;
                if col.extra.contains_key("item_fields")
                    || col.extra.contains_key("secret_id")
                    || col.extra.contains_key("multiple")
                    || !col_details.options_from.is_empty()
                    || !col_details.command.is_empty()
                {
                    return Err(bad(format!("invalid column {} in setting {}", col.key, field.key)));
                }
                let Some(variant) = kind_variant(col.kind) else {
                    return Err(bad(format!("invalid column {} in setting {}", col.key, field.key)));
                };
                let def_val = (!col.default.is_null()).then(|| col.default.clone());
                let opts_val = (!col.options.is_empty()).then(|| col.options.clone());
                let def_str = def_val.as_ref().map(Value::to_string);
                let opts_str = opts_val.as_ref().map(|opts| serde_json::to_string(opts).unwrap_or_default());
                col_tokens.push(format!(
                    "({:?}, ::fuyu_plugin::api::SettingKind::{variant}, {def_str:?}, {opts_str:?})",
                    col.key
                ));
                parsed_cols.push(ParsedColumn {
                    key: col.key.as_str(),
                    kind: col.kind,
                    default: def_val,
                    options: opts_val,
                });
            }
            let sample = if field.default.is_null() { Value::Array(Vec::new()) } else { field.default.clone() };
            read_records_checked(&field.key, &sample, &details.id_key, &details.unique_by, &parsed_cols)?;
            output.push_str(&format!(
                "pub const {name}: ::fuyu_plugin::SettingKey<Vec<::std::collections::BTreeMap<String, ::fuyu_plugin::api::Json>>> = ::fuyu_plugin::SettingKey::records({:?}, {default:?}, {:?}, {:?}, &[{}]);\n",
                field.key,
                details.id_key,
                details.unique_by,
                col_tokens.join(", ")
            ));
        } else {
            let kind = value_type(&field)?;
            check_plain_default(&field, kind)?;
            output.push_str(&format!(
                "pub const {name}: ::fuyu_plugin::SettingKey<{kind}> = ::fuyu_plugin::SettingKey::new({:?}, {default:?});\n",
                field.key
            ));
        }
    }
    Ok(output)
}
