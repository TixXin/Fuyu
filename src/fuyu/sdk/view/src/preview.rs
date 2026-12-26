use serde::{Deserialize, Serialize};

use crate::Node;

/// 把一块界面按 `width`×`height` 画好再整体缩小，给设置页做预览。里面按不动，读屏只当一张图。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Preview {
    /// 读屏名字，写清画的是什么。
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// 最多缩到原来的几成（0.05 到 1），不填是不放大就行。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<f32>,
    /// 画什么。输入框、列表这类要记状态的放不了。
    pub content: Box<Node>,
}

impl Preview {
    pub fn new(name: String, width: u32, height: u32, content: Box<Node>) -> Self {
        Self { name, width, height, content, most: None }
    }
}

pub fn preview(name: impl Into<String>, width: u32, height: u32, content: impl Into<Node>) -> Preview {
    Preview { name: name.into(), width, height, most: None, content: Box::new(content.into()) }
}

impl Preview {
    pub fn most(mut self, share: f32) -> Self {
        self.most = Some(share);
        self
    }
}
