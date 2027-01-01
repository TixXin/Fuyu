use std::collections::BTreeMap;

use fuyu_api::{SmallMap, Surface, ViewFrame};
use serde::de::DeserializeOwned;
use serde_json::Value;

const MAX_HIDDEN_FRAMES: usize = 128;

/// 画界面时读得到的东西。
#[derive(Debug, Default)]
pub struct Env {
    pub(crate) settings: BTreeMap<String, Value>,
    pub(crate) changed_keys: Vec<String>,
    pub(crate) locale: String,
    pub(crate) data_dir: String,
    pub(crate) system: String,
    pub(crate) view_nodes: Vec<String>,
    pub(crate) view_features: Vec<String>,
    pub(crate) texts: SmallMap<String, String>,
    pub(crate) frames: SmallMap<Surface, (u64, ViewFrame)>,
    pub(crate) frame_order: u64,
    pub(crate) current: Option<Surface>,
    pub(crate) visible: SmallMap<Surface, ()>,
    pub(crate) clock: crate::clock::Clock,
}

impl Env {
    /// 主程序明确支持这个节点。节点名见 fuyu_view::Node::KINDS。
    pub fn supports_node(&self, kind: &str) -> bool {
        self.view_nodes.iter().any(|known| known == kind)
    }

    /// 主程序明确支持这个界面特性，例如 `color`。名字见 fuyu_view::FEATURES。
    pub fn supports_feature(&self, name: &str) -> bool {
        self.view_features.iter().any(|known| known == name)
    }

    /// 老主程序不能画这个节点时，改画备用内容。
    pub fn node_or(&self, node: impl Into<crate::Node>, fallback: impl FnOnce() -> crate::Node) -> crate::Node {
        let node = node.into();
        if self.supports_node(node.kind()) { node } else { fallback() }
    }

    /// 一条文案。没有这一条就把键显示出来，一眼看得出漏了。
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.texts.get(key).map_or(key, String::as_str)
    }

    /// 带占位的文案：`{name}` 换成给的值。
    pub fn tf(&self, key: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
        values.iter().fold(self.t(key).to_owned(), |text, (name, value)| text.replace(&format!("{{{name}}}"), &value.to_string()))
    }

    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// 兼容旧代码。没有或类型不对时是 `T` 的默认值。新代码请用 [`Env::try_setting`]。
    pub fn setting<T: DeserializeOwned + Default>(&self, key: &str) -> T {
        self.try_setting(key).ok().flatten().unwrap_or_default()
    }

    /// 当前普通设置的快照，含默认值。
    pub fn settings(&self) -> &BTreeMap<String, Value> {
        &self.settings
    }

    /// 在 settings_changed 里取新增、删除和变值的键。回调结束后清空。
    pub fn changed_settings(&self) -> &[String] {
        &self.changed_keys
    }

    pub fn setting_changed(&self, key: &str) -> bool {
        self.changed_keys.iter().any(|item| item == key)
    }

    /// 现在的毫秒时刻（UTC）。
    pub fn now_ms(&self) -> u64 {
        self.time().unix_ms
    }

    /// 本地比 UTC 快几分钟。收到 timer/v1 的 clock 事件或 now 答复时更新。
    /// 没订阅时，改时区和跨夏令时后它还是旧的。只是把时间显示出来的，用 `time_text(Clock::at(…))`：
    /// 主程序按系统的时区和 12 / 24 小时制画，不用插件算。
    pub fn utc_offset_minutes(&self) -> i32 {
        self.clock.minutes()
    }

    /// 一次读出 UTC、本地时间和偏移量。
    pub fn time(&self) -> crate::Time {
        self.clock.time()
    }

    /// 本地时间的毫秒数，早于 1970 年时返回零。
    pub fn local_ms(&self) -> u64 {
        let time = self.time();
        time.unix_ms.saturating_add_signed(i64::from(time.utc_offset_minutes) * 60_000)
    }

    /// 插件自己的数据目录。
    pub fn data_dir(&self) -> &str {
        &self.data_dir
    }

    /// 跑在什么系统上：`windows` 或 `macos`。
    pub fn system(&self) -> &str {
        &self.system
    }

    /// 把一个全局快捷键（清单里的 `key`、`hotkey/v1` 登记的）写成这个系统的样子，放进句子里用：
    /// `Ctrl+Shift+1` 在 Mac 上是 `⌃⇧1`，在别的系统上原样。按钮和菜单的快捷键不用换，主程序会画。
    pub fn shortcut(&self, keys: &str) -> String {
        if self.system == "macos" { crate::keys::on_mac(keys) } else { keys.to_owned() }
    }

    pub(crate) fn remember_frame(&mut self, surface: &Surface, frame: ViewFrame) {
        self.frame_order += 1;
        if let Some(saved) = self.frames.get_mut(surface) {
            *saved = (self.frame_order, frame);
            return;
        }
        if self.frames.entries().len() >= MAX_HIDDEN_FRAMES && self.visible.get(surface).is_none() {
            let mut hidden = 0;
            let oldest = self.frames.entries().iter()
                .filter(|(key, _)| self.visible.get(key).is_none())
                .inspect(|_| hidden += 1)
                .min_by_key(|(_, (order, _))| *order)
                .filter(|_| hidden >= MAX_HIDDEN_FRAMES)
                .map(|(key, _)| key.clone());
            if let Some(key) = oldest {
                self.frames.remove(&key);
            }
        }
        self.frames.insert(surface.clone(), (self.frame_order, frame));
    }

    pub(crate) fn clear_surfaces(&mut self) {
        self.frames = SmallMap::default();
        self.frame_order = 0;
        self.visible = SmallMap::default();
    }

    /// 当前界面最近一次渲染的尺寸、亮暗和组件信息。隐藏回调还能读到这一帧，回调结束后清除。
    /// 主程序未通知显示的界面只保留最近渲染的若干帧，不挤掉可见界面的帧。
    /// 没收到首帧时，或在命令、订阅、延迟动作等没有当前界面的回调里，宽高为零，浅色，无组件信息。
    pub fn frame(&self) -> ViewFrame {
        self.current.as_ref().and_then(|surface| self.frames.get(surface))
            .map(|(_, frame)| frame.clone()).unwrap_or_default()
    }

    pub fn widget_instance(&self) -> Option<&str> {
        self.current.as_ref()?.instance.as_deref()
    }

    pub fn is_visible(&self, surface: &Surface) -> bool {
        self.visible.get(surface).is_some() || (surface.instance.is_none() && self.visible.entries().iter().any(|(one, _)| one.point == surface.point && one.id == surface.id))
    }
}
