use fuyu_api::{Failure, Json, Point, PointEntry};
use serde::{Deserialize, Serialize};

use crate::{OpenWindow, WindowAt};

/// 开一个已声明的窗口。省略 instance 时，重复打开会唤起同一扇窗口。
///
/// 调用带用户操作时照常开窗并接管键盘。不带用户操作时（定时器到点、前台软件变化等）只开
/// 不抢焦点的小窗，并受这些限制：
///
/// - 只能开 `popup` 和不贴边的 `small`，其他种类报 `unsupported`。
/// - 每个插件同时最多一扇这样的窗，隐藏的也算。再开另一扇报 `busy`。
/// - 60 秒内最多开 12 次，超过报 `busy`。
/// - 勿扰、全屏挡住岛或用户关掉了该插件的打断开关时报 `busy`。
/// - 目标窗口已经开着时直接成功，不移动也不抢焦点。用 update_window 隐藏过的报 `unsupported`。
///
/// 用户点进这扇窗以后，它照常接管键盘。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenInstance {
    /// 清单里 plugin-window/v1 的 id。
    pub window: String,
    /// 插件内的实例名。只用字母、数字、短横线和下划线，最多 64 字节。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    /// 临时指定打开位置。
    pub at: Option<WindowAt>,
}

impl From<OpenWindow> for OpenInstance {
    fn from(value: OpenWindow) -> Self {
        Self { window: value.window, instance: None, at: value.at }
    }
}

impl OpenInstance {
    /// 检查清单 id 和实例名是否能拼成无歧义的窗口 id。
    pub fn validate(&self) -> Result<(), Failure> {
        let invalid = self.instance.as_ref().is_some_and(|name| {
            name.is_empty() || name.len() > 64 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        });
        if self.window.is_empty() || self.window.contains('#') || invalid {
            return Err(Failure::new(Failure::BAD_PARAMS, "invalid window or instance id"));
        }
        Ok(())
    }

    /// 窗口的本地 id。用于更新、关闭和区分界面事件。
    pub fn id(&self) -> String {
        match &self.instance {
            Some(name) => format!("{}#{name}", self.window),
            None => self.window.clone(),
        }
    }
}

/// 清单的 window 字段。侧预览用 beside 指定同一插件的主窗。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowKind {
    /// 可拖动、缩放的独立窗口。
    Normal,
    /// 点到外面就关的弹窗，可以钉住。
    Popup,
    /// 保持打开的小窗。
    Small,
    /// Windows 任务栏上的空位，每块屏幕各一个，同一块屏上互斥。只有 Windows 支持，macOS 返回 unsupported。
    Taskbar,
    /// 跟随主窗的侧预览。
    Side,
}

impl WindowKind {
    /// 读取 plugin-window/v1 的种类。没指定就开普通窗口。
    pub fn of(point: &PointEntry) -> Option<Self> {
        if point.kind != Point::Window {
            return None;
        }
        match point.extra.get("window") {
            None => Some(Self::Normal),
            Some(value) => Self::deserialize(value).ok(),
        }
    }
}

/// Windows 任务栏小条放哪几块屏幕。
///
/// 写在 `plugin-window/v1`（`window = "taskbar"`）的 `screen` 字段，或由 `screen_setting` 指向的字符串设置里：
/// - 省略或 `"primary"`：只放主屏任务栏（默认）。
/// - `"all"`：每块带横向任务栏的屏幕各放一条。拔掉屏幕时收起，插回来再出现。
/// - Windows `screen/v1` 显示器 id（例如 `\\.\DISPLAY2`）：只放指定屏幕。该屏断开时暂用主屏，不改设置，接回再回去。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum TaskbarScreens {
    /// 只放主屏任务栏。默认选项。
    #[default]
    Primary,
    /// 每块带横向任务栏的屏幕各放一条。
    All,
    /// 只放指定屏幕的任务栏，值为大写规范化后的 Windows `screen/v1` 显示器 id（例如 `\\.\DISPLAY2`）。
    Display(String),
}

fn invalid_taskbar_screen() -> Failure {
    Failure::new(
        Failure::BAD_PARAMS,
        "taskbar screen must be primary, all, or a Windows screen/v1 display id",
    )
}

