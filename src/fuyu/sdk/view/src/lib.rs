//! 插件交给浮屿的界面树：只说要画什么，怎么画归主程序。
//!
//! 插件把一棵 [`Node`] 交出来，浮屿比出哪里变了再画。颜色和字号只写语气和档位，
//! 输入框里的字、滚动、焦点和动画都由主程序留着。

#[doc(hidden)]
#[macro_export]
macro_rules! setters {
    ($name:ident { $($method:ident => $field:ident: $ty:ty),+ $(,)? }) => {
        impl $name {
            $(
                #[must_use]
                pub fn $method(mut self, value: $ty) -> Self {
                    self.$field = value;
                    self
                }
            )+
        }
    };
}

mod base;
mod button;
mod calendar;
mod canvas;
mod chart;
mod chat;
mod check;
mod code;
mod control;
mod data;
mod form;
mod image;
mod input;
mod list;
mod look;
mod menu;
mod motion;
mod popover;
mod preview;
mod slot;
mod sprite;
mod stack;
mod table;
mod text;
mod textarea;
mod timed;
mod timeline;
mod toast;
mod viewer;
mod waveform;

pub use base::{Action, Color, Opt, Size, Tone};
pub use button::{Button, ButtonStyle, button};
pub use calendar::{Calendar, DayMark, DayNote, WeekStart, calendar, day_note};
pub use canvas::{CANVAS_OPS, CANVAS_POINTS, CANVAS_SIDE, Canvas, CanvasMove, CanvasOp, CanvasPart, CanvasPhase, CanvasPoint, CanvasTint, canvas};
pub use chart::{Chart, ChartKind, RefLine, Series, chart, ref_line, series};
pub use chat::{Chat, ChatAppend, ChatBlock, ChatTurn, chat};
pub use check::{Broken, BYTE_LIMIT, DEPTH_LIMIT, LIST_LIMIT, MENU_LIMIT, NODE_LIMIT, ROWS_PER_ASK, TABLE_LIMIT, WATERFALL_LIMIT, check, check_rows};
pub use code::{Code, Diff, DiffRow, Markdown, code, diff, diff_rows, markdown};
pub use control::{Choice, Runs, Select, Slider, Tab, Tabs, Toggle, choice, select, slider, tabs, toggle};
pub use data::{Amount, Delta, Figure, Metric, Progress, ProgressStyle, metric, progress};
pub use form::{Control, Field, Form, FormEvent, FormValue, Section, form};
pub use image::{Fit, Image, Radius, image, qr};
pub use input::{Input, InputKind, SendWhen, input};
pub use list::{Cells, Columns, Group, List, Look, Moved, Row, Rows, Selection, list, row_item};
pub use look::{Badge, BadgeKind, Empty, EmptyKind, Icon, IconSource, badge, empty, icon};
pub use menu::{Menu, MenuGroup, MenuItem, menu, menu_item};
pub use motion::{Curve, MOTION_MILLIS, MOTION_WAIT, Motion, Pose, Pulse};
pub use popover::{OpenOn, Popover, popover};
pub use preview::{Preview, preview};
pub use slot::{Banner, Hover, Level, Line, Side, Sung, Trail};
pub use sprite::{Sprite, SpriteFrame, sprite};
pub use stack::{Align, Backdrop, Colors, Fill, Stack, column, row};
pub use table::{ColumnSide, ColumnWidth, Resized, Sort, Table, TableCell, TableColumn, TableRow, table, table_cell, table_column, table_row};
pub use text::{Clock, Span, Text, TimeText, text, time_text};
pub use textarea::{Textarea, textarea};
pub use timed::{Playhead, SungLook, TimedFill, TimedLine, TimedNow, TimedText, TimedWord, sung_look, timed_line, timed_text, timed_word};
pub use timeline::{Moment, Timeline, moment, timeline};
pub use toast::{Toast, toast};
pub use viewer::{Overlay, Viewer, viewer};
pub use waveform::{Sound, WaveStyle, Waveform, waveform};

use serde::{Deserialize, Serialize};

