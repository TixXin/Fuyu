use serde::{Deserialize, Serialize};

use crate::base::{Size, Tone, is_default};
use crate::button::Button;

/// 图标从哪来。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconSource {
    /// 内置图标的名字，例如 `timer`。
    Name(String),
    Emoji(String),
    /// 插件包里的 SVG，填包内路径。
    Asset(String),
    /// 这种扩展名的文件在系统里的图标。
    FileType(String),
    /// 一个色块，用户自己挑的颜色才用，例如 `#4f8cff`。
    Swatch(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Icon {
    pub source: IconSource,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<BadgeKind>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub spin: bool,
    /// 只有图标能看出意思时，给读屏软件的名字。
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
}

/// 内置图标。
pub fn icon(name: impl Into<String>) -> Icon {
    Icon::of(IconSource::Name(name.into()))
}

impl Icon {
    pub fn of(source: IconSource) -> Self {
        Self { source, size: Size::default(), tone: Tone::default(), badge: None, spin: false, name: String::new() }
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn spin(mut self) -> Self {
        self.spin = true;
        self
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BadgeKind {
    Text(String),
    /// 超过 99 显示 99+。
    Count(u32),
    Dot,
    /// 按键帽，例如 `Ctrl`。
    Key(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Badge {
    pub kind: BadgeKind,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "is_default")]
    pub blink: bool,
}

pub fn badge(label: impl Into<String>) -> Badge {
    Badge::of(BadgeKind::Text(label.into()))
}

impl Badge {
    pub fn of(kind: BadgeKind) -> Self {
        Self { kind, tone: Tone::default(), blink: false }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn blink(mut self) -> Self {
        self.blink = true;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EmptyKind {
    #[default]
    Nothing,
    NoMatch,
    Loading,
    Failed,
    /// 系统没给权限。
    Denied,
}

/// 整块没有内容时放的东西。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Empty {
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: EmptyKind,
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Box<Button>>,
    /// 换掉上面那个图标，空的就照 [`EmptyKind`] 给。
    #[serde(default, skip_serializing_if = "is_default")]
    pub icon: String,
}

pub fn empty(title: impl Into<String>) -> Empty {
    Empty { title: title.into(), ..Empty::default() }
}

impl Empty {
    pub fn kind(mut self, kind: EmptyKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn action(mut self, button: Button) -> Self {
        self.action = Some(Box::new(button));
        self
    }

    /// 换掉上面那个图标，名字和 [`icon`](crate::icon) 用的一样。
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = name.into();
        self
    }
}
