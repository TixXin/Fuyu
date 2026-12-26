use serde::{Deserialize, Serialize};

use crate::base::{Action, Size, Tone, is_default};

/// 一个词从几毫秒唱到几毫秒。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimedWord {
    pub text: String,
    pub from: u64,
    pub until: u64,
}

impl TimedWord {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(TimedWord { with_text => text: String, with_from => from: u64 });

pub fn timed_word(text: impl Into<String>, from: u64, until: u64) -> TimedWord {
    TimedWord { text: text.into(), from, until }
}

/// 一行字，时间都从头算起，单位毫秒。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimedLine {
    pub from: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: String,
    /// 逐词的起止。填了的话这一行的字就是它们拼起来的。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<TimedWord>,
    /// 下面的一行译文。
    #[serde(default, skip_serializing_if = "is_default")]
    pub translation: String,
}

impl TimedLine {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(TimedLine { with_from => from: u64, with_text => text: String, with_words => words: Vec<TimedWord> });

pub fn timed_line(from: u64, text: impl Into<String>) -> TimedLine {
    TimedLine { from, text: text.into(), ..TimedLine::default() }
}

impl TimedLine {
    /// 按逐词的起止造一行。
    pub fn of_words(words: impl IntoIterator<Item = TimedWord>) -> Self {
        let words: Vec<TimedWord> = words.into_iter().collect();
        let text = words.iter().map(|word| word.text.as_str()).collect();
        let from = words.first().map_or(0, |word| word.from);
        let until = words.last().map(|word| word.until);
        Self { from, until, text, words, translation: String::new() }
    }

    pub fn until(mut self, until: u64) -> Self {
        self.until = Some(until);
        self
    }

    pub fn translation(mut self, translation: impl Into<String>) -> Self {
        self.translation = translation.into();
        self
    }
}

/// 现在唱到哪。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Playhead {
    /// 停在第几毫秒。
    At(u64),
    /// 在走：`at` 这个时刻（`cx.now_ms()`）是第 `millis` 毫秒，`rate` 是倍速。
    /// 之后主程序自己推，插件只在播放、暂停、拖动时重画。
    #[non_exhaustive]
    Walking { millis: u64, at: u64, rate: f64 },
    /// 绑一路活数据。
    Live(String),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

impl Playhead {
    pub fn walking(millis: u64, at: u64, rate: f64) -> Self {
        Self::Walking { millis, at, rate }
    }
}

/// 一个字怎么亮起来。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum TimedFill {
    /// 连续地扫过去。
    #[default]
    Smooth,
    /// 一个词一个词亮。
    Words,
    /// 整行一起亮。
    Whole,
    #[serde(other)]
    Unknown,
}

/// 走字自己的样子。页面上的走字（[`TimedText::look`]）和收起条上的那一句
/// （[`Sung::look`](crate::Sung::look)）都认它，别的字不认。全是默认值时照主题画。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SungLook {
    /// 唱过的字的颜色，`0xRRGGBB`。和底色太近时主程序保住色相、调深浅，深浅底都看得清。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    /// 从这张图里取唱过的字的颜色，写法同 [`IconSource::Asset`](crate::IconSource::Asset) 的位图。
    /// `color` 填了听 `color` 的；图没有鲜艳的颜色或读不出时照 `tone`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub cover: String,
    /// 没唱到的字按正文颜色的百分之几画，15 到 80，超出的收到两头。0 是默认的淡色。高对比度下不认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub dim: u8,
    /// 唱过的字带一圈柔光。
    #[serde(default, skip_serializing_if = "is_default")]
    pub glow: bool,
    /// 一行放不下时不跟着唱到的地方滚。
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_follow: bool,
}

impl SungLook {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(SungLook { with_color => color: Option<u32>, with_no_follow => no_follow: bool });

pub fn sung_look() -> SungLook {
    SungLook::default()
}

impl SungLook {
    pub fn color(mut self, color: u32) -> Self {
        self.color = Some(color);
        self
    }

    pub fn cover(mut self, picture: impl Into<String>) -> Self {
        self.cover = picture.into();
        self
    }

