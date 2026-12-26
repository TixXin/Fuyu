use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::base::{Action, Opt, Tone, is_default};

/// 表单里一行右边放什么。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Control {
    Toggle(bool),
    Number { value: f64, min: f64, max: f64, step: f64 },
    Slider { value: f64, min: f64, max: f64, step: f64, #[serde(default, skip_serializing_if = "String::is_empty")] bind: String },
    /// 几个选项摊开，单选。
    Choice { options: Vec<Opt>, value: String },
    /// 摊开多选。
    Multi { options: Vec<Opt>, values: Vec<String> },
    Select { options: Vec<Opt>, value: String },
    Text { value: String, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String },
    /// 能增删、能排序的小列表。
    List { items: Vec<String>, max: u32, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String },
    /// 只读的状态。
    Status { text: String, #[serde(default, skip_serializing_if = "is_default")] tone: Tone },
    Button { label: String },
    /// 多行文字，改了交回字符串。最多长到 `lines` 行，0 是 2 行。
    Long { value: String, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String, #[serde(default, skip_serializing_if = "is_default")] lines: u32 },
    /// 录一个快捷键。交回的写法和 `hotkey/v1` 一样，例如 `Ctrl+Alt+T`；空字符串是没设。
    /// 插件发现它被占了就把原因写进 `trouble`。
    Shortcut { value: String, #[serde(default, skip_serializing_if = "String::is_empty")] trouble: String },
    /// 密码、令牌。不收现在的值，只说填没填过；按回车才交，交回字符串。
    Secret { #[serde(default, skip_serializing_if = "is_default")] kept: bool, #[serde(default, skip_serializing_if = "String::is_empty")] placeholder: String },
    /// 时间 `09:30`。
    Time { value: String },
    /// 日期 `2026-12-24`，点开是月历。空字符串是没设。
    Date { value: String },
    /// 颜色 `#rrggbb`。空字符串是没设。
    Color { value: String },
    /// 文件或文件夹。用户在系统的选择框里挑或拖进来，交回完整路径；空字符串是清掉了。
    Path { value: String, #[serde(default, skip_serializing_if = "is_default")] folder: bool },
    /// 能拖着排的一串开关。交回开着的那几个的 id，按现在的先后；`least` 是至少开几个。
    Switches { options: Vec<Opt>, on: Vec<String>, #[serde(default, skip_serializing_if = "is_default")] least: u32 },
    /// 星期几，1 是周一、7 是周日。交回数字数组。
    Weekdays { values: Vec<u8> },
}

/// 表单里的一行。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
pub struct Section {
    #[serde(default, skip_serializing_if = "is_default")]
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hint: String,
    pub rows: Vec<Field>,
}

/// 设置和表单。改了哪一行，事件里的 `row` 是行的 `key`，`value` 是新值：
/// 开关是布尔，数字和滑条是数字，单选和文字是字符串，多选、小列表和一串开关是字符串数组，星期是数字数组，按钮是 `null`。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub sections: Vec<Section>,
    pub on: Action,
    /// 开始和结束录快捷键时交回：`row` 是那一行，`value` 是 `true` 或 `false`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub listening: Action,
}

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
