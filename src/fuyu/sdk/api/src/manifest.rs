use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Point, SettingsBlock, SettingsGroup};

/// 中英两份的字。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Words {
    pub zh: String,
    pub en: String,
}

impl Words {
    pub const fn new(zh: String, en: String) -> Self {
        Self { zh, en }
    }
}

impl Words {
    pub fn get(&self, locale: &str) -> &str {
        if locale.starts_with("zh") { &self.zh } else { &self.en }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PointEntry {
    pub kind: Point,
    pub id: String,
    pub title: Words,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// 能换掉谁的哪一项，例如 `@fuyu/todos/todos`。装上不自动换。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    /// 页的默认高度，以及随接入点不同的其他键。组件（`widget/v2`）认两个：`sizes` 是支持的大小
    /// （`s`、`m`、`l`、`w`，不写是全部），`settings = true` 表示它有设置。再加 `card_settings = true`，
    /// 「组件设置」打开只管这一张卡的小窗，画的是 `Point::Settings`、id 为组件 id、带实例号的那一块，
    /// `env.frame().widget` 是这张卡的配置和版本。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl PointEntry {
    pub fn new(kind: Point, id: String, title: Words) -> Self {
        Self { kind, id, title, icon: None, replaces: None, extra: Default::default() }
    }
}

crate::setters!(PointEntry {
    with_icon => icon: Option<String>,
    with_replaces => replaces: Option<String>,
    with_extra => extra: BTreeMap<String, Value>,
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Command {
    pub id: String,
    pub title: Words,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// macOS 上代替 `key` 当默认快捷键，别的系统不看它。用户自己设过的键仍然优先。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac_key: Option<String>,
    #[serde(default)]
    pub opens_island: bool,
    #[serde(default)]
    pub takes_selection: bool,
    /// 快捷键只在这些程序在前台时生效；写程序名（`Code`、`code.exe`、`Safari.app`），比较时忽略大小写和后缀。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_in: Vec<String>,
    /// 出现在托盘菜单里。全部插件加起来最多 8 条。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_tray: bool,
    /// 能接的 `fuyu://` 链接，写 `fuyu://` 后面、`?` 前面那一段（例如 `"action/import"`），比较时忽略大小写和末尾 `/`；不可信，只能展示给用户确认。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opens_links: Vec<String>,
    /// 能接的文件名后缀，每项以 `.` 开头（例如 `".fuyuaction"`），比较时忽略大小写；主程序保留插件包后缀；不可信，只能展示给用户确认。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opens_files: Vec<String>,
    /// 接受的投递类型。空列表只接原来的命令输入。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepts: Vec<String>,
    /// 搜索没有结果时可以列出这条命令。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fallback: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Command {
    pub fn new(id: String, title: Words) -> Self {
        Self {
            id,
            title,
            icon: None,
            key: None,
            mac_key: None,
            opens_island: Default::default(),
            takes_selection: Default::default(),
            only_in: Default::default(),
            in_tray: Default::default(),
            opens_links: Default::default(),
            opens_files: Default::default(),
            accepts: Vec::new(),
            fallback: false,
            extra: Default::default(),
        }
    }
}

crate::setters!(Command {
    with_icon => icon: Option<String>,
    with_key => key: Option<String>,
    with_mac_key => mac_key: Option<String>,
    with_opens_island => opens_island: bool,
    with_takes_selection => takes_selection: bool,
    with_only_in => only_in: Vec<String>,
    with_in_tray => in_tray: bool,
    with_opens_links => opens_links: Vec<String>,
    with_opens_files => opens_files: Vec<String>,
    with_accepts => accepts: Vec<String>,
    with_fallback => fallback: bool,
    with_extra => extra: BTreeMap<String, Value>,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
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
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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
    /// `page`、`section`、`show_if`（见 [`Setting::show_if`]）、`since`、`restart`、`sync` 等。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Setting {
    pub fn new(key: String, kind: SettingKind, title: Words) -> Self {
        Self {
            key,
            kind,
            title,
            default: Default::default(),
            help: None,
            options: Default::default(),
            min: None,
            max: None,
            systems: Default::default(),
            extra: Default::default(),
        }
    }
}

crate::setters!(Setting {
    with_default => default: Value,
    with_help => help: Option<Words>,
    with_options => options: Vec<Value>,
    with_min => min: Option<f64>,
    with_max => max: Option<f64>,
    with_systems => systems: Vec<String>,
    with_extra => extra: BTreeMap<String, Value>,
});

/// 插件用哪种宿主。旧清单没写时按 Rust 插件读取。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginRuntime {
    #[default]
    Rust,
    Node,
}

impl PluginRuntime {
    /// 清单和市场签名里的写法。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Node => "node",
        }
    }
}

impl<'de> Deserialize<'de> for PluginRuntime {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value.as_str() {
            Some("rust") => Ok(Self::Rust),
            Some("node") => Ok(Self::Node),
            _ => Err(serde::de::Error::custom(format!(
                "不认识的插件类型 / unknown runtime {value}, expected \"rust\" or \"node\""
            ))),
        }
    }
}

/// 插件没起来，浮屿也要知道的事。打包后是包里的 `plugin.toml`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Manifest {
    pub id: String,
    #[serde(default)]
    pub runtime: PluginRuntime,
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
    #[serde(default = "Manifest::default_memory_mb")]
    pub memory_mb: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<PointEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Command>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Setting>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings_groups: Vec<SettingsGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings_blocks: Vec<SettingsBlock>,
    /// `screenshots`、`min_fuyu`、`start_if`、`listens`、`cache`、`files`、`themes`、`part_of`、`parts`、
    /// `requires`、`better_with` 等。
    ///
    /// `start_if` 写插件要配合的软件放在哪，一个或几个，有一个在就启动插件，都没有就先不启动，
    /// 装上以后一分钟内会自己启动。能写 `~/.tea`、`{config}/tea`、环境变量 `$TEA_HOME` 或
    /// `$TEA_HOME/in`，还有 `setting:键名`：用户在这个设置项里填了东西就算有。
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Manifest {
    pub fn new(id: String, version: String, license: String, title: Words, summary: Words, icon: String) -> Self {
        Self {
            id,
            version,
            license,
            title,
            summary,
            icon,
            runtime: Default::default(),
            repository: Default::default(),
            categories: Default::default(),
            keywords: Default::default(),
            systems: Default::default(),
            provides: Default::default(),
            uses: Default::default(),
            memory_mb: Manifest::default_memory_mb(),
            points: Default::default(),
            commands: Default::default(),
            settings: Default::default(),
            settings_groups: Vec::new(),
            settings_blocks: Vec::new(),
            extra: Default::default(),
        }
    }
}

crate::setters!(Manifest {
    with_runtime => runtime: PluginRuntime,
    with_repository => repository: String,
    with_categories => categories: Vec<String>,
    with_keywords => keywords: Vec<String>,
    with_systems => systems: Vec<String>,
    with_provides => provides: Vec<String>,
    with_uses => uses: Vec<String>,
    with_memory_mb => memory_mb: u32,
    with_points => points: Vec<PointEntry>,
    with_commands => commands: Vec<Command>,
    with_settings => settings: Vec<Setting>,
    with_settings_groups => settings_groups: Vec<SettingsGroup>,
    with_settings_blocks => settings_blocks: Vec<SettingsBlock>,
    with_extra => extra: BTreeMap<String, Value>,
});

impl Manifest {
    /// 打包和安装共用的命令检查。
    pub fn delivery_problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        if self.commands.iter().map(|c| c.opens_files.len()).sum::<usize>() > 8 {
            found.push("opens_files 合计最多 8 项 / at most 8 file suffixes".to_owned());
        }
        if self.commands.iter().filter(|c| c.fallback).count() > 2 {
            found.push("fallback 最多 2 条 / at most 2 fallback commands".to_owned());
        }
        for command in &self.commands {
            for kind in &command.accepts {
                if !matches!(kind.as_str(), "text" | "files" | "image" | "url") {
                    found.push(format!("命令 {} 的 accepts 类型不认识 / unknown input kind {kind:?}", command.id));
                }
            }
        }
        found
    }

