use serde::{Deserialize, Serialize};

use crate::base::is_default;

/// 一段动画最长多少毫秒，超过的按这个算。
pub const MOTION_MILLIS: u16 = 600;
/// 延迟和错开合计最多多少毫秒。
pub const MOTION_WAIT: u16 = 400;

/// 动画的一头：多透明，离原位多远。没写就是原样。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Pose {
    /// 0 看不见，1 完全显示。
    pub opacity: f32,
    /// 往右多少。
    pub x: f32,
    /// 往下多少。
    pub y: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Self { opacity: 1.0, x: 0.0, y: 0.0 }
    }
}

impl Pose {
    /// 看不见，位置不动。
    pub const fn hidden() -> Self {
        Self { opacity: 0.0, x: 0.0, y: 0.0 }
    }

    pub const fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// 离原位多远，往右、往下是正数。
    pub const fn shifted(mut self, x: f32, y: f32) -> Self {
        self.x = x;
        self.y = y;
        self
    }
}

/// 快慢怎么变。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Curve {
    /// 先快后慢，进场用它。
    #[default]
    Out,
    /// 两头慢中间快。
    InOut,
    /// 匀速。
    Linear,
    /// 三次贝塞尔的两个控制点：x1、y1、x2、y2，和 CSS 的 `cubic-bezier` 一样。
    Bezier((f32, f32, f32, f32)),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

/// 一直循环的明暗，例如呼吸灯。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Pulse {
    /// 最暗的时候多透明。
    pub lowest: f32,
    /// 一来一回多少毫秒，最短 400。
    pub millis: u16,
}

/// 一块怎么出现、怎么消失。插件只说从哪到哪，每一帧由主程序画。
///
/// 开了减少动态效果就直接到终点。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Motion {
    /// 从这个样子进场。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enter: Option<Pose>,
    /// 走的时候变成这个样子再消失。那一块要写 `key`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leave: Option<Pose>,
    /// 多少毫秒，0 用主程序平常的，最多 600。
    #[serde(skip_serializing_if = "is_default")]
    pub millis: u16,
    /// 等多久再进场。
    #[serde(skip_serializing_if = "is_default")]
    pub delay: u16,
    /// 里面的东西一个接一个进场，每个隔多少毫秒。整块自己就不动了。
    #[serde(skip_serializing_if = "is_default")]
    pub stagger: u16,
    #[serde(skip_serializing_if = "is_default")]
    pub curve: Curve,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pulse: Option<Pulse>,
}

impl Motion {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从 `from` 进场。
    pub fn enter(from: Pose) -> Self {
        Self { enter: Some(from), ..Self::default() }
    }

    /// 走的时候变成 `to`。
    pub fn leave(mut self, to: Pose) -> Self {
        self.leave = Some(to);
        self
    }

    pub fn millis(mut self, millis: u16) -> Self {
        self.millis = millis;
        self
    }

    pub fn delay(mut self, millis: u16) -> Self {
        self.delay = millis;
        self
    }

    pub fn stagger(mut self, millis: u16) -> Self {
        self.stagger = millis;
        self
    }

    pub fn curve(mut self, curve: Curve) -> Self {
        self.curve = curve;
        self
    }

    /// 一直明暗交替。首页组件、桌面卡片、横幅和托盘卡里不动，看不见时也停。
    pub fn pulse(mut self, lowest: f32, millis: u16) -> Self {
        self.pulse = Some(Pulse { lowest, millis });
        self
    }
}
