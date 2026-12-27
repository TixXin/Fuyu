use serde::{Deserialize, Serialize};

use crate::base::{Action, Opt, is_default};

/// 开关。点了交回动作，新的值在事件的 `value` 里（`true` 或 `false`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Toggle {
    pub value: bool,
    /// 名字，也是读屏名字。
    pub label: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hint: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub disabled: bool,
    pub on: Action,
}

impl Toggle {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Toggle { with_label => label: String, with_disabled => disabled: bool });

pub fn toggle(label: impl Into<String>, value: bool) -> Toggle {
    Toggle { label: label.into(), value, ..Toggle::default() }
}

impl Toggle {
    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

/// 摊开来选一个或几个。交回的 `value` 是选中项 id 的数组。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Choice {
    pub name: String,
    pub options: Vec<Opt>,
    pub picked: Vec<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub multiple: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub cards: bool,
    pub on: Action,
}

impl Choice {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Choice { with_options => options: Vec<Opt>, with_picked => picked: Vec<String> });

pub fn choice(name: impl Into<String>, options: impl IntoIterator<Item = Opt>) -> Choice {
    Choice { name: name.into(), options: options.into_iter().collect(), ..Choice::default() }
}

impl Choice {
    pub fn pick(mut self, id: impl Into<String>) -> Self {
        self.picked.push(id.into());
        self
    }

    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    pub fn cards(mut self) -> Self {
        self.cards = true;
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }
}

/// 下拉。交回的 `value` 是选中项的 id。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Select {
    pub name: String,
    pub options: Vec<Opt>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub value: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub placeholder: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub search: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub disabled: bool,
    pub on: Action,
}

impl Select {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Select {
    with_options => options: Vec<Opt>,
    with_placeholder => placeholder: String,
    with_disabled => disabled: bool,
});

pub fn select(name: impl Into<String>, options: impl IntoIterator<Item = Opt>) -> Select {
    Select { name: name.into(), options: options.into_iter().collect(), ..Select::default() }
}

impl Select {
    pub fn value(mut self, id: impl Into<String>) -> Self {
        self.value = id.into();
        self
    }

    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }
}

/// 滑条。交回的 `value` 是数字。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Slider {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
    /// 绑一路活数据（例如 `volume/output`）：拖动时主程序直接改，松手才告诉插件一次。
    #[serde(default, skip_serializing_if = "is_default")]
    pub bind: String,
    /// 拖的时候就一直交，不等松手。
    #[serde(default, skip_serializing_if = "is_default")]
    pub live: bool,
    /// 自己往前走，见 [`Slider::runs`]。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs: Option<Runs>,
    /// 值是毫秒，旁边写成 `分:秒`，拖的时候跟着变。
    #[serde(default, skip_serializing_if = "is_default")]
    pub clock: bool,
    /// 滚轮一格改多少，负数就反着来。0 是和 `step` 一样。
    #[serde(default, skip_serializing_if = "is_default")]
    pub wheel: f64,
    pub on: Action,
}

impl Slider {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Slider { with_min => min: f64, with_max => max: f64 });

/// 滑条怎么自己走：`from` 那一刻是 `value`，之后每毫秒加 `rate`，走到 `max` 停。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Runs {
    /// Unix 毫秒。
    pub from: u64,
    pub rate: f64,
}

impl Runs {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Runs { with_from => from: u64, with_rate => rate: f64 });

pub fn slider(name: impl Into<String>, min: f64, max: f64, value: f64) -> Slider {
    Slider { name: name.into(), min, max, value, step: 1.0, ..Slider::default() }
}

impl Slider {
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    pub fn bind(mut self, channel: impl Into<String>) -> Self {
        self.bind = channel.into();
        self
    }

    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }

    /// 自己往前走，不用插件重画：`from_ms`（Unix 毫秒）那一刻是 `value`，之后每毫秒加 `rate`。
    /// 用户拖着时停在手上的位置，松手照常交一次。停下来就不要写它。
    pub fn runs(mut self, from_ms: u64, rate: f64) -> Self {
        self.runs = Some(Runs { from: from_ms, rate });
        self
    }

    /// 值是毫秒，旁边写成 `分:秒`。
    pub fn clock(mut self) -> Self {
        self.clock = true;
        self
    }

    /// 滚轮一格改多少，负数就反着来。
    pub fn wheel(mut self, step: f64) -> Self {
        self.wheel = step;
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Tab {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub dot: bool,
}

impl Tab {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Tab {
    with_id => id: String,
    with_label => label: String,
    with_count => count: Option<u32>,
    with_dot => dot: bool,
});

/// 标签条。交回的 `value` 是点中的标签 id；下面放什么由插件按自己的状态决定。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Tabs {
    /// 这条标签是干什么的，读屏用。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub items: Vec<Tab>,
    pub active: String,
    pub on: Action,
}

impl Tabs {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Tabs { with_items => items: Vec<Tab>, with_active => active: String });

pub fn tabs(active: impl Into<String>, items: impl IntoIterator<Item = Tab>) -> Tabs {
    Tabs { name: String::new(), active: active.into(), items: items.into_iter().collect(), on: Action::default() }
}

impl Tabs {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn on<T: Serialize>(mut self, act: T) -> Self {
        self.on = Action::of(&act);
        self
    }
}
