use serde::{Deserialize, Serialize};

use crate::base::{Action, is_default};
use crate::input::SendWhen;

/// 多行输入，高度跟着字长。框里的字归主程序，插件只给初值，之后要改就用 `cx.edit`。
/// 交回的 `value` 是框里的字。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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
    /// 现在还能收几张贴进来或拖进来的图片，0 是不收。
    /// 图交给插件以后就归插件，框里不留；插件自己画（`image("blob:7", …)`）、自己存（`blob/v1` 的 `save`）、用完自己放掉。
    #[serde(default, skip_serializing_if = "is_default")]
    pub pictures: u32,
    /// 按停手或每次改动交字时用。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// `send` 是 [`SendWhen::Enter`] 或开了 `enter_submits` 时按回车、其余时候按 Ctrl+回车（Mac 上是 ⌘+回车）交回的动作。
    #[serde(default, skip_serializing_if = "is_default")]
    pub submit: Action,
    /// 贴进来或拖进来的图片存成 blob 以后交回的动作，`value` 是这次新存好的 blob 编号数组，例如 `[7, 8]`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_pictures: Action,
}

impl Textarea {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Textarea {
    with_key => key: String,
    with_name => name: String,
    with_fewest => fewest: u32,
    with_most => most: u32,
});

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

    /// 现在还能收几张贴进来或拖进来的图片，0 是不收。
    /// 图交给插件以后就归插件，框里不留；插件自己画（`image("blob:7", …)`）、自己存（`blob/v1` 的 `save`）、用完自己放掉。
    pub fn pictures(mut self, pictures: u32) -> Self {
        self.pictures = pictures;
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

    /// 贴进来或拖进来的图片存成 blob 以后交回的动作，`value` 是这次新存好的 blob 编号数组，例如 `[7, 8]`。
    /// 图交给插件以后就归插件，框里不留；插件自己画（`image("blob:7", …)`）、自己存（`blob/v1` 的 `save`）、用完自己放掉，下次在 [`Textarea::pictures`] 填还能收几张。
    pub fn on_pictures<T: Serialize>(mut self, act: T) -> Self {
        self.on_pictures = Action::of(&act);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_json_still_reads_and_defaults_stay_quiet() {
        let plain: Textarea = serde_json::from_str(r#"{"key":"body","name":"笔记"}"#).expect("old json");
        assert_eq!(plain.pictures, 0);
        assert!(plain.on_pictures.is_empty());
        let written = serde_json::to_string(&textarea("body", "笔记")).expect("serialized");
        assert!(!written.contains("pictures") && !written.contains("on_pictures"), "{written}");

        let taking = textarea("body", "笔记").pictures(4).on_pictures("kept");
        let round: Textarea = serde_json::from_str(&serde_json::to_string(&taking).expect("json")).expect("back");
        assert_eq!(round, taking);
    }
}
