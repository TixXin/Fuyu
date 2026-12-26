use std::marker::PhantomData;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Env, Failure};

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
        .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, format!("invalid setting {key}")))
}

impl Env {
    /// 缺键返回 Ok(None)。值写错返回错误。数字和数字字符串可以互读。
    pub fn try_setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, Failure> {
        self.settings.get(key).map(|value| read(key, value)).transpose()
    }
}

/// 指定了类型和清单默认值的设置键。
pub struct SettingKey<T> {
    key: &'static str,
    default: Option<&'static str>,
    kind: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> SettingKey<T> {
    pub const fn new(key: &'static str, default: Option<&'static str>) -> Self {
        Self { key, default, kind: PhantomData }
    }

    /// 只有缺键时才回退到清单默认值。两者都没有时返回 not-found。
    pub fn read(&self, env: &Env) -> Result<T, Failure> {
        if let Some(value) = env.try_setting(self.key)? {
            return Ok(value);
        }
        let default = self.default.ok_or_else(|| Failure::new(Failure::NOT_FOUND, self.key))?;
        let value = serde_json::from_str(default).map_err(|_| Failure::new(Failure::BAD_PARAMS, self.key))?;
        read(self.key, &value)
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

/// 在 build.rs 中把 Cargo.toml 的设置生成一组 SettingKey 常量。只在构建机上读 TOML。
#[cfg(not(target_family = "wasm"))]
pub fn generate_settings(cargo: &str) -> Result<String, Failure> {
    use std::collections::BTreeSet;

    let bad = |reason: String| Failure::new(Failure::BAD_PARAMS, reason);
    let doc: toml::Table = toml::from_str(cargo).map_err(|e| bad(e.to_string()))?;
    let fuyu = doc.get("package").and_then(|v| v.get("metadata")).and_then(|v| v.get("fuyu"))
        .ok_or_else(|| bad("missing package.metadata.fuyu".into()))?;
    let Some(settings) = fuyu.get("settings") else { return Ok(String::new()) };
    let settings: Vec<fuyu_api::Setting> = settings.clone().try_into().map_err(|e: toml::de::Error| bad(e.to_string()))?;
    let mut names = BTreeSet::new();
    let mut output = String::new();
    for field in settings {
        let mut name = String::new();
        for ch in field.key.chars() {
            if ch.is_ascii_uppercase() && !name.is_empty() {
                name.push('_');
            }
            name.push(if ch.is_ascii_alphanumeric() { ch.to_ascii_uppercase() } else { '_' });
        }
        if name.is_empty() || name == "_" || name.starts_with(|c: char| c.is_ascii_digit()) || !names.insert(name.clone()) {
            return Err(bad(format!("invalid or duplicate setting key {}", field.key)));
        }
        let kind = value_type(&field)?;
        let default = (!field.default.is_null()).then(|| field.default.to_string());
        output.push_str(&format!(
            "pub const {name}: ::fuyu_plugin::SettingKey<{kind}> = ::fuyu_plugin::SettingKey::new({:?}, {default:?});\n",
            field.key
        ));
    }
    Ok(output)
}
