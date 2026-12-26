use serde::{Deserialize, Serialize};

use crate::base::{Action, is_default};

/// 盖在图片上的一段字，位置和大小按图片自己的像素算。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Overlay {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// 底色 `#rrggbb`，不填用主题的。
    #[serde(default, skip_serializing_if = "is_default")]
    pub back: String,
    /// 字色 `#rrggbb`，不填用主题的。
    #[serde(default, skip_serializing_if = "is_default")]
    pub front: String,
}

impl Overlay {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Overlay {
    with_text => text: String,
    with_x => x: f32,
    with_y => y: f32,
    with_width => width: f32,
    with_back => back: String,
    with_front => front: String,
});

/// 能缩放、拖动、旋转的看图框，图是插件包里的。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Viewer {
    pub asset: String,
    /// 读屏名字，必须填。
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub words: Vec<Overlay>,
    /// 盖的字有多实，0 到 1，不填是 1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words_opacity: Option<f32>,
    /// 图片有多实，0 到 1，不填是 1。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// 不画底下那排缩放和旋转按钮。
    #[serde(default, skip_serializing_if = "is_default")]
    pub bare: bool,
    /// 框多高，0 是 240。
    #[serde(default, skip_serializing_if = "is_default")]
    pub height: u32,
    /// 图片转了方向。`value` 是顺时针转了几个直角，0 到 3。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_turn: Action,
}

impl Viewer {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Viewer { with_asset => asset: String, with_name => name: String });

pub fn viewer(asset: impl Into<String>, name: impl Into<String>) -> Viewer {
    Viewer { asset: asset.into(), name: name.into(), ..Viewer::default() }
}

impl Viewer {
    pub fn words(mut self, words: impl IntoIterator<Item = Overlay>) -> Self {
        self.words = words.into_iter().collect();
        self
    }

    pub fn words_opacity(mut self, opacity: f32) -> Self {
        self.words_opacity = Some(opacity);
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity);
        self
    }

    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn height(mut self, height: u32) -> Self {
        self.height = height;
        self
    }

    pub fn on_turn<T: Serialize>(mut self, act: T) -> Self {
        self.on_turn = Action::of(&act);
        self
    }
}
