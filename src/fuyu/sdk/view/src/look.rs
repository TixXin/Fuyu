use serde::{Deserialize, Serialize};

use crate::base::{Color, Size, Tone, is_default};
use crate::button::Button;

/// 图标从哪来。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum IconSource {
    /// 内置图标的名字，例如 `timer`。
    Name(String),
    Emoji(String),
    /// 插件自己的图标或图片：没有前缀、以 `.svg` 结尾的是包里的 SVG，跟着文字颜色走；
    /// 其余的（包里的 png/jpg/webp/gif/bmp、`data:<数据目录里的路径>`、`blob:<编号>`）当图片画，用它自己的颜色。
    Asset(String),
    /// 这种扩展名的文件在系统里的图标。
    FileType(String),
    /// 一个色块，用户自己挑的颜色才用，例如 `#4f8cff`。
    Swatch(String),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

impl IconSource {
    /// [`IconSource::Asset`] 的这个路径是不是包里的 SVG。不是就当图片画。
    pub fn is_svg(path: &str) -> bool {
        !path.contains(':') && path.to_ascii_lowercase().ends_with(".svg")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Icon {
    pub source: IconSource,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<BadgeKind>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub spin: bool,
    /// 只有图标能看出意思时，给读屏软件的名字。
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
}

impl Icon {
    pub fn new(source: IconSource) -> Self {
        Self {
            source,
            size: Default::default(),
            tone: Default::default(),
            color: None,
            badge: None,
            spin: Default::default(),
            name: Default::default(),
        }
    }
}

/// 内置图标。
pub fn icon(name: impl Into<String>) -> Icon {
    Icon::of(IconSource::Name(name.into()))
}

impl Icon {
    pub fn of(source: IconSource) -> Self {
        Self { source, size: Size::default(), tone: Tone::default(), color: None, badge: None, spin: false, name: String::new() }
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// 自己的颜色，填了就不看语气。
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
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
#[non_exhaustive]
pub enum BadgeKind {
    Text(String),
    /// 超过 99 显示 99+。
    Count(u32),
    Dot,
    /// 按键帽，例如 `Ctrl`。
    Key(String),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Badge {
    pub kind: BadgeKind,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub blink: bool,
}

impl Badge {
    pub fn new(kind: BadgeKind) -> Self {
        Self { kind, tone: Default::default(), color: None, blink: Default::default() }
    }
}

pub fn badge(label: impl Into<String>) -> Badge {
    Badge::of(BadgeKind::Text(label.into()))
}

impl Badge {
    pub fn of(kind: BadgeKind) -> Self {
        Self { kind, tone: Tone::default(), color: None, blink: false }
    }

    /// 自己的颜色，填了就不看语气。
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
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
#[non_exhaustive]
pub enum EmptyKind {
    #[default]
    Nothing,
    NoMatch,
    Loading,
    Failed,
    /// 系统没给权限。
    Denied,
    #[serde(other)]
    Unknown,
}

/// 整块没有内容时放的东西。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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

impl Empty {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Empty { with_title => title: String });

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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Icon, IconSource, Opt, button, menu, menu_item, toast};

    #[test]
    fn picture_assets_keep_the_same_wire_shape_and_fit_every_icon_slot() {
        let blob = IconSource::Asset("blob:7".into());
        assert_eq!(serde_json::to_value(&blob).unwrap(), json!({ "asset": "blob:7" }));
        let round: IconSource = serde_json::from_value(json!({ "asset": "data:thumbs/a.png" })).unwrap();
        assert_eq!(round, IconSource::Asset("data:thumbs/a.png".into()));

        for (path, svg) in [("assets/a.SVG", true), ("assets/a.png", false), ("blob:7", false), ("data:a.svg", false)] {
            assert_eq!(IconSource::is_svg(path), svg, "{path}");
        }

        assert_eq!(Icon::of(blob.clone()).source, blob);
        assert_eq!(button("放").icon_of(blob.clone()).icon, Some(blob.clone()));
        assert_eq!(menu("更多", [menu_item("a", "甲").icon_of(blob.clone())]).icon_of(blob.clone()).icon, Some(blob.clone()));
        assert_eq!(menu_item("a", "甲").icon_of(blob.clone()).icon, Some(blob.clone()));
        assert_eq!(toast("1", "好了").icon_of(blob.clone()).icon, Some(blob.clone()));
        assert_eq!(Opt::new("a", "甲").icon_of(blob.clone()).icon, Some(blob));
    }
}
