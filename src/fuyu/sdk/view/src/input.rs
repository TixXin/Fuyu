use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, is_default};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum InputKind {
    #[default]
    Text,
    Password,
    Number,
    Time,
    #[serde(other)]
    Unknown,
}

/// 什么时候把字交给插件。输入法组字的时候一律不交。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum SendWhen {
    /// 停手 300 毫秒交一次。
    #[default]
    Pause,
    /// 每次改动都交，上一次没答完就取消。
    Every,
    /// 只在按回车时交。
    Enter,
    #[serde(other)]
    Unknown,
}

/// 单行输入。框里的字、光标和撤销归主程序，插件只给初值，之后要改就发命令。
/// 交回的 `value` 是框里的字。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Input {
    /// 同一棵树里唯一。主程序按它认出是不是同一个框，好留住里面的字。
    pub key: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub value: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub placeholder: String,
    /// 读屏名字。
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: InputKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Box<Node>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Box<Node>>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub send: SendWhen,
    /// 上下键翻以前输过的。
    #[serde(default, skip_serializing_if = "is_default")]
    pub history: bool,
    /// 打开这一页就把光标放进来。
    #[serde(default, skip_serializing_if = "is_default")]
    pub autofocus: bool,
    /// 框里有字时按 Esc 也不清空，直接交给外面（关小窗、收起岛）。
    /// 不写时，每个字都交的框（`SendWhen::Every`）先清空，空着再按才交给外面。
    #[serde(default, skip_serializing_if = "is_default")]
    pub escape_leaves: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub max_chars: u32,
    /// 按停手或每次改动交字时用。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// 按回车时交回的动作。
    #[serde(default, skip_serializing_if = "is_default")]
    pub submit: Action,
}

impl Input {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Input {
    with_key => key: String,
    with_name => name: String,
    with_history => history: bool,
    with_max_chars => max_chars: u32,
});

pub fn input(key: impl Into<String>, name: impl Into<String>) -> Input {
    Input { key: key.into(), name: name.into(), ..Input::default() }
}

impl Input {
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn kind(mut self, kind: InputKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn send(mut self, send: SendWhen) -> Self {
        self.send = send;
        self
    }

    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// 有字时按一次 Esc 就离开，不先清空。
    pub fn escape_leaves(mut self) -> Self {
        self.escape_leaves = true;
        self
    }

    pub fn before(mut self, node: impl Into<Node>) -> Self {
        self.before = Some(Box::new(node.into()));
        self
    }

    pub fn after(mut self, node: impl Into<Node>) -> Self {
        self.after = Some(Box::new(node.into()));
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
