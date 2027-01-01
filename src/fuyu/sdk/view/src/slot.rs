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
#[non_exhaustive]
pub enum Level {
    /// 天气、网速一类。占位置，不亮灯、不弹。
    Ambient,
    /// 正在放的歌、倒计时。
    #[default]
    Active,
    /// 等用户处理：审批、到点的闹钟。
    Urgent,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Side {
    Left,
    #[default]
    Right,
    #[serde(other)]
    Unknown,
}

/// 跟着进度走的一句。暂停、拖动、换速度、换句时重新放一次，中间主程序自己推。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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

impl Sung {
    pub fn new(line: TimedLine, playhead: Playhead) -> Self {
        Self { line, playhead, fill: Default::default(), look: Default::default() }
    }
}

crate::setters!(Sung { with_playhead => playhead: Playhead, with_fill => fill: TimedFill, with_look => look: SungLook });

/// 收起条上的一项。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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

impl Trail {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Trail {
    with_icon => icon: Option<IconSource>,
    with_text => text: String,
    with_sung => sung: Option<Sung>,
    with_time => time: Option<Clock>,
    with_progress => progress: Option<Amount>,
    with_tone => tone: Tone,
    with_level => level: Level,
    with_side => side: Side,
    with_center => center: bool,
    with_on => on: Action,
    with_name => name: String,
    with_ttl_ms => ttl_ms: u64,
});

/// 岛下面多出的一行：收起条放不下的歌词、待办，选中文字的译文。同一个 id 再放一次就是改它。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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

impl Line {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Line {
    with_spans => spans: Vec<Span>,
    with_icon => icon: Option<IconSource>,
    with_level => level: Level,
    with_on => on: Action,
    with_ttl_ms => ttl_ms: u64,
});

/// 横幅。同一个 id 再放一次就是改它。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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
    /// 这件事什么时候到期，毫秒时间戳，0 是没有期限。只给一直等着用户的横幅用：
    /// 最后两分钟岛里的水位会慢慢涨上来。到期后要做什么仍由插件自己管。
    #[serde(default, skip_serializing_if = "is_default")]
    pub expires_ms: u64,
    /// 这是用户刚动手的结果（译文、复制好了），想直接出现在鼠标旁边。
    /// 只对没有按钮和内容的横幅有用；用户刚才没在操作，或给这类提醒另选了样子时，照选的样子出来。
    #[serde(default, skip_serializing_if = "is_default")]
    pub near_pointer: bool,
    /// 这件事在哪个窗口里等着用户：`windows/v1` 的窗口编号，0 是没有或认不准。
    /// 用户给这类提醒选了「贴在窗口上」时，提醒贴到那个窗口上，点了就过去。只对一直等着用户的横幅有用。
    #[serde(default, skip_serializing_if = "is_default")]
    pub window: u64,
}

impl Banner {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Banner {
    with_title => title: String,
    with_body => body: String,
    with_icon => icon: Option<IconSource>,
    with_tone => tone: Tone,
    with_level => level: Level,
    with_buttons => buttons: Vec<Button>,
    with_content => content: Option<Box<Node>>,
    with_on => on: Action,
    with_ttl_ms => ttl_ms: u64,
    with_expires_ms => expires_ms: u64,
    with_near_pointer => near_pointer: bool,
    with_window => window: u64,
});

/// 悬停卡：鼠标停在收起的岛上时，岛往下长出的一张小卡。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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

impl Hover {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Hover {
    with_title => title: String,
    with_body => body: String,
    with_badge => badge: String,
    with_cover => cover: String,
    with_icon => icon: Option<IconSource>,
    with_tone => tone: Tone,
    with_level => level: Level,
    with_buttons => buttons: Vec<Button>,
    with_on => on: Action,
    with_urgent_ms => urgent_ms: u64,
});
