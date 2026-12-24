use serde::{Deserialize, Serialize};

use crate::base::{Action, Size, Tone, is_default};

/// 一个词从几毫秒唱到几毫秒。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TimedWord {
    pub text: String,
    pub from: u64,
    pub until: u64,
}

pub fn timed_word(text: impl Into<String>, from: u64, until: u64) -> TimedWord {
    TimedWord { text: text.into(), from, until }
}

/// 一行字，时间都从头算起，单位毫秒。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
pub enum Playhead {
    /// 停在第几毫秒。
    At(u64),
    /// 在走：`at` 这个时刻（`cx.now_ms()`）是第 `millis` 毫秒，`rate` 是倍速。
    /// 之后主程序自己推，插件只在播放、暂停、拖动时重画。
    Walking { millis: u64, at: u64, rate: f64 },
    /// 绑一路活数据。
    Live(String),
}

/// 一个字怎么亮起来。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TimedFill {
    /// 连续地扫过去。
    #[default]
    Smooth,
    /// 一个词一个词亮。
    Words,
    /// 整行一起亮。
    Whole,
}

/// 现在是哪一段，[`TimedText::on_now`] 带回来的值。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TimedNow {
    /// 还没开始。
    Before,
    /// 第几行（按开始时间排好后从 0 数）。
    Line(usize),
    /// 间奏。
    Gap,
    /// 唱完了。
    Over,
}

/// 跟着进度走的字：歌词、字幕。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
