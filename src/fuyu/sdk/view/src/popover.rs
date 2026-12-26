use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::is_default;

/// 弹层怎么打开。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum OpenOn {
    #[default]
    Click,
    /// 鼠标停一会儿。
    Hover,
    /// 按住不放，松开就关。
    Hold,
    #[serde(other)]
    Unknown,
}

/// 弹层。开着没开着由主程序记，插件不用管。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Popover {
    /// 读屏名字，必须填。同一排里的弹层靠它认。
    pub name: String,
    /// 点哪一块打开。按钮按 `OpenOn::Click` 打开时，它自己的 `on` 不会交回来。
    pub trigger: Box<Node>,
    /// 弹层里放什么。
    pub content: Box<Node>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub how: OpenOn,
    /// 放在正中；不填挂在触发的那一块旁边。
    #[serde(default, skip_serializing_if = "is_default")]
    pub centred: bool,
    /// 宽多少，0 用默认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: u32,
}

impl Popover {
    pub fn new(name: String, trigger: Box<Node>, content: Box<Node>) -> Self {
        Self { name, trigger, content, how: Default::default(), centred: Default::default(), width: Default::default() }
    }
}

crate::setters!(Popover { with_how => how: OpenOn });

pub fn popover(name: impl Into<String>, trigger: impl Into<Node>, content: impl Into<Node>) -> Popover {
    Popover { name: name.into(), trigger: Box::new(trigger.into()), content: Box::new(content.into()), how: OpenOn::Click, centred: false, width: 0 }
}

impl Popover {
    pub fn hover(mut self) -> Self {
        self.how = OpenOn::Hover;
        self
    }

    pub fn hold(mut self) -> Self {
        self.how = OpenOn::Hold;
        self
    }

    pub fn centred(mut self) -> Self {
        self.centred = true;
        self
    }

    pub fn width(mut self, width: u32) -> Self {
        self.width = width;
        self
    }
}
