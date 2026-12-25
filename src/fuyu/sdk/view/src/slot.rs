use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, Tone, is_default};
use crate::button::Button;
use crate::data::Amount;
use crate::look::IconSource;
use crate::text::{Clock, Span};
use crate::timed::{Playhead, SungLook, TimedFill, TimedLine};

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

/// 跟着进度走的一句。暂停、拖动、换速度、换句时重新放一次，中间主程序自己推。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sung {
    /// `until` 要填。没有逐词的起止时整句按匀速走。
    pub line: TimedLine,
    /// 收起条上不接活数据，`Playhead::Live` 当作没开始。
    pub playhead: Playhead,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill: TimedFill,
    #[serde(default, skip_serializing_if = "is_default")]
    pub look: SungLook,
}

/// 收起条上的一项。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: String,
    /// 正在唱的一句：主程序按进度逐字点亮，长句跟着唱到的地方滚。`text` 仍要填同一句，给读屏念和量宽用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sung: Option<Sung>,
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
    /// 默认放到收起条中间，`side` 不认。用户自己摆过位置的照用户的。
    #[serde(default, skip_serializing_if = "is_default")]
    pub center: bool,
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

/// 悬停卡：鼠标停在收起的岛上时，岛往下长出的一张小卡。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hover {
    /// 一行。
    pub title: String,
    /// 标题下面的一行说明。
    #[serde(default, skip_serializing_if = "is_default")]
    pub body: String,
    /// 标题后面的小字，例如未读数。
    #[serde(default, skip_serializing_if = "is_default")]
    pub badge: String,
    /// 封面，写法和 [`crate::Image::asset`] 一样。有它就不画 `icon`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub cover: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconSource>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// `Urgent` 排在别家前面，默认只急 30 秒，之后按平常的排。
    #[serde(default, skip_serializing_if = "is_default")]
    pub level: Level,
    /// 最多 2 个。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
    /// 点卡片本身。空着时打开插件的页。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
    /// `Urgent` 急多少毫秒，最长 5 分钟，0 用默认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub urgent_ms: u64,
}
