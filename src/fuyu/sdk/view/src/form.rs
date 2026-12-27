use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::base::{Action, Opt, Tone, is_default};

/// 表单控件交回的值。按钮交回 Null。
#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub enum FormValue<T> {
    Missing,
    Null,
    Value(T),
}

/// 表单交回的一行。列表里的表单同时带上外层行号。
#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct FormEvent<'a, T> {
    pub key: &'a str,
    pub row: Option<&'a str>,
    pub value: FormValue<T>,
}

impl<'a, T: serde::de::DeserializeOwned> FormEvent<'a, T> {
    pub fn new(key: &'a str, value: FormValue<T>) -> Self {
        Self { key, row: None, value }
    }

    pub fn read(row: &'a str, in_list: bool, value: Option<&'a Value>) -> Result<Self, serde_json::Error> {
        let (key, outer, raw) = if in_list {
            let field = value.and_then(|v| v.get("field")).and_then(Value::as_str)
                .ok_or_else(|| <serde_json::Error as serde::de::Error>::custom("missing form field"))?;
            (field, Some(row), value.and_then(|v| v.get("value")))
        } else {
            (row, None, value)
        };
        let value = match raw {
            None => FormValue::Missing,
            Some(Value::Null) => FormValue::Null,
            Some(v) => FormValue::Value(serde_json::from_value(v.clone())?),
        };
        Ok(Self { key, row: outer, value })
    }
}