    pub const fn default_memory_mb() -> u32 {
        64
    }

    /// 每个设置项的默认值。
    pub fn defaults(&self) -> BTreeMap<String, Value> {
        self.settings.iter()
            .filter(|setting| setting.kind != SettingKind::Password)
            .map(|setting| (setting.key.clone(), setting.default.clone()))
            .collect()
    }

    /// 随浮屿发的插件在 `[package.metadata.fuyu]` 里写 `off_at_first = true`：装上时是关着的，用户在设置里打开。
    pub fn off_at_first(&self) -> bool {
        self.extra.get("off_at_first").and_then(Value::as_bool).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_an_absent_runtime_defaults_to_rust() {
        let mut old = json!({
            "id": "@a/b", "version": "1.0.0", "license": "MIT", "icon": "i",
            "title": { "zh": "甲", "en": "A" }, "summary": { "zh": "乙", "en": "B" }
        });
        let read = serde_json::from_value::<Manifest>;
        assert_eq!(read(old.clone()).unwrap().runtime, PluginRuntime::Rust);
        for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
            old["runtime"] = json!(runtime.as_str());
            let parsed = read(old.clone()).unwrap();
            assert_eq!(parsed.runtime, runtime);
            assert!(!parsed.extra.contains_key("runtime"));
            assert_eq!(serde_json::to_value(parsed).unwrap()["runtime"], runtime.as_str());
        }
        for bad in [json!("Node"), json!(""), json!(null), json!(true), json!({"rust": null})] {
            old["runtime"] = bad;
            let why = read(old.clone()).unwrap_err().to_string();
            assert!(why.contains("runtime") && why.contains("rust") && why.contains("node"));
        }
    }

