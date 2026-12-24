use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::surface::Point;

/// 中英两份的字。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Words {
    pub zh: String,
    pub en: String,
}

impl Words {
    pub fn get(&self, locale: &str) -> &str {
        if locale.starts_with("zh") { &self.zh } else { &self.en }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointEntry {
    pub kind: Point,
    pub id: String,
    pub title: Words,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// 能换掉谁的哪一项，例如 `@fuyu/todos/todos`。装上不自动换。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    /// 页的默认高度，以及随接入点不同的其他键。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub id: String,
    pub title: Words,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default)]
    pub opens_island: bool,
    #[serde(default)]
    pub takes_selection: bool,
    /// 快捷键只在这些程序在前台时生效；写程序名（`Code`、`code.exe`、`Safari.app`），比较时忽略大小写和后缀。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_in: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingKind {
    Toggle,
    Number,
    Slider,
    Choice,
    Multi,
    Select,
    Text,
    Multiline,
    Password,
    Color,
    File,
    Folder,
    Hotkey,
    Time,
    Weekday,
    Date,
    List,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    pub kind: SettingKind,
    pub title: Words,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub default: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<Words>,
    /// 每项是数字，或带 `value`、`zh`、`en` 的表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub systems: Vec<String>,
    /// `page`、`section`、`show_if`、`disabled_if`、`since`、`restart`、`sync` 等。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// 插件没起来，浮屿也要知道的事。打包后是包里的 `plugin.toml`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub license: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub repository: String,
    pub title: Words,
    pub summary: Words,
    pub icon: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub systems: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provides: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
    /// 除了 `http`、`https`、`mailto`，还要用 `shell-integration/v1` 打开哪些协议，小写、不带冒号。
    /// 没写在这里的协议主程序不放行。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_schemes: Vec<String>,
    /// `net/v1` 能连的域名，例如 `api.github.com`。`*.example.com` 连同子域名一起，单独一个 `*` 是任何公网域名。
    /// 没写在这里的主程序不放行。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// 要连本机或内网的地址时写 `true`。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_network: bool,
    /// 自己数据文件夹以外要读写的文件夹。`~/` 是用户的家目录，`{config}/` 是系统放程序配置的地方。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
    /// 别的程序的 SQLite 文件，只读打开。写法同 `folders`。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub databases: Vec<String>,
    #[serde(default = "Manifest::default_memory_mb")]
    pub memory_mb: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<PointEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Command>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Setting>,
    /// `screenshots`、`min_fuyu`、`start_if`、`listens`、`cache`、`files`、`themes` 等。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Manifest {
    pub const fn default_memory_mb() -> u32 {
        64
    }

    /// 每个设置项的默认值。
    pub fn defaults(&self) -> BTreeMap<String, Value> {
        self.settings.iter().map(|setting| (setting.key.clone(), setting.default.clone())).collect()
    }
}