/// 表单里一行右边放什么。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Control {
    Toggle(bool),
    #[non_exhaustive]
    Number { value: f64, min: f64, max: f64, step: f64 },
    #[non_exhaustive]
    Slider { value: f64, min: f64, max: f64, step: f64, #[serde(default, skip_serializing_if = "String::is_empty")] bind: String },
    /// 几个选项摊开，单选。
    #[non_exhaustive]
    Choice { options: Vec<Opt>, value: String },
    /// 摊开多选。
    #[non_exhaustive]
    Multi { options: Vec<Opt>, values: Vec<String> },
    #[non_exhaustive]
    Select { options: Vec<Opt>, value: String },
    #[non_exhaustive]
    Text { value: String, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String },
    /// 能增删、能排序的小列表。
    #[non_exhaustive]
    List { items: Vec<String>, max: u32, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String },
    /// 只读的状态。
    #[non_exhaustive]
    Status { text: String, #[serde(default, skip_serializing_if = "is_default")] tone: Tone },
    #[non_exhaustive]
    Button { label: String },
    /// 多行文字，改了交回字符串。最多长到 `lines` 行，0 是 2 行。
    #[non_exhaustive]
    Long { value: String, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String, #[serde(default, skip_serializing_if = "is_default")] lines: u32 },
    /// 录一个快捷键。交回的写法和 `hotkey/v1` 一样，例如 `Ctrl+Alt+T`；空字符串是没设。
    /// 插件发现它被占了就把原因写进 `trouble`。
    #[non_exhaustive]
    Shortcut { value: String, #[serde(default, skip_serializing_if = "String::is_empty")] trouble: String },
    /// 密码、令牌。不收现在的值，只说填没填过；按回车才交，交回字符串。
    #[non_exhaustive]
    Secret { #[serde(default, skip_serializing_if = "is_default")] kept: bool, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String },
    /// 时间 `09:30`。
    #[non_exhaustive]
    Time { value: String },
    /// 日期 `2026-12-24`，点开是月历。空字符串是没设。
    #[non_exhaustive]
    Date { value: String },
    /// 颜色 `#rrggbb`。空字符串是没设。
    #[non_exhaustive]
    Color { value: String },
    /// 文件或文件夹。用户在系统的选择框里挑或拖进来，交回完整路径；空字符串是清掉了。
    #[non_exhaustive]
    Path { value: String, #[serde(default, skip_serializing_if = "is_default")] folder: bool },
    /// 能拖着排的一串开关。交回开着的那几个的 id，按现在的先后；`least` 是至少开几个。
    #[non_exhaustive]
    Switches { options: Vec<Opt>, on: Vec<String>, #[serde(default, skip_serializing_if = "is_default")] least: u32 },
    /// 星期几，1 是周一、7 是周日。交回数字数组。
    #[non_exhaustive]
    Weekdays { values: Vec<u8> },
    #[serde(untagged)]
    Unknown(Value),
}

impl Control {
    pub fn number(value: f64, min: f64, max: f64, step: f64) -> Self {
        Self::Number { value, min, max, step }
    }

    pub fn slider(value: f64, min: f64, max: f64, step: f64, bind: String) -> Self {
        Self::Slider { value, min, max, step, bind }
    }

    pub fn choice(options: Vec<Opt>, value: String) -> Self {
        Self::Choice { options, value }
    }

    pub fn multi(options: Vec<Opt>, values: Vec<String>) -> Self {
        Self::Multi { options, values }
    }

    pub fn select(options: Vec<Opt>, value: String) -> Self {
        Self::Select { options, value }
    }

    pub fn text(value: String, placeholder: String) -> Self {
        Self::Text { value, placeholder }
    }

    pub fn list(items: Vec<String>, max: u32, placeholder: String) -> Self {
        Self::List { items, max, placeholder }
    }

    pub fn status(text: String, tone: Tone) -> Self {
        Self::Status { text, tone }
    }

    pub fn button(label: String) -> Self {
        Self::Button { label }
    }

    pub fn long(value: String, placeholder: String, lines: u32) -> Self {
        Self::Long { value, placeholder, lines }
    }

    pub fn shortcut(value: String, trouble: String) -> Self {
        Self::Shortcut { value, trouble }
    }

    pub fn secret(kept: bool, placeholder: String) -> Self {
        Self::Secret { kept, placeholder }
    }

    pub fn time(value: String) -> Self {
        Self::Time { value }
    }

    pub fn date(value: String) -> Self {
        Self::Date { value }
    }

    pub fn color(value: String) -> Self {
        Self::Color { value }
    }

    pub fn path(value: String, folder: bool) -> Self {
        Self::Path { value, folder }
    }

    pub fn switches(options: Vec<Opt>, on: Vec<String>, least: u32) -> Self {
        Self::Switches { options, on, least }
    }

    pub fn weekdays(values: Vec<u8>) -> Self {
        Self::Weekdays { values }
    }
}

/// 表单里的一行。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Field {
    pub key: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub help: String,
    pub control: Control,
    /// 填了就是灰着的，写为什么。
    #[serde(default, skip_serializing_if = "is_default")]
    pub disabled: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub new: bool,
    /// 默认值，形状和改它时事件里的 `value` 一样。填了才画得出「改过」的标记和「恢复默认」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
}

crate::setters!(Field { with_help => help: String, with_disabled => disabled: String });

impl Field {
    pub fn new(key: impl Into<String>, title: impl Into<String>, control: Control) -> Self {
        Self { key: key.into(), title: title.into(), help: String::new(), control, disabled: String::new(), new: false, default: None }
    }

    pub fn with_default(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Section {
    #[serde(default, skip_serializing_if = "is_default")]
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hint: String,
    pub rows: Vec<Field>,
}

impl Section {
    pub fn new(rows: Vec<Field>) -> Self {
        Self { rows, ..Self::default() }
    }
}

crate::setters!(Section { with_title => title: String, with_hint => hint: String });

/// 设置和表单。改了哪一行，事件里的 `row` 是行的 `key`，`value` 是新值：
/// 开关是布尔，数字和滑条是数字，单选和文字是字符串，多选、小列表和一串开关是字符串数组，星期是数字数组，按钮是 `null`。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Form {
    pub sections: Vec<Section>,
    pub on: Action,
    /// 开始和结束录快捷键时交回：`row` 是那一行，`value` 是 `true` 或 `false`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub listening: Action,
}

impl Form {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Form { with_sections => sections: Vec<Section> });

pub fn form(sections: impl IntoIterator<Item = Section>) -> Form {
    Form { sections: sections.into_iter().collect(), on: Action::default(), listening: Action::default() }
}

impl Form {
    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }

    pub fn listening<T: Serialize>(mut self, act: T) -> Self {
        self.listening = Action::of(&act);
        self
    }
}
