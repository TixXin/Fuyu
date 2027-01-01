use serde::{Deserialize, Serialize};

use crate::base::{Color, Size, Tone, is_default};
use crate::text::Clock;

/// 大数字显示什么。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Figure {
    Text(String),
    Time(Clock),
    /// 绑一路活数据，跟着变。
    Live(String),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Delta {
    pub text: String,
    pub tone: Tone,
}

impl Delta {
    pub const fn new(text: String, tone: Tone) -> Self {
        Self { text, tone }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Metric {
    pub value: Figure,
    #[serde(default, skip_serializing_if = "is_default")]
    pub unit: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub caption: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<Delta>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl Metric {
    pub fn new(value: Figure) -> Self {
        Self {
            value,
            unit: Default::default(),
            caption: Default::default(),
            delta: None,
            size: Default::default(),
            tone: Default::default(),
            color: None,
        }
    }
}

crate::setters!(Metric { with_delta => delta: Option<Delta> });

pub fn metric(value: impl ToString) -> Metric {
    Metric::of(Figure::Text(value.to_string()))
}

impl Metric {
    pub fn of(value: Figure) -> Self {
        Self { value, unit: String::new(), caption: String::new(), delta: None, size: Size::default(), tone: Tone::default(), color: None }
    }

    /// 自己的颜色，填了就不看语气。
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn caption(mut self, caption: impl Into<String>) -> Self {
        self.caption = caption.into();
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

/// 进度走到哪。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Amount {
    /// 0 到 1。
    Value(f64),
    /// 从 `from` 走到 `until`（毫秒时刻），主程序自己走。
    #[non_exhaustive]
    Span { from: u64, until: u64 },
    /// 绑一路活数据。
    Live(String),
    #[serde(untagged)]
    Unknown(serde_json::Value),
}

impl Amount {
    pub fn span(from: u64, until: u64) -> Self {
        Self::Span { from, until }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ProgressStyle {
    #[default]
    Bar,
    Ring,
    /// 一小格一小格。
    Cells(u8),
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "crate::unknown")] ()),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Progress {
    pub amount: Amount,
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: ProgressStyle,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// 到多少（0 到 1）换成哪种语气，从小到大写。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<(f64, Tone)>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Size,
    /// 读屏名字，也可以显示在旁边。
    pub name: String,
    /// 圆环中间放的字或时间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Figure>,
}

impl Progress {
    pub fn new(amount: Amount, name: String) -> Self {
        Self {
            amount,
            name,
            style: Default::default(),
            tone: Default::default(),
            color: None,
            steps: Default::default(),
            size: Default::default(),
            center: None,
        }
    }
}

crate::setters!(Progress { with_style => style: ProgressStyle, with_steps => steps: Vec<(f64, Tone)> });

pub fn progress(name: impl Into<String>, amount: Amount) -> Progress {
    Progress { amount, name: name.into(), style: ProgressStyle::default(), tone: Tone::default(), color: None, steps: Vec::new(), size: Size::default(), center: None }
}

impl Progress {
    /// 自己的颜色，填了就不看语气。
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn ring(mut self) -> Self {
        self.style = ProgressStyle::Ring;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn center(mut self, figure: Figure) -> Self {
        self.center = Some(figure);
        self
    }
}
