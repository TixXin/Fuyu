use std::collections::BTreeSet;

use serde_json::Value;

use crate::{Setting, SettingDetails, SettingKind as Kind, ShowIf};

pub(crate) fn scalar(value: &Value) -> bool {
    value.is_string() || value.is_boolean() || value.as_f64().is_some_and(f64::is_finite)
}

pub(crate) fn offered(options: &[Value], value: &Value) -> bool {
    let test = ShowIf { key: String::new(), is: vec![value.clone()] };
    options.iter().any(|item| test.holds(item.get("value").unwrap_or(item)))
}

fn date(text: &str) -> bool {
    if text.is_empty() { return true; }
    let mut parts = text.split('-').filter_map(|s| s.parse::<u32>().ok());
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else { return false };
    let last = match month {
        2 if year.is_multiple_of(400) || (year.is_multiple_of(4) && !year.is_multiple_of(100)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    year > 0 && (1..=last).contains(&day) && format!("{year:04}-{month:02}-{day:02}") == text
}

fn time(text: &str) -> bool {
    text.is_empty() || text.split_once(':').is_some_and(|(h, m)| {
        h.len() == 2 && m.len() == 2 && text.bytes().all(|c| c.is_ascii_digit() || c == b':')
            && h.parse::<u8>().is_ok_and(|hour| hour < 24) && m.parse::<u8>().is_ok_and(|minute| minute < 60)
    })
}

impl SettingDetails {
    pub fn accepts_path(&self, path: &str) -> bool {
        !path.contains('\0') && (self.extensions.is_empty() || self.extensions.iter().any(|ext| {
            path.to_ascii_lowercase().ends_with(&format!(".{}", ext.trim_start_matches('.').to_ascii_lowercase()))
        }))
    }

    fn accepts_text(&self, text: &str) -> bool {
        if self.max_length.is_some_and(|limit| text.chars().count() > limit) { return false; }
        match self.validate.as_str() {
            "" => true,
            "non-empty" => !text.trim().is_empty(),
            "url" => text.split_once("://").is_some_and(|(scheme, host)| {
                matches!(scheme, "http" | "https") && !host.is_empty() && !host.starts_with('/') && !host.contains(char::is_whitespace)
            }),
            "email" => text.split_once('@').is_some_and(|(name, domain)| {
                !name.is_empty() && !domain.is_empty() && !domain.contains('@') && !text.contains(char::is_whitespace)
            }),
            _ => false,
        }
    }

    fn records(&self, rows: &[Value]) -> bool {
        let mut ids = BTreeSet::new();
        let mut unique = BTreeSet::new();
        for row in rows {
            let Some(id) = row.get(&self.id_key).and_then(Value::as_str) else { return false };
            if id.trim().is_empty() || !ids.insert(id) { return false; }
            if !self.unique_by.is_empty() {
                let Some(value) = row.get(&self.unique_by) else { return false };
                if !scalar(value) || !unique.insert(value.to_string()) { return false; }
            }
            if !self.item_fields.iter().all(|field| {
                field.kind != Kind::Password && field.kind != Kind::List
                    && field.accepts(row.get(&field.key).unwrap_or(&field.default))
            }) {
                return false;
            }
        }
        true
    }
}

impl Setting {
    /// 普通设置允许存的值。动态候选可能来得比已存值晚，选择时还要核对本次候选。
    pub fn accepts(&self, value: &Value) -> bool {
        let Ok(d) = self.details() else { return false };
        let choice = |v: &Value| scalar(v) && (!d.options_from.is_empty() || offered(&self.options, v));
        let string = value.as_str();
        match self.kind {
            Kind::Password | Kind::Unknown => false,
            Kind::Toggle => value.is_boolean(),
            Kind::Number | Kind::Slider => value.as_f64().is_some_and(|v| {
                v.is_finite() && self.min.is_none_or(|min| v >= min) && self.max.is_none_or(|max| v <= max)
            }),
            Kind::Choice | Kind::Select => choice(value),
            Kind::Multi => value.as_array().is_some_and(|items| items.iter().all(choice)),
            Kind::Weekday => value.as_array().is_some_and(|items| {
                items.iter().all(|day| day.as_u64().is_some_and(|day| (1..=7).contains(&day)))
            }),
            Kind::List => value.as_array().is_some_and(|items| {
                items.len() >= d.min_items && items.len() <= self.max.unwrap_or(100.0) as usize
                    && if d.item_fields.is_empty() {
                        items.iter().all(|v| v.as_str().is_some_and(|s| d.accepts_text(s)))
                    } else {
                        d.records(items)
                    }
            }),
            Kind::File | Kind::Folder if d.multiple => value.as_array().is_some_and(|items| {
                items.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty() && d.accepts_path(s)))
            }),
            Kind::File | Kind::Folder => string.is_some_and(|s| s.is_empty() || d.accepts_path(s)),
            Kind::Color => string.is_some_and(|s| {
                let hex = s.strip_prefix('#').unwrap_or(s);
                (s.is_empty() && (d.allow_auto || self.default.as_str() == Some("")))
                    || (hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()))
            }),
            Kind::Date => string.is_some_and(date),
            Kind::Time => string.is_some_and(time),
            Kind::Hotkey | Kind::Text | Kind::Multiline => string.is_some_and(|s| d.accepts_text(s)),
        }
    }

    /// 候选的显示名可以相同，写回值对应的控件编号必须唯一。
    pub fn check_options(items: &[Value]) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for (i, item) in items.iter().enumerate() {
            let value = item.get("value").unwrap_or(item);
            if !scalar(value) { return Err(format!("options[{i}].value 需要标量 / expected a scalar")); }
            let id = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            if !ids.insert(id) { return Err(format!("options[{i}].value 重复 / duplicate choice")); }
            if item.is_object() {
                for key in ["zh", "en"] {
                    if item.get(key).and_then(Value::as_str).is_none_or(|s| s.trim().is_empty()) {
                        return Err(format!("options[{i}].{key} 缺翻译 / missing translation"));
                    }
                }
                if let Some(preview) = item.get("preview")
                    && !preview.as_str().is_some_and(|path| {
                        path.starts_with("assets/") && !path.contains(['\\', ':'])
                            && path.split('/').all(|s| !matches!(s, "" | "." | ".."))
                    })
                {
                    return Err(format!("options[{i}].preview 需要包内图片 / expected a path under assets/"));
                }
            }
        }
        Ok(())
    }
}