impl TaskbarScreens {
    /// 从清单或设置值解析任务栏目标屏幕。
    pub fn parse(value: &Json) -> Result<Self, Failure> {
        let id = value.as_str().ok_or_else(invalid_taskbar_screen)?;
        if id == "primary" {
            return Ok(Self::Primary);
        }
        if id == "all" {
            return Ok(Self::All);
        }
        let id = id.to_ascii_uppercase();
        let number = id.strip_prefix(r"\\.\DISPLAY").ok_or_else(invalid_taskbar_screen)?;
        if number.starts_with('0')
            || !number.bytes().all(|b| b.is_ascii_digit())
            || number.parse::<u32>().is_err()
        {
            return Err(invalid_taskbar_screen());
        }
        Ok(Self::Display(id))
    }

    /// 返回规范化后的字符串表示。
    pub fn as_str(&self) -> &str {
        match self {
            Self::Primary => "primary",
            Self::All => "all",
            Self::Display(id) => id,
        }
    }
}

/// 任务栏小条的清单声明。只对 `window = "taskbar"` 的 `plugin-window/v1` 生效。
///
/// 只有 Windows 有任务栏小条，macOS 返回 `unsupported`。
/// 同一块屏的同一个任务栏位置互斥，不同屏幕互不冲突。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TaskbarWindow {
    /// 放哪几块屏幕。省略 `screen` 时默认放主屏。
    pub screens: TaskbarScreens,
    /// 本插件的字符串设置键。设置值同样接受 `primary`、`all` 或 Windows 显示器 id，优先于 `screen`。
    pub screen_setting: Option<String>,
    /// 浮屿启动且插件就绪时是否自动出现。默认 `false`。用户关掉过的不再自己回来，直到用户再次手动打开。
    pub auto_open: bool,
}

impl TaskbarWindow {
    /// 从 `plugin-window/v1` 读取任务栏小条声明。不是任务栏小条时返回 `Ok(None)`。
    pub fn of(point: &PointEntry) -> Result<Option<Self>, Failure> {
        if WindowKind::of(point) != Some(WindowKind::Taskbar) {
            return Ok(None);
        }
        let screens = match point.extra.get("screen") {
            Some(value) => TaskbarScreens::parse(value)?,
            None => TaskbarScreens::Primary,
        };
        let screen_setting = point
            .extra
            .get("screen_setting")
            .map(|value| {
                value
                    .as_str()
                    .filter(|key| {
                        !key.is_empty()
                            && key.len() <= 128
                            && key.trim() == *key
                            && !key.chars().any(char::is_control)
                    })
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        Failure::new(Failure::BAD_PARAMS, "invalid taskbar screen_setting")
                    })
            })
            .transpose()?;
        let auto_open = match point.extra.get("auto_open") {
            Some(value) => value
                .as_bool()
                .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "invalid taskbar auto_open"))?,
            None => false,
        };
        Ok(Some(Self { screens, screen_setting, auto_open }))
    }

    /// 结合设置值计算实际目标屏幕。没传设置值时回退到清单里的 `screens`。
    pub fn resolve_screens(&self, setting: Option<&Json>) -> Result<TaskbarScreens, Failure> {
        match setting {
            Some(value) => TaskbarScreens::parse(value),
            None => Ok(self.screens.clone()),
        }
    }
}

/// 左上角按桌面坐标计算。Windows 用物理像素，Mac 用点。宽高用逻辑像素。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBounds {
    /// 可以为负，主屏左边的屏幕从负数开始。
    pub x: i32,
    /// 距主屏上边的偏移。
    pub y: i32,
    /// 宽度。
    pub width: u32,
    /// 高度。
    pub height: u32,
}

/// 只改写明的字段。显示隐藏的窗口和开启点穿需要用户操作。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpdateWindow {
    /// 自己的窗口 id，见 OpenInstance::id。
    pub id: String,
    /// 窗口标题。
    pub title: Option<String>,
    /// 移动和缩放。侧预览的位置跟着主窗走。任务栏条只能改宽度。
    pub bounds: Option<WindowBounds>,
    /// 是否保持在其他窗口上面。
    pub topmost: Option<bool>,
    /// 鼠标点穿整窗。按住 Shift 或再次唤起窗口会恢复点击。
    pub click_through: Option<bool>,
    /// 隐藏后仍占一个名额。释放要用 close_window。
    pub visible: Option<bool>,
    /// 要不要让截屏、录屏和投屏拍不到这扇窗。系统做不到或设置失败时整个请求报 `unsupported`。
    ///
    /// 清单里的 `hide_from_capture` 是开窗时的初值。运行时改过的值在窗口关掉后作废。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_from_capture: Option<bool>,
}

