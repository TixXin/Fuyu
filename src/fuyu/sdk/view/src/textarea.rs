use serde::{Deserialize, Serialize};

use crate::base::{Action, is_default};
use crate::input::SendWhen;

/// 多行输入，高度跟着字长。框里的字归主程序，插件只给初值，之后要改就用 `cx.edit`。
/// 交回的 `value` 是框里的字。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Textarea {
    /// 和单行输入框一起，同一棵树里唯一。
    pub key: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub value: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub placeholder: String,
    /// 读屏名字。
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub send: SendWhen,
    /// 最少几行高，0 是 2 行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub fewest: u32,
    /// 最多几行高，再多就在框里滚，0 是 8 行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub most: u32,
    /// 上下键翻以前按回车交过的。
    #[serde(default, skip_serializing_if = "is_default")]
    pub history: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub autofocus: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub max_chars: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub disabled: bool,
    /// `send` 不是 [`SendWhen::Enter`] 时也按回车交给 `submit`，Shift+回车换行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub enter_submits: bool,
    /// 按停手或每次改动交字时用。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// `send` 是 [`SendWhen::Enter`] 或开了 `enter_submits` 时按回车、其余时候按 Ctrl+回车交回的动作。
    #[serde(default, skip_serializing_if = "is_default")]
    pub submit: Action,
}

pub fn textarea(key: impl Into<String>, name: impl Into<String>) -> Textarea {
    Textarea { key: key.into(), name: name.into(), ..Textarea::default() }
}

impl Textarea {
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn send(mut self, send: SendWhen) -> Self {
        self.send = send;
        self
    }

    pub fn lines(mut self, fewest: u32, most: u32) -> Self {
        self.fewest = fewest;
        self.most = most;
        self
    }

    pub fn history(mut self) -> Self {
        self.history = true;
        self
    }

    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    pub fn max_chars(mut self, max_chars: u32) -> Self {
        self.max_chars = max_chars;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn enter_submits(mut self) -> Self {
        self.enter_submits = true;
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }

    pub fn submit<T: Serialize>(mut self, act: T) -> Self {
        self.submit = Action::of(&act);
        self
    }
}