    pub fn dim(mut self, percent: u8) -> Self {
        self.dim = percent;
        self
    }

    pub fn glow(mut self, glow: bool) -> Self {
        self.glow = glow;
        self
    }

    pub fn follow(mut self, follow: bool) -> Self {
        self.no_follow = !follow;
        self
    }
}

/// 现在是哪一段，[`TimedText::on_now`] 带回来的值。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum TimedNow {
    /// 还没开始。
    Before,
    /// 第几行（按开始时间排好后从 0 数）。
    Line(usize),
    /// 间奏。
    Gap,
    /// 唱完了。
    Over,
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "crate::unknown")] ()),
}

/// 跟着进度走的字：歌词、字幕。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimedText {
    /// 读屏名字，必须填。
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<TimedLine>,
    pub playhead: Playhead,
    /// 字整体晚多少毫秒，负的是提早。
    #[serde(default, skip_serializing_if = "is_default")]
    pub offset: i64,
    /// 0 是只画当前一行，大于 0 是滚动的几行。
    #[serde(default, skip_serializing_if = "is_default")]
    pub rows: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill: TimedFill,
    /// 没给逐词时间的行也按匀速扫。
    #[serde(default, skip_serializing_if = "is_default")]
    pub even: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "is_default")]
    pub center: bool,
    /// 颜色、暗度、发光、跟不跟着滚。
    #[serde(default, skip_serializing_if = "is_default")]
    pub look: SungLook,
    /// 不画译文。
    #[serde(default, skip_serializing_if = "is_default")]
    pub untranslated: bool,
    /// 还没开始和唱完时显示的话。
    #[serde(default, skip_serializing_if = "is_default")]
    pub lead: String,
    /// 换了一段：值是 [`TimedNow`]。只在画着这块时发。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_now: Action,
    /// 点了一行：值是那一行开始的毫秒数。填了才能点和翻看。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_pick: Action,
}

impl TimedText {
    pub fn new(name: String, playhead: Playhead) -> Self {
        Self {
            name,
            playhead,
            lines: Default::default(),
            offset: Default::default(),
            rows: Default::default(),
            fill: Default::default(),
            even: Default::default(),
            size: Default::default(),
            tone: Default::default(),
            center: Default::default(),
            look: Default::default(),
            untranslated: Default::default(),
            lead: Default::default(),
            on_now: Default::default(),
            on_pick: Default::default(),
        }
    }
}

crate::setters!(TimedText { with_lines => lines: Vec<TimedLine> });

pub fn timed_text(name: impl Into<String>, lines: impl IntoIterator<Item = TimedLine>, playhead: Playhead) -> TimedText {
    TimedText {
        name: name.into(),
        lines: lines.into_iter().collect(),
        playhead,
        offset: 0,
        rows: 0,
        fill: TimedFill::default(),
        even: false,
        size: Size::default(),
        tone: Tone::default(),
        center: false,
        look: SungLook::default(),
        untranslated: false,
        lead: String::new(),
        on_now: Action::default(),
        on_pick: Action::default(),
    }
}

impl TimedText {
    pub fn offset(mut self, millis: i64) -> Self {
        self.offset = millis;
        self
    }

    /// 滚动的几行，最多 21。
    pub fn rows(mut self, rows: u8) -> Self {
        self.rows = rows;
        self
    }

    pub fn fill(mut self, fill: TimedFill) -> Self {
        self.fill = fill;
        self
    }

    pub fn even(mut self) -> Self {
        self.even = true;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn center(mut self) -> Self {
        self.center = true;
        self
    }

    pub fn look(mut self, look: SungLook) -> Self {
        self.look = look;
        self
    }

    pub fn untranslated(mut self) -> Self {
        self.untranslated = true;
        self
    }

    pub fn lead(mut self, lead: impl Into<String>) -> Self {
        self.lead = lead.into();
        self
    }

    pub fn on_now<T: Serialize>(mut self, act: T) -> Self {
        self.on_now = Action::of(&act);
        self
    }

    pub fn on_pick<T: Serialize>(mut self, act: T) -> Self {
        self.on_pick = Action::of(&act);
        self
    }
}