/// 一扇窗口的当前状态，也用于 window_changed 事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// 窗口 id。close_window 的 window 字段也填这个值。
    pub id: String,
    /// 清单里的窗口类型。
    pub kind: WindowKind,
    /// 窗口标题。
    pub title: String,
    /// 最近一次的位置和大小。
    pub bounds: WindowBounds,
    /// 是否置顶。
    pub topmost: bool,
    /// 是否点穿。
    pub click_through: bool,
    /// 是否显示。
    pub visible: bool,
    /// 窗口已销毁，只会在事件里为真。
    pub closed: bool,
    /// 是否已经要求系统不让截屏、录屏和投屏拍到。系统做不到时不会为真。
    #[serde(default)]
    pub hide_from_capture: bool,
}

impl WindowInfo {
    /// 从清单创建初始状态。普通窗口默认不置顶，其他窗口默认置顶。
    pub fn declared(point: &PointEntry, id: String, locale: &str, width: u32, height: u32) -> Result<Self, Failure> {
        let kind = WindowKind::of(point).ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "unknown window kind"))?;
        let flag = |key: &str, default: bool| match point.extra.get(key) {
            Some(value) => value.as_bool().ok_or_else(|| Failure::new(Failure::BAD_PARAMS, format!("invalid {key}"))),
            None => Ok(default),
        };
        let topmost = flag("topmost", kind != WindowKind::Normal)?;
        let click_through = flag("click_through", false)?;
        let hide_from_capture = flag("hide_from_capture", false)?;
        if kind == WindowKind::Taskbar && (!topmost || click_through) {
            return Err(Failure::new(Failure::UNSUPPORTED, "the taskbar controls the strip"));
        }
        Ok(Self {
            id,
            kind,
            title: point.title.get(locale).to_owned(),
            bounds: WindowBounds { width, height, ..WindowBounds::default() },
            topmost,
            click_through,
            visible: false,
            closed: false,
            hide_from_capture,
        })
    }

    /// 校验一次更新。实际可见性和最终位置由窗口所在的屏幕决定。
    pub fn updated(&self, request: &UpdateWindow, by_user: bool) -> Result<Self, Failure> {
        if self.closed || self.id != request.id {
            return Err(Failure::new(Failure::NOT_FOUND, "window not found"));
        }
        if !by_user && (request.visible == Some(true) || request.click_through == Some(true)) {
            return Err(Failure::new(Failure::UNSUPPORTED, "this change requires a user action"));
        }
        let mut next = self.clone();
        if let Some(title) = &request.title {
            if title.trim().is_empty() || title.len() > 512 || title.chars().any(char::is_control) {
                return Err(Failure::new(Failure::BAD_PARAMS, "invalid window title"));
            }
            next.title.clone_from(title);
        }
        if self.kind == WindowKind::Taskbar && (request.topmost.is_some() || request.click_through.is_some()) {
            return Err(Failure::new(Failure::UNSUPPORTED, "the taskbar controls the strip"));
        }
        if let Some(bounds) = request.bounds {
            if self.kind == WindowKind::Taskbar {
                if (bounds.x, bounds.y, bounds.height) != (self.bounds.x, self.bounds.y, self.bounds.height) {
                    return Err(Failure::new(Failure::UNSUPPORTED, "the taskbar controls position and height"));
                }
                if !(40..=480).contains(&bounds.width) {
                    return Err(Failure::new(Failure::BAD_PARAMS, "invalid taskbar width"));
                }
            } else if !(240..=8192).contains(&bounds.width) || !(180..=8192).contains(&bounds.height) {
                return Err(Failure::new(Failure::BAD_PARAMS, "invalid window size"));
            }
            if self.kind == WindowKind::Side && (bounds.x, bounds.y) != (self.bounds.x, self.bounds.y) {
                return Err(Failure::new(Failure::UNSUPPORTED, "the preview follows its parent"));
            }
            next.bounds = bounds;
        }
        next.topmost = request.topmost.unwrap_or(self.topmost);
        next.click_through = request.click_through.unwrap_or(self.click_through);
        next.hide_from_capture = request.hide_from_capture.unwrap_or(self.hide_from_capture);
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use fuyu_api::{Contract, decode, encode};

    use super::*;
    use crate::{IslandV1, WindowAt};

    #[test]
    fn default_windows_keep_the_old_wire_format_and_instance_names_do_not_collide() {
        let old = OpenWindow { window: "notes".into(), at: Some(WindowAt::Center) };
        let bytes = encode(&old).unwrap();
        let mut request: OpenInstance = decode(&bytes).unwrap();
        assert_eq!(request.id(), "notes");
        assert_eq!(encode(&request).unwrap(), bytes);
        request.instance = Some("second".into());
        assert_eq!(request.id(), "notes#second");
        assert!(request.validate().is_ok());
        let ambiguous = OpenInstance { window: "notes#second".into(), ..OpenInstance::default() };
        assert!(ambiguous.validate().unwrap_err().is(Failure::BAD_PARAMS));
        assert!(IslandV1::METHODS.contains(&"update_window"));
        assert!(IslandV1::METHODS.contains(&"windows"));
        assert!(IslandV1::EVENTS.contains(&"window_changed"));
    }

    #[test]
    fn hiding_from_capture_is_declared_changed_and_left_off_the_wire_when_unset() {
        let declared = r#"{"kind":"plugin-window/v1","id":"code","window":"popup","title":{"zh":"码","en":"Code"},"hide_from_capture":true}"#;
        let point: PointEntry = decode(declared.as_bytes()).unwrap();
        let info = WindowInfo::declared(&point, "code".into(), "en", 300, 240).unwrap();
        assert!(info.hide_from_capture);
        let keep = UpdateWindow { id: "code".into(), ..UpdateWindow::default() };
        assert!(info.updated(&keep, false).unwrap().hide_from_capture);
        let off = UpdateWindow { hide_from_capture: Some(false), ..keep.clone() };
        assert!(!info.updated(&off, false).unwrap().hide_from_capture);
        assert!(!String::from_utf8_lossy(&encode(&keep).unwrap()).contains("hide_from_capture"));
        let back: UpdateWindow = decode(&encode(&off).unwrap()).unwrap();
        assert_eq!(back, off);
    }

    #[test]
    fn taskbar_window_parses_screens_and_auto_open() {
        let parse = |extra: &str| {
            let text = format!(
                r#"{{"kind":"plugin-window/v1","id":"strip","title":{{"zh":"条","en":"Strip"}},{extra}}}"#
            );
            TaskbarWindow::of(&decode(text.as_bytes()).unwrap())
        };
        assert_eq!(parse(r#""window":"small""#).unwrap(), None);
        let default = parse(r#""window":"taskbar""#).unwrap().unwrap();
        assert_eq!(default.screens, TaskbarScreens::Primary);
        assert_eq!(default.screen_setting, None);
        assert!(!default.auto_open);
        let all = parse(r#""window":"taskbar","screen":"all","auto_open":true,"screen_setting":"display""#).unwrap().unwrap();
        assert_eq!(all.screens, TaskbarScreens::All);
        assert_eq!(all.screens.as_str(), "all");
        assert_eq!(all.screen_setting.as_deref(), Some("display"));
        assert!(all.auto_open);
        let named = parse(r#""window":"taskbar","screen":"\\\\.\\display2""#).unwrap().unwrap();
        assert_eq!(named.screens, TaskbarScreens::Display(r"\\.\DISPLAY2".into()));
        assert_eq!(named.screens.as_str(), r"\\.\DISPLAY2");
        assert_eq!(named.resolve_screens(None).unwrap(), TaskbarScreens::Display(r"\\.\DISPLAY2".into()));
        assert_eq!(named.resolve_screens(Some(&Json::from("all"))).unwrap(), TaskbarScreens::All);
        assert_eq!(named.resolve_screens(Some(&Json::from("primary"))).unwrap(), TaskbarScreens::Primary);
        for bad in [
            r#""window":"taskbar","screen":"left""#,
            r#""window":"taskbar","screen":"""#,
            r#""window":"taskbar","screen":42"#,
            r#""window":"taskbar","screen":"\\\\.\\DISPLAY0""#,
            r#""window":"taskbar","screen_setting":false"#,
            r#""window":"taskbar","screen_setting":" display""#,
            r#""window":"taskbar","auto_open":"yes""#,
            r#""window":"taskbar","auto_open":1"#,
        ] {
            assert!(parse(bad).unwrap_err().is(Failure::BAD_PARAMS), "{bad}");
        }
    }
}
