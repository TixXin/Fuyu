use serde::{Deserialize, Serialize};

use crate::Node;
use crate::base::{Action, Tone, is_default};
use crate::button::Button;
use crate::text::Span;

/// 时间线上的一件事。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Moment {
    /// 在这条时间线里固定不变。
    pub id: String,
    /// 什么时候，从 1970 年起的毫秒数。
    pub at: u64,
    /// 到什么时候为止。正在进行的有底色。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// 全天的事，排在那天最前面。
    #[serde(default, skip_serializing_if = "is_default")]
    pub all_day: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tone: Tone,
    pub title: Vec<Span>,
    /// 标题下面的几个小标。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meta: Vec<Node>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
    /// 展开后放的东西；空着就不能展开。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inside: Vec<Node>,
    /// 点这件事。填了点一下就不展开，用左右键展开。
    #[serde(default, skip_serializing_if = "is_default")]
    pub on: Action,
}

impl Moment {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Moment {
    with_id => id: String,
    with_at => at: u64,
    with_title => title: Vec<Span>,
    with_buttons => buttons: Vec<Button>,
});

pub fn moment(id: impl Into<String>, at: u64, title: impl Into<String>) -> Moment {
    Moment { id: id.into(), at, title: vec![Span::new(title)], ..Moment::default() }
}

impl Moment {
    pub fn until(mut self, until: u64) -> Self {
        self.until = Some(until);
        self
    }

    pub fn all_day(mut self) -> Self {
        self.all_day = true;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn meta(mut self, node: impl Into<Node>) -> Self {
        self.meta.push(node.into());
        self
    }

    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button);
        self
    }

    pub fn inside(mut self, node: impl Into<Node>) -> Self {
        self.inside.push(node.into());
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }
}

/// 时间线：时刻、圆点、内容，按天分组，有一条「现在」的线。顺序主程序自己排。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Timeline {
    /// 同一棵树里唯一。
    pub id: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moments: Vec<Moment>,
    /// 不按天分组。
    #[serde(default, skip_serializing_if = "is_default")]
    pub ungrouped: bool,
    /// 不画「现在」的线。
    #[serde(default, skip_serializing_if = "is_default")]
    pub hide_now: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<Box<Node>>,
}

impl Timeline {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Timeline { with_id => id: String, with_moments => moments: Vec<Moment> });

pub fn timeline(id: impl Into<String>, moments: impl IntoIterator<Item = Moment>) -> Timeline {
    Timeline { id: id.into(), moments: moments.into_iter().collect(), ..Timeline::default() }
}

impl Timeline {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn ungrouped(mut self) -> Self {
        self.ungrouped = true;
        self
    }

    pub fn hide_now(mut self) -> Self {
        self.hide_now = true;
        self
    }

    pub fn empty(mut self, node: impl Into<Node>) -> Self {
        self.empty = Some(Box::new(node.into()));
        self
    }
}
