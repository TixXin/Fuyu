use serde::{Deserialize, Serialize};

pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// 语气。具体颜色由主程序按主题决定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Tone {
    #[default]
    Plain,
    Dim,
    Accent,
    Good,
    Warn,
    Danger,
    Info,
    #[serde(other)]
    Unknown,
}

/// 插件自己挑的颜色，写成 `0xRRGGBB`。字和图标的颜色太淡时，主程序保住色相、调深浅。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Color {
    /// 浅色外观用的，没填 `dark` 时深色也用它。
    pub light: u32,
    /// 深色外观用的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<u32>,
}

impl Color {
    /// 深浅两种外观共用一个颜色。
    pub const fn new(color: u32) -> Self {
        Self { light: color, dark: None }
    }

    /// 深浅两种外观各用一个。
    pub const fn pair(light: u32, dark: u32) -> Self {
        Self { light, dark: Some(dark) }
    }
}

/// 字号、图标、间距的档位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Size {
    None,
    Xs,
    S,
    #[default]
    M,
    L,
    Xl,
    #[serde(other)]
    Unknown,
}

/// 用户点了之后交回插件的动作。里面是插件自己的动作值写成的 JSON，主程序原样带回，不解释。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Action(pub String);

impl Action {
    pub fn new(encoded: String) -> Self {
        Self(encoded)
    }

    /// 把插件自己的动作值装起来。装不进 JSON 的值会变成空动作，点了没有反应。
    pub fn of<T: Serialize>(act: &T) -> Self {
        Self(serde_json::to_string(act).unwrap_or_default())
    }

    /// 取回插件自己的动作值。
    pub fn read<T: serde::de::DeserializeOwned>(&self) -> Option<T> {
        serde_json::from_str(&self.0).ok()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// 单选、多选、下拉里的一项。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Opt {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<crate::IconSource>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

crate::setters!(Opt { with_hint => hint: String, with_group => group: String });

impl Opt {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id: id.into(), label: label.into(), ..Self::default() }
    }

    /// 这一项前面的内置图标。
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(crate::IconSource::Name(name.into()));
        self
    }

    /// 这一项前面的图标。
    pub fn icon_of(mut self, source: crate::IconSource) -> Self {
        self.icon = Some(source);
        self
    }
}
