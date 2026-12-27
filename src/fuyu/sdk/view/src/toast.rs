use serde::{Deserialize, Serialize};

use crate::base::{Action, Tone, is_default};
use crate::look::IconSource;

/// 页面底下冒出来的一句话。树里有它就显示，拿掉就收回；点了撤销或者它自己走了，各交回一个动作。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Toast {
    /// 这一页里认它用的编号。每件事用自己的编号。
    pub id: String,
    /// 一句话。
    pub text: String,
    /// 撤销按钮上的字，空着用现成的「撤销」。
    #[serde(default, skip_serializing_if = "is_default")]
    pub label: String,
    /// 停几秒，0 用默认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub seconds: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    /// 点了撤销。空着就没有撤销按钮。交回的 `value` 是 `id`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_undo: Action,
    /// 时间到了或者用户关掉了，不会再撤销。交回的 `value` 是 `id`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_gone: Action,
}

impl Toast {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Toast {
    with_id => id: String,
    with_text => text: String,
    with_on_undo => on_undo: Action,
    with_on_gone => on_gone: Action,
});

pub fn toast(id: impl Into<String>, text: impl Into<String>) -> Toast {
    Toast { id: id.into(), text: text.into(), ..Toast::default() }
}

impl Toast {
    pub fn undo<T: Serialize>(mut self, act: T) -> Self {
        self.on_undo = Action::of(&act);
        self
    }

    pub fn gone<T: Serialize>(mut self, act: T) -> Self {
        self.on_gone = Action::of(&act);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn seconds(mut self, seconds: u32) -> Self {
        self.seconds = seconds;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// 一句话前面的内置图标。
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(IconSource::Name(name.into()));
        self
    }

    /// 一句话前面的图标。
    pub fn icon_of(mut self, source: IconSource) -> Self {
        self.icon = Some(source);
        self
    }
}
