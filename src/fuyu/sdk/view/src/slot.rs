use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, Tone, is_default};
use crate::button::Button;
use crate::data::Amount;
use crate::look::IconSource;
use crate::text::{Clock, Span};

/// 打断的档位，决定几家抢同一个地方时谁在前。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// 天气、网速一类。占位置，不亮灯、不弹。
    Ambient,
    /// 正在放的歌、倒计时。
    #[default]
    Active,
    /// 等用户处理：审批、到点的闹钟。
    Urgent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Left,
    #[default]
    Right,
}

/// 收起条上的一项。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<Clock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<Amount>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "is_default")]
    pub level: Level,
    #[serde(default, skip_serializing_if = "is_default")]
    pub side: Side,
    /// 空着时，点它打开插件的页。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// 读屏名字，也是悬停提示。
    pub name: String,
    /// 多少毫秒后自己撤掉，0 用默认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub ttl_ms: u64,
}

/// 岛下面多出的一行：收起条放不下的歌词、待办，选中文字的译文。同一个 id 再放一次就是改它。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// 最多 6 小段，合起来 64 字。
    pub spans: Vec<Span>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub level: Level,
    /// 空着时，点它打开插件的页。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// 多少毫秒后自己撤掉，0 用默认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub ttl_ms: u64,
}

/// 横幅。同一个 id 再放一次就是改它。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Banner {
    pub title: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "is_default")]
    pub level: Level,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
    /// 放得下一根进度条或滑条时用，例如音量。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Box<Node>>,
    /// 点横幅本身。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// 多少毫秒后自己收走，0 用默认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub ttl_ms: u64,
}
