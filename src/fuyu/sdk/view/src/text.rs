use serde::{Deserialize, Serialize};

use crate::base::{Color, Size, Tone, is_default};

/// 一小段字。链接填网址，点了由主程序打开。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Span {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub bold: bool,
    /// 搜索命中一类的高亮。
    #[serde(default, skip_serializing_if = "is_default")]
    pub mark: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub link: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl Span {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn mark(mut self) -> Self {
        self.mark = true;
        self
    }

    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.link = url.into();
        self
    }

    /// 自己的颜色，填了就不看语气。
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

/// 文字。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Text {
    pub spans: Vec<Span>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    /// 最多几行，0 是不限。超出的部分由主程序省略。
    #[serde(default, skip_serializing_if = "is_default")]
    pub lines: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub selectable: bool,
    /// 占掉同一排里剩下的地方。
    #[serde(default, skip_serializing_if = "is_default")]
    pub grow: bool,
}

impl Text {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Text { with_spans => spans: Vec<Span>, with_selectable => selectable: bool });

pub fn text(content: impl Into<String>) -> Text {
    Text { spans: vec![Span::new(content)], ..Text::default() }
}

impl Text {
    pub fn rich(spans: impl IntoIterator<Item = Span>) -> Self {
        Self { spans: spans.into_iter().collect(), ..Self::default() }
    }

    /// 自己的颜色，填了就不看语气。
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn dim(self) -> Self {
        self.tone(Tone::Dim)
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn lines(mut self, lines: u8) -> Self {
        self.lines = lines;
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    /// 全部小段接起来的字。
    pub fn plain(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }
}

/// 会自己走的时间。时刻都是从 1970 年起的毫秒数，主程序自己走字，插件不用醒。
/// 几点几分按用户系统的 12 / 24 小时制写；时区空着时跟系统的时区和夏令时走。
/// 系统里改了这两项，已经显示的字大约 10 秒内跟着变。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Clock {
    /// 离这个时刻还有多久。
    Countdown(u64),
    /// 从这个时刻起过了多久。
    Elapsed(u64),
    /// 这个时刻是多久以前。
    Ago(u64),
    /// 这个时刻是几点；时区空着用本机的。
    #[non_exhaustive]
    At { at: u64, #[serde(default, skip_serializing_if = "String::is_empty")] zone: String },
    /// 现在几点。
    #[non_exhaustive]
    Now { #[serde(default, skip_serializing_if = "String::is_empty")] zone: String },
    /// 停着的一段时长，毫秒。
    Held(u64),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

impl Clock {
    pub fn at(at: u64, zone: String) -> Self {
        Self::At { at, zone }
    }

    pub fn now(zone: String) -> Self {
        Self::Now { zone }
    }
}

/// 走字的文字。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimeText {
    pub clock: Clock,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl TimeText {
    pub fn new(clock: Clock) -> Self {
        Self { clock, size: Default::default(), tone: Default::default(), color: None }
    }
}

pub fn time_text(clock: Clock) -> TimeText {
    TimeText { clock, size: Size::default(), tone: Tone::default(), color: None }
}

impl TimeText {
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// 自己的颜色，填了就不看语气。
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}
