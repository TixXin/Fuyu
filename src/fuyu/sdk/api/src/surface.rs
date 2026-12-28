use serde::{Deserialize, Serialize};

use crate::view::Tone;

macro_rules! points {
    ($($(#[$doc:meta])* $variant:ident = $name:literal,)*) => {
        /// 插件的东西能放到哪。
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[non_exhaustive]
        pub enum Point {
            $($(#[$doc])* #[serde(rename = $name)] $variant,)*
            #[serde(other, rename = "unknown")]
            Unknown,
        }

        impl Point {
            pub const ALL: &[Point] = &[$(Point::$variant,)*];

            pub const fn name(self) -> &'static str {
                match self { $(Point::$variant => $name,)* Point::Unknown => "unknown" }
            }
        }
    };
}

points! {
    /// 岛上的页。
    IslandPage = "island.page/v2",
    Header = "island.header/v2",
    /// 收起条项目。
    Collapsed = "island.collapsed/v2",
    /// 收起条正中的一小块，内容由 `view` 画。最高 26，宽过 200 的裁掉。
    /// 几个插件都声明了时只取排在最前的一个。
    Center = "island.center/v2",
    Line = "island.line/v2",
    Hover = "island.hover/v2",
    Banner = "island.banner/v2",
    Widget = "widget/v2",
    SideDock = "side-dock.action/v2",
    Tray = "tray.card/v2",
    Window = "plugin-window/v1",
    Settings = "settings.page/v2",
    /// 首页引导里插件自己的一步，内容由 `view` 画。每个插件最多 2 步，用户点过就不再出现。
    Onboarding = "onboarding.step/v1",
}

/// 插件放出来的某一块，例如 `island.page/v2` 上名叫 `issues` 的那一页。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Surface {
    pub point: Point,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    pub id: String,
}

impl Surface {
    pub fn new(point: Point, id: impl Into<String>) -> Self {
        Self { point, id: id.into(), instance: None }
    }

    pub fn page(id: impl Into<String>) -> Self {
        Self::new(Point::IslandPage, id)
    }
}

crate::setters!(Surface { with_instance => instance: Option<String> });

/// 侧翼快捷条上的一个按钮，放在 [`Point::SideDock`] 上，随时能放、能改、能撤。
///
/// `id` 和清单里某个 `side-dock.action/v2` 相同时是改那一个：空着的字段照清单。
/// 清单里没有的 `id` 是新增一个，`name` 和 `command` 要填，`icon` 空着用插件的图标。
/// 按下时跑 `command`，命令收到 `{"edge": "left" 或 "right", "id": 按钮的 id}`。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WingAction {
    /// 读屏名字，也是图标下面的字。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// 图标名，或插件包里的 `.svg`。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// 清单 `commands` 里的 `id`。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// 图标和收起把手上那个点的颜色。`plain`、`dim` 不点亮把手。
    #[serde(default)]
    pub tone: Tone,
    /// 画成按下去的样子，例如计时正在走。
    #[serde(default)]
    pub active: bool,
    /// 把清单里同一个 `id` 的按钮收起来。
    #[serde(default)]
    pub hidden: bool,
}

impl WingAction {
    pub fn new(name: impl Into<String>, icon: impl Into<String>, command: impl Into<String>) -> Self {
        Self { name: name.into(), icon: icon.into(), command: command.into(), ..Self::default() }
    }
}

crate::setters!(WingAction { with_name => name: String, with_icon => icon: String, with_command => command: String, with_tone => tone: Tone, with_active => active: bool, with_hidden => hidden: bool });

/// 要画的这一块有多大，什么主题。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub dark: bool,
}

impl Frame {
    pub const fn new(width: u32, height: u32, dark: bool) -> Self {
        Self { width, height, dark }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetContext {
    pub instance: String,
    pub place: String,
    pub size: String,
    #[serde(default)]
    pub config: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub revision: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ViewFrame {
    #[serde(flatten)]
    pub area: Frame,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widget: Option<Box<WidgetContext>>,
}

impl std::ops::Deref for ViewFrame {
    type Target = Frame;

    fn deref(&self) -> &Frame {
        &self.area
    }
}