/// 主程序启动插件时公布的界面特性。节点名之外，后来加的字段在这里报名。老主程序不认识的字段会忽略。
pub const FEATURES: &[&str] = &["color", "colors", "backdrop", "motion", "canvas-parts", "waterfall"];

/// 界面树上的一个节点。
macro_rules! nodes {
    ($($kind:ident($body:ty) = $tag:literal,)*) => {
        #[derive(Clone, Debug, PartialEq, Serialize)]
        #[non_exhaustive]
        pub enum Node {
            $(#[serde(rename = $tag)] $kind($body),)*
            #[serde(untagged)]
            Unknown(serde_json::Value),
        }

        impl Node {
            /// 主程序启动插件时公布的节点名。
            pub const KINDS: &[&str] = &[$($tag,)*];

            pub fn kind(&self) -> &str {
                match self {
                    $(Self::$kind(_) => $tag,)*
                    Self::Unknown(_) => "unknown",
                }
            }
        }

        impl<'de> Deserialize<'de> for Node {
            fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
                use serde::de::{Error, IgnoredAny, MapAccess, Visitor};

                struct Read;

                impl<'de> Visitor<'de> for Read {
                    type Value = Node;

                    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        f.write_str("one view node")
                    }

                    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Node, M::Error> {
                        let key = map.next_key::<String>()?.ok_or_else(|| M::Error::custom("empty node"))?;
                        let node = match key.as_str() {
                            $($tag => Node::$kind(map.next_value()?),)*
                            _ => {
                                let value = map.next_value::<serde_json::Value>()?;
                                Node::Unknown(serde_json::Value::Object([(key, value)].into_iter().collect()))
                            }
                        };
                        if map.next_key::<IgnoredAny>()?.is_some() {
                            return Err(M::Error::custom("expected one node"));
                        }
                        Ok(node)
                    }
                }

                de.deserialize_map(Read)
            }
        }
    };
}

nodes! {
    Stack(Stack) = "stack",
    Text(Text) = "text",
    TimeText(TimeText) = "time-text",
    Icon(Icon) = "icon",
    Badge(Badge) = "badge",
    Empty(Empty) = "empty",
    Button(Button) = "button",
    Toggle(Toggle) = "toggle",
    Choice(Choice) = "choice",
    Select(Select) = "select",
    Slider(Slider) = "slider",
    Input(Box<Input>) = "input",
    Form(Form) = "form",
    List(Box<List>) = "list",
    Tabs(Tabs) = "tabs",
    Metric(Box<Metric>) = "metric",
    Progress(Box<Progress>) = "progress",
    Image(Image) = "image",
    Menu(Box<Menu>) = "menu",
    Popover(Box<Popover>) = "popover",
    Toast(Box<Toast>) = "toast",
    Textarea(Box<Textarea>) = "textarea",
    Viewer(Box<Viewer>) = "viewer",
    Code(Code) = "code",
    Diff(Box<Diff>) = "diff",
    Markdown(Markdown) = "markdown",
    Table(Box<Table>) = "table",
    Timeline(Box<Timeline>) = "timeline",
    Calendar(Box<Calendar>) = "calendar",
    Canvas(Box<Canvas>) = "canvas",
    Chat(Box<Chat>) = "chat",
    Sprite(Box<Sprite>) = "sprite",
    Chart(Box<Chart>) = "chart",
    Waveform(Box<Waveform>) = "waveform",
    TimedText(Box<TimedText>) = "timed-text",
    Preview(Box<Preview>) = "preview",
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

into_node!(Stack Text TimeText Icon Badge Empty Button Toggle Choice Select Slider Form Tabs Image Code Markdown);
into_boxed_node!(Input List Metric Progress Menu Popover Toast Textarea Viewer Diff Table Timeline Calendar Canvas Chat Sprite Chart Waveform TimedText Preview);

fn unknown<'de, D: serde::Deserializer<'de>>(de: D) -> Result<(), D::Error> {
    serde::de::IgnoredAny::deserialize(de).map(drop)
}
