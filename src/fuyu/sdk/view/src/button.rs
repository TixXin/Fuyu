use serde::{Deserialize, Serialize};

use crate::base::{Action, Size, Tone, is_default};
use crate::look::IconSource;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ButtonStyle {
    #[default]
    Plain,
    Primary,
    Ghost,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Button {
    #[serde(default, skip_serializing_if = "is_default")]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: ButtonStyle,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    #[serde(default, skip_serializing_if = "is_default")]
    pub busy: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub disabled: bool,
    /// 内容超过一屏时，滚到底才能点；快捷键在此之前只翻页。
    #[serde(default, skip_serializing_if = "is_default")]
    pub after_reading: bool,
    /// 快捷键，例如 `Ctrl+Enter`；Mac 上主程序换成 ⌘。
    #[serde(default, skip_serializing_if = "is_default")]
    pub shortcut: String,
    /// 填了就要点两次：第一次原地变成这几个字。
    #[serde(default, skip_serializing_if = "is_default")]
    pub confirm: String,
    /// 出现多少毫秒以后才能点。
    #[serde(default, skip_serializing_if = "is_default")]
    pub delay_ms: u32,
    /// 读屏名字，同时是悬停提示。只有图标的按钮必须填。
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    pub on: Action,
    /// 这个按钮替用户答应的是哪一件事，由管这件事的能力给（例如 `relay/v1` 的 `Respond::seal`）。
    /// 主程序照画上去的这一份认：用户真按了它，因它引起的那次调用才能答应这一件，只能答应一次。
    #[serde(default, skip_serializing_if = "is_default")]
    pub seal: String,
}

impl Button {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Button {
    with_label => label: String,
    with_style => style: ButtonStyle,
    with_tone => tone: Tone,
    with_size => size: Size,
    with_delay_ms => delay_ms: u32,
    with_name => name: String,
    with_seal => seal: String,
});

/// 带印记的按钮出现多久以后才能点，最少这么多毫秒。
const SEALED_MS: u32 = 500;

pub fn button(label: impl Into<String>) -> Button {
    Button { label: label.into(), ..Button::default() }
}

impl Button {
    /// 只有图标的按钮。`name` 给读屏软件和悬停提示。
    pub fn icon_only(icon: impl Into<String>, name: impl Into<String>) -> Self {
        Self { icon: Some(IconSource::Name(icon.into())), name: name.into(), style: ButtonStyle::Ghost, ..Self::default() }
    }

    /// 点了交回这个动作。
    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }

    /// 按了它就是替用户答应 `seal` 说的那一件事。
    pub fn seals(mut self, seal: impl Into<String>) -> Self {
        self.seal = seal.into();
        self
    }

    /// 出现多少毫秒以后才能点。带印记的最少半秒，免得它刚冒出来就被正在点的手按到。
    pub fn waits_ms(&self) -> u32 {
        if self.seal.is_empty() { self.delay_ms } else { self.delay_ms.max(SEALED_MS) }
    }

    /// 按钮上的内置图标。
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(IconSource::Name(name.into()));
        self
    }

    /// 按钮上的图标。
    pub fn icon_of(mut self, source: IconSource) -> Self {
        self.icon = Some(source);
        self
    }

    pub fn primary(mut self) -> Self {
        self.style = ButtonStyle::Primary;
        self
    }

    pub fn ghost(mut self) -> Self {
        self.style = ButtonStyle::Ghost;
        self
    }

    pub fn danger(mut self) -> Self {
        self.tone = Tone::Danger;
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = keys.into();
        self
    }

    pub fn confirm(mut self, label: impl Into<String>) -> Self {
        self.confirm = label.into();
        self
    }

    /// 要用户看完才能点的按钮，见 `after_reading`。
    pub fn after_reading(mut self) -> Self {
        self.after_reading = true;
        self
    }
}
