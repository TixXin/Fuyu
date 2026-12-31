use serde::{Deserialize, Serialize};

use crate::base::{Action, Color, Tone, is_default};
use crate::calendar::WeekStart;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ChartKind {
    #[default]
    Line,
    Area,
    Bars,
    /// 迷你线：没有坐标和读数。
    Spark,
    /// 53 周热力格：只用第一组，一天一个数。
    Heat,
    /// 占比条：用每组的和。
    Share,
    #[serde(other)]
    Unknown,
}

/// 一组数。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Series {
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    /// `None` 是这一点没有数，线在这里断开。
    pub values: Vec<Option<f64>>,
    /// 不填按第几组配色。
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    /// 自己的颜色，填了就不看 `tone`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl Series {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Series { with_name => name: String, with_values => values: Vec<Option<f64>> });

pub fn series<V: Into<Option<f64>>>(name: impl Into<String>, values: impl IntoIterator<Item = V>) -> Series {
    Series { name: name.into(), values: values.into_iter().map(Into::into).collect(), tone: Tone::default(), color: None }
}

impl Series {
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

/// 一条横着的参考线，例如目标值。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RefLine {
    pub value: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub label: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
}

impl RefLine {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(RefLine { with_value => value: f64, with_label => label: String });

pub fn ref_line(value: f64, label: impl Into<String>) -> RefLine {
    RefLine { value, label: label.into(), tone: Tone::default() }
}

/// 图表。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Chart {
    /// 读屏名字，必须填。
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: ChartKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<Series>,
    /// 每个点叫什么，横轴和读数用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// 读数时每个点多说的一句。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<RefLine>,
    /// 纵轴从几起，不填自己定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
    /// 多高，0 是按种类的默认。热力格固定高。
    #[serde(default, skip_serializing_if = "is_default")]
    pub height: u32,
    /// 面和柱叠起来。
    #[serde(default, skip_serializing_if = "is_default")]
    pub stacked: bool,
    /// 不画坐标轴。
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_axes: bool,
    /// 图例。不填时主程序自己决定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<bool>,
    /// 热力格第一个数是哪一天，`2026-01-01`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub first_day: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub week_start: WeekStart,
    /// 数字前面的字，例如 `¥`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub prefix: String,
    /// 数字后面的字，例如 `ml`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub unit: String,
    /// 小数几位。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digits: Option<u8>,
    /// 读屏用的一句总结，不填主程序照数字拼。
    #[serde(default, skip_serializing_if = "is_default")]
    pub summary: String,
    /// 点了一个点：值是第几个（从 0 起）。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_pick: Action,
}

impl Chart {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Chart {
    with_name => name: String,
    with_kind => kind: ChartKind,
    with_refs => refs: Vec<RefLine>,
    with_low => low: Option<f64>,
    with_high => high: Option<f64>,
});

pub fn chart(name: impl Into<String>, kind: ChartKind) -> Chart {
    Chart { name: name.into(), kind, ..Chart::default() }
}

impl Chart {
    pub fn series(mut self, series: Series) -> Self {
        self.series.push(series);
        self
    }

    pub fn labels<S: Into<String>>(mut self, labels: impl IntoIterator<Item = S>) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    pub fn notes<S: Into<String>>(mut self, notes: impl IntoIterator<Item = S>) -> Self {
        self.notes = notes.into_iter().map(Into::into).collect();
        self
    }

    pub fn reference(mut self, line: RefLine) -> Self {
        self.refs.push(line);
        self
    }

    pub fn range(mut self, low: Option<f64>, high: Option<f64>) -> Self {
        self.low = low;
        self.high = high;
        self
    }

    pub fn height(mut self, height: u32) -> Self {
        self.height = height;
        self
    }

    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    pub fn no_axes(mut self) -> Self {
        self.no_axes = true;
        self
    }

    pub fn legend(mut self, legend: bool) -> Self {
        self.legend = Some(legend);
        self
    }

    pub fn first_day(mut self, day: impl Into<String>) -> Self {
        self.first_day = day.into();
        self
    }

    pub fn week_start(mut self, start: WeekStart) -> Self {
        self.week_start = start;
        self
    }

    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn digits(mut self, digits: u8) -> Self {
        self.digits = Some(digits);
        self
    }

    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = summary.into();
        self
    }

    pub fn on_pick<T: Serialize>(mut self, act: T) -> Self {
        self.on_pick = Action::of(&act);
        self
    }
}
