use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Setting, SettingKind, ShowIf, Words, show_if};

/// 插件详情里的分组，不创建新的导航页。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsGroup {
    pub id: String,
    pub title: Words,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Action,
    Note,
    Status,
    Preview,
    View,
}

/// 不保存值的行。预览和自绘复用本插件的 settings.page/v2。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsBlock {
    pub id: String,
    pub kind: BlockKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Words>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<Words>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub section: String,
    #[serde(default)]
    pub order: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tone: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Words>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy_text: Option<Words>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub result_from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub view_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watch: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Words>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl SettingsBlock {
    pub fn show_if(&self) -> Result<Vec<ShowIf>, String> {
        show_if::all(self.extra.get("show_if"))
    }
}

/// 从 Setting.extra 读。旧包和自己加的键仍按原样写回。
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SettingDetails {
    pub section: String,
    pub page: String,
    pub order: i32,
    pub primary: bool,
    pub keywords: Vec<String>,
    pub hidden: bool,
    pub restart: String,
    pub since: String,
    pub sync: String,
    pub disabled_reason: Option<Words>,
    pub unit: Option<Words>,
    pub placeholder: Option<Words>,
    pub step: Option<f64>,
    pub options_from: String,
    pub depends_on: Vec<String>,
    pub searchable: bool,
    pub lines: Option<usize>,
    pub max_length: Option<usize>,
    pub validate: String,
    pub allow_auto: bool,
    pub timezone: String,
    pub command: String,
    pub scope: String,
    pub item_fields: Vec<Setting>,
    pub id_key: String,
    pub sortable: Option<bool>,
    pub unique_by: String,
    pub min_items: usize,
    pub secret_id: String,
    pub extensions: Vec<String>,
    pub multiple: bool,
    pub must_exist: bool,
    pub mode: String,
}

impl Setting {
    /// 解析可选字段。报错带字段名，方便把清单问题定位到具体的一行。
    pub fn details(&self) -> Result<SettingDetails, String> {
        let mut fields: serde_json::Map<String, Value> = self.extra.clone().into_iter().collect();
        if let Some(restart) = fields.get("restart").and_then(Value::as_bool) {
            fields.insert("restart".into(), Value::from(if restart { "plugin" } else { "none" }));
        }
        let mut details = serde_json::from_value::<SettingDetails>(Value::Object(fields)).map_err(|error| {
            for (name, value) in &self.extra {
                if name == "restart" && value.is_boolean() { continue; }
                let one = Value::Object([(name.clone(), value.clone())].into_iter().collect());
                if let Err(why) = serde_json::from_value::<SettingDetails>(one) {
                    return format!("{name}: {why}");
                }
            }
            error.to_string()
        })?;
        if !self.extra.contains_key("sync") {
            details.sync = match self.kind {
                SettingKind::Password | SettingKind::File | SettingKind::Folder => "local",
                _ => "yes",
            }.into();
        }
        Ok(details)
    }

    pub fn secret_id(&self) -> Option<&str> {
        if self.kind != SettingKind::Password {
            return None;
        }
        self.extra.get("secret_id")?.as_str().filter(|name| {
            name.len() <= 64 && name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        })
    }
}

/// options_from 选择查询，values 只含 depends_on 指名的普通设置。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsQuery {
    pub key: String,
    pub options_from: String,
    pub values: BTreeMap<String, Value>,
    /// 用户在可搜索的下拉里打的字，去掉了首尾空白，最多 200 个字符。平时是空串。
    /// 不空时答复只需要列匹配的项，它们会并进现有候选。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub query: String,
}

/// 动态候选与清单里的 options 同形，没收到时不改已有选择。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsOptions {
    pub key: String,
    pub items: Vec<Value>,
}
