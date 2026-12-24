//! 插件交给浮屿的界面树：只说要画什么，怎么画归主程序。
//!
//! 插件把一棵 [`Node`] 交出来，浮屿比出哪里变了再画。颜色和字号只写语气和档位，
//! 输入框里的字、滚动、焦点和动画都由主程序留着。

mod base;
mod button;
mod check;
mod control;
mod data;
mod form;
mod input;
mod list;
mod look;
mod slot;
mod stack;
mod text;

pub use base::{Action, Opt, Size, Tone};
pub use button::{Button, ButtonStyle, button};
pub use check::{Broken, BYTE_LIMIT, DEPTH_LIMIT, LIST_LIMIT, NODE_LIMIT, ROWS_PER_ASK, check, check_rows};
pub use control::{Choice, Select, Slider, Tab, Tabs, Toggle, choice, select, slider, tabs, toggle};
pub use data::{Amount, Delta, Figure, Metric, Progress, ProgressStyle, metric, progress};
pub use form::{Control, Field, Form, Section, form};
pub use input::{Input, InputKind, SendWhen, input};
pub use list::{Group, List, Row, Rows, Selection, list, row_item};
pub use look::{Badge, BadgeKind, Empty, EmptyKind, Icon, IconSource, badge, empty, icon};
pub use slot::{Banner, Level, Side, Trail};
pub use stack::{Align, Fill, Stack, column, row};
pub use text::{Clock, Span, Text, TimeText, text, time_text};

use serde::{Deserialize, Serialize};

/// 界面树上的一个节点。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Node {
    Stack(Stack),
    Text(Text),
    TimeText(TimeText),
    Icon(Icon),
    Badge(Badge),
    Empty(Empty),
    Button(Button),
    Toggle(Toggle),
    Choice(Choice),
    Select(Select),
    Slider(Slider),
    Input(Box<Input>),
    Form(Form),
    List(Box<List>),
    Tabs(Tabs),
    Metric(Box<Metric>),
    Progress(Box<Progress>),
}

macro_rules! into_node {
    ($($kind:ident)*) => { $(impl From<$kind> for Node {
        fn from(value: $kind) -> Self {
            Node::$kind(value)
        }
    })* };
}

macro_rules! into_boxed_node {
    ($($kind:ident)*) => { $(impl From<$kind> for Node {
        fn from(value: $kind) -> Self {
            Node::$kind(Box::new(value))
        }
    })* };
}

into_node!(Stack Text TimeText Icon Badge Empty Button Toggle Choice Select Slider Form Tabs);
into_boxed_node!(Input List Metric Progress);
