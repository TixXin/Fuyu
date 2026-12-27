use fuyu_api::{Failure, Json, PointEntry};

use crate::WindowKind;

/// 工作区的四条边。坐标从左上角起算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EdgeSide {
    /// 上边。
    Top,
    /// 下边。
    Bottom,
    /// 左边。
    Left,
    /// 右边。
    Right,
}

/// 小窗清单中的 edge。窗口覆盖工作区，不向系统申请预留空间。
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct EdgeWindow {
    /// 贴哪一边。
    pub side: EdgeSide,
    /// 横条的高或竖栏的宽，1 到 1024 个逻辑像素。
    pub thickness: u32,
    /// 沿边的长度，1 到 16384 个逻辑像素。指定后居中，省略就铺满。
    pub length: Option<u32>,
    /// screen/v1 的显示器 id。省略或填 primary 都选主屏。
    pub display: Option<String>,
    /// 鼠标移开后暂收，靠近原来的边段再展开。默认关闭。暂收时窗口仍算打开。
    pub auto_hide: bool,
    /// 允许从朝向桌面的内沿拖动厚度。默认关闭。只在当前窗口实例内保留。
    pub resizable: bool,
}

fn invalid(reason: impl Into<String>) -> Failure {
    Failure::new(Failure::BAD_PARAMS, reason.into())
}

fn dimension(value: &Json, key: &str, max: u32) -> Result<u32, Failure> {
    value.as_f64()
        .filter(|n| (1.0..=f64::from(max)).contains(n) && n.fract() == 0.0)
        .map(|n| n as u32)
        .ok_or_else(|| invalid(format!("edge.{key} must be an integer from 1 to {max}")))
}

