use serde::{Deserialize, Serialize};

use crate::base::{Action, Tone, is_default};

/// 一周从哪天开始。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
    #[serde(other)]
    Unknown,
}

/// 日子角上的「休」和「班」。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum DayMark {
    Rest,
    Work,
    #[serde(other)]
    Unknown,
}

/// 某一天多画的东西。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DayNote {
    /// `2026-12-24`。
    pub day: String,
    /// 日期下面的小字。
    #[serde(default, skip_serializing_if = "is_default")]
    pub text: String,
    /// 小字的颜色。
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<DayMark>,
    /// 几个圆点，最多画 4 个。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dots: Vec<Tone>,
    /// 鼠标停上去的说明。
    #[serde(default, skip_serializing_if = "is_default")]
    pub hint: String,
}

impl DayNote {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(DayNote { with_day => day: String, with_text => text: String, with_dots => dots: Vec<Tone> });

pub fn day_note(day: impl Into<String>, text: impl Into<String>) -> DayNote {
    DayNote { day: day.into(), text: text.into(), ..DayNote::default() }
}

impl DayNote {
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn mark(mut self, mark: DayMark) -> Self {
        self.mark = Some(mark);
        self
    }

    pub fn dot(mut self, tone: Tone) -> Self {
        self.dots.push(tone);
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

/// 月历。日子都写成 `2026-12-24`，月份写成 `2026-12`；写错的当没填。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Calendar {
    /// 读屏名字，必须填。
    pub name: String,
    /// 显示哪个月。不填是选中那天的月，没选是今天的月。
    #[serde(default, skip_serializing_if = "is_default")]
    pub month: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub selected: String,
    /// 哪天算今天。不填主程序自己认。
    #[serde(default, skip_serializing_if = "is_default")]
    pub today: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<DayNote>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub week_start: WeekStart,
    /// 左边画周数。
    #[serde(default, skip_serializing_if = "is_default")]
    pub weeks: bool,
    /// 紧凑版：不画小字，放进弹层用。
    #[serde(default, skip_serializing_if = "is_default")]
    pub compact: bool,
    /// 只能选这天以后（含）的。
    #[serde(default, skip_serializing_if = "is_default")]
    pub from: String,
    /// 只能选这天以前（含）的。
    #[serde(default, skip_serializing_if = "is_default")]
    pub until: String,
    /// 点了一天：值是 `2026-12-24`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_pick: Action,
    /// 翻了月：值是 `2026-12`。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_turn: Action,
}

impl Calendar {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Calendar { with_name => name: String, with_from => from: String, with_until => until: String });

pub fn calendar(name: impl Into<String>) -> Calendar {
    Calendar { name: name.into(), ..Calendar::default() }
}

impl Calendar {
    pub fn month(mut self, month: impl Into<String>) -> Self {
        self.month = month.into();
        self
    }

    pub fn selected(mut self, day: impl Into<String>) -> Self {
        self.selected = day.into();
        self
    }

    pub fn today(mut self, day: impl Into<String>) -> Self {
        self.today = day.into();
        self
    }

    pub fn notes(mut self, notes: impl IntoIterator<Item = DayNote>) -> Self {
        self.notes = notes.into_iter().collect();
        self
    }

    pub fn week_start(mut self, start: WeekStart) -> Self {
        self.week_start = start;
        self
    }

    pub fn weeks(mut self) -> Self {
        self.weeks = true;
        self
    }

    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn between(mut self, from: impl Into<String>, until: impl Into<String>) -> Self {
        self.from = from.into();
        self.until = until.into();
        self
    }

    pub fn on_pick<T: Serialize>(mut self, act: T) -> Self {
        self.on_pick = Action::of(&act);
        self
    }

    pub fn on_turn<T: Serialize>(mut self, act: T) -> Self {
        self.on_turn = Action::of(&act);
        self
    }
}
