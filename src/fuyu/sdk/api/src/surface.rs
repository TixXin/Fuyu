use serde::{Deserialize, Serialize};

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
    Center = "island.center/v2",
    Line = "island.line/v2",
    Hover = "island.hover/v2",
    Banner = "island.banner/v2",
    Widget = "widget/v2",
    SideDock = "side-dock.action/v2",
    Tray = "tray.card/v2",
    Window = "plugin-window/v1",
    Settings = "settings.page/v2",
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