    #[test]
    fn delivery_limits_are_per_plugin() {
        let mut manifest: Manifest = serde_json::from_value(json!({
            "id": "@a/b", "version": "1.0.0", "license": "MIT", "icon": "i",
            "title": { "zh": "甲", "en": "A" }, "summary": { "zh": "乙", "en": "B" }
        })).unwrap();
        let command: Command = serde_json::from_value(json!({
            "id": "a", "title": { "zh": "甲", "en": "A" }, "accepts": ["text", "files"],
            "fallback": true, "opens_files": [".a", ".b", ".c", ".d"]
        })).unwrap();
        manifest.commands = vec![command.clone(), command.clone()];
        assert!(manifest.delivery_problems().is_empty());
        manifest.commands.push(command);
        manifest.commands[2].accepts.push("wrong".into());
        let errors = manifest.delivery_problems();
        for field in ["accepts", "fallback", "opens_files"] {
            assert!(errors.iter().any(|line| line.contains(field)));
        }
    }

    #[test]
    fn command_opens_fields_are_optional_and_omitted_when_empty() {
        let old = json!({
            "id": "open",
            "title": { "zh": "开", "en": "Open" }
        });
        let parsed: Command = serde_json::from_value(old).unwrap();
        assert!(parsed.opens_links.is_empty());
        assert!(parsed.opens_files.is_empty());
        let written = serde_json::to_value(&parsed).unwrap();
        assert!(written.get("opens_links").is_none());
        assert!(written.get("opens_files").is_none());

        let with = json!({
            "id": "import",
            "title": { "zh": "导", "en": "Import" },
            "opens_island": true,
            "opens_links": ["action/import"],
            "opens_files": [".fuyuaction", ".fuyu-action.json"]
        });
        let parsed: Command = serde_json::from_value(with).unwrap();
        assert_eq!(parsed.opens_links, ["action/import"]);
        assert_eq!(parsed.opens_files, [".fuyuaction", ".fuyu-action.json"]);
        let written = serde_json::to_value(&parsed).unwrap();
        assert_eq!(written["opens_links"], json!(["action/import"]));
        assert_eq!(written["opens_files"], json!([".fuyuaction", ".fuyu-action.json"]));
    }
}
