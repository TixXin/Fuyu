use serde::{Deserialize, Serialize};

use crate::base::{Action, is_default};

/// 图片框的宽高和图片对不上时怎么放。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Fit {
    /// 铺满，多出来的裁掉。
    #[default]
    Cover,
    /// 整张放全，可能留边。
    Contain,
    #[serde(other)]
    Unknown,
}

/// 圆角的档位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Radius {
    Small,
    #[default]
    Medium,
    Large,
    /// 两头全圆；方图就是圆图。
    Pill,
    #[serde(other)]
    Unknown,
}

/// 一张图片。主程序按画多大去取缩略图，动图自己走。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Image {
    /// 包内路径、data:、blob:、https:// 地址或 qr: 加原文。
    pub asset: String,
    /// 读屏名字，必须填。
    pub name: String,
    /// 宽除以高。不填就照图片本身的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f32>,
    /// 宽多少，0 是撑满给它的地方。列表行里要填。
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: u32,
    /// 最高多少，0 是不限。
    #[serde(default, skip_serializing_if = "is_default")]
    pub tallest: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fit: Fit,
    #[serde(default, skip_serializing_if = "is_default")]
    pub radius: Radius,
    /// 点图片。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
}

impl Image {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Image { with_asset => asset: String, with_name => name: String, with_fit => fit: Fit });

/// 本地图片或 HTTPS 图片，`name` 给读屏软件。
pub fn image(asset: impl Into<String>, name: impl Into<String>) -> Image {
    Image { asset: asset.into(), name: name.into(), ..Image::default() }
}

impl Image {
    pub fn ratio(mut self, ratio: f32) -> Self {
        self.ratio = Some(ratio);
        self
    }

    pub fn width(mut self, width: u32) -> Self {
        self.width = width;
        self
    }

    pub fn tallest(mut self, tallest: u32) -> Self {
        self.tallest = tallest;
        self
    }

    pub fn contain(mut self) -> Self {
        self.fit = Fit::Contain;
        self
    }

    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }
}

/// 用原文生成二维码。四周留白，按正方形完整显示。
pub fn qr(text: impl AsRef<str>, name: impl Into<String>) -> Image {
    image(format!("qr:{}", text.as_ref()), name).ratio(1.0).contain().radius(Radius::Small)
}

impl Image {
    pub fn check(&self) -> Result<(), crate::Broken> {
        if self.name.trim().is_empty() {
            return Err(crate::Broken::Unnamed("图片"));
        }
        if let Some(text) = self.asset.strip_prefix("qr:") {
            if text.is_empty() || text.len() > 2048 {
                return Err(crate::Broken::InvalidImage);
            }
        } else if let Some(address) = self.asset.strip_prefix("https://") {
            let host = address.split(['/', '?', '#']).next().unwrap_or_default();
            if host.is_empty() || host.contains('@') || self.asset.len() > 4096 || address.contains(['\\', '\r', '\n', '\t', ' ']) {
                return Err(crate::Broken::InvalidImage);
            }
        } else if self.asset.contains("://") {
            return Err(crate::Broken::InvalidImage);
        }
        Ok(())
    }
}