impl EdgeWindow {
    /// 从 plugin-window/v1 读取贴边声明。没写 edge 时返回 Ok(None)，写错时拒绝打开。
    pub fn of(point: &PointEntry) -> Result<Option<Self>, Failure> {
        let Some(value) = point.extra.get("edge") else { return Ok(None) };
        if WindowKind::of(point) != Some(WindowKind::Small) {
            return Err(invalid("edge requires window = small"));
        }
        for key in ["at", "at_setting", "x", "y", "width", "height", "beside"] {
            if point.extra.contains_key(key) {
                return Err(invalid(format!("edge controls placement and size, remove {key}")));
            }
        }
        if point.extra.get("remember").is_some_and(|v| v.as_bool() != Some(false)) {
            return Err(invalid("edge cannot remember a free position"));
        }
        let object = value.as_object().ok_or_else(|| invalid("edge must be an object"))?;
        for key in object.keys() {
            if !matches!(key.as_str(), "side" | "thickness" | "length" | "display" | "auto_hide" | "resizable") {
                return Err(invalid(format!("unknown edge field: {key}")));
            }
        }
        let side = match object.get("side").and_then(Json::as_str) {
            Some("top") => EdgeSide::Top,
            Some("bottom") => EdgeSide::Bottom,
            Some("left") => EdgeSide::Left,
            Some("right") => EdgeSide::Right,
            _ => return Err(invalid("edge.side must be top, bottom, left or right")),
        };
        let thickness = object.get("thickness").ok_or_else(|| invalid("edge.thickness is required"))?;
        let thickness = dimension(thickness, "thickness", 1024)?;
        let length = object.get("length").map(|v| dimension(v, "length", 16384)).transpose()?;
        let display = match object.get("display") {
            None => None,
            Some(value) => {
                let id = value.as_str()
                    .filter(|id| !id.is_empty() && id.len() <= 512 && *id == id.trim() && !id.contains(char::is_control))
                    .ok_or_else(|| invalid("edge.display must be primary or a screen/v1 display id"))?;
                Some(id.to_owned())
            }
        };
        let flag = |key: &str| match object.get(key) {
            None => Ok(false),
            Some(value) => value.as_bool().ok_or_else(|| invalid(format!("edge.{key} must be a boolean"))),
        };
        Ok(Some(Self {
            side, thickness, length, display,
            auto_hide: flag("auto_hide")?,
            resizable: flag("resizable")?,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_api::decode;

    fn parse(extra: &str) -> Result<Option<EdgeWindow>, Failure> {
        let json = format!(r#"{{"kind":"plugin-window/v1","id":"bar","title":{{"zh":"条","en":"Bar"}},{extra}}}"#);
        EdgeWindow::of(&decode(json.as_bytes()).unwrap())
    }

    #[test]
    fn ordinary_windows_stay_ordinary_and_edge_is_flattened() {
        assert_eq!(parse(r#""window":"small","width":240"#).unwrap(), None);
        let bar = parse(r#""window":"small","edge":{"side":"bottom","thickness":36}"#).unwrap().unwrap();
        assert!(!bar.auto_hide);
        assert!(!bar.resizable);
        assert_eq!((bar.side, bar.thickness, bar.length, bar.display), (EdgeSide::Bottom, 36, None, None));
        let bar = parse(r#""window":"small","remember":false,"edge":{"side":"left","thickness":64.0,"length":500,"display":"42"}"#).unwrap().unwrap();
        assert_eq!((bar.length, bar.display.as_deref()), (Some(500), Some("42")));
        for enabled in [false, true] {
            let input = format!(r#""window":"small","edge":{{"side":"right","thickness":40,"auto_hide":{enabled}}}"#);
            let bar = parse(&input).unwrap().unwrap();
            assert_eq!((bar.auto_hide, bar.resizable), (enabled, false));
            for resizable in [false, true] {
                let input = format!(r#""window":"small","edge":{{"side":"right","thickness":40,"auto_hide":{enabled},"resizable":{resizable}}}"#);
                let bar = parse(&input).unwrap().unwrap();
                assert_eq!((bar.auto_hide, bar.resizable), (enabled, resizable));
            }
        }
    }

    #[test]
    fn invalid_windows_never_fall_back_to_ordinary_geometry() {
        for fields in [
            r#""window":"side""#, r#""window":"normal""#, r#""window":"popup""#, r#""window":"taskbar""#,
            r#""window":"small","x":0"#, r#""window":"small","width":42"#, r#""window":"small","remember":true"#,
            r#""window":"small","at_setting":"place""#, r#""window":"small","beside":"main""#,
        ] {
            let input = format!(r#"{fields},"edge":{{"side":"left","thickness":40}}"#);
            assert!(parse(&input).unwrap_err().is(Failure::BAD_PARAMS), "{fields}");
        }
        for edge in [
            "null", "[]", "{}", r#"{"side":"up","thickness":32}"#, r#"{"side":"right"}"#,
            r#"{"side":"top","thickness":"32"}"#, r#"{"side":"top","thickness":0}"#,
            r#"{"side":"top","thickness":1025}"#, r#"{"side":"top","thickness":1.1}"#,
            r#"{"side":"top","thickness":1,"length":null}"#, r#"{"side":"top","thickness":1,"length":16385}"#,
            r#"{"side":"top","thickness":1,"display":42}"#, r#"{"side":"top","thickness":1,"display":" "}"#,
            r#"{"side":"top","thickness":1,"display":null}"#, r#"{"side":"top","thickness":1,"reserve":true}"#,
            r#"{"side":"left","thickness":40,"auto_hide":null}"#, r#"{"side":"left","thickness":40,"auto_hide":"true"}"#,
            r#"{"side":"left","thickness":40,"auto_hide":1}"#, r#"{"side":"left","thickness":40,"auto_hide":{}}"#,
            r#"{"side":"top","thickness":1,"resizable":null}"#, r#"{"side":"top","thickness":1,"resizable":"true"}"#,
            r#"{"side":"top","thickness":1,"resizable":1}"#, r#"{"side":"top","thickness":1,"resizable":[]}"#,
        ] {
            let input = format!(r#""window":"small","edge":{edge}"#);
            assert!(parse(&input).unwrap_err().is(Failure::BAD_PARAMS), "{edge}");
        }
    }
}
