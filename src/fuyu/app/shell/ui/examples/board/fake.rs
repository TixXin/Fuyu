use std::rc::Rc;

use app_kit::{
    Lang, Size, Theme, Tone,
    icon::{Icon, IconSource},
    unit,
};
use app_shell_core::board::{layout::Layout, size::WidgetSize};
use app_shell_ui::{
    Standing,
    board::{BoardHost, Piece, WidgetKind},
};
use gpui::{AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div};

struct Sample {
    widget: &'static str,
    icon: &'static str,
    names: [&'static str; 2],
    big: &'static str,
    notes: [&'static str; 2],
    sizes: &'static [WidgetSize],
}

use WidgetSize::{L, M, S, W};

const SAMPLES: &[Sample] = &[
    Sample {
        widget: "today",
        icon: "calendar-days",
        names: ["今天", "Today"],
        big: "24",
        notes: ["十二月 周四", "Thu, December"],
        sizes: &[S, M, L],
    },
    Sample {
        widget: "weather",
        icon: "cloud-sun",
        names: ["天气", "Weather"],
        big: "7°",
        notes: ["多云，晚上有雨", "Cloudy, rain later"],
        sizes: &[S, M, L],
    },
    Sample {
        widget: "battery",
        icon: "battery-medium",
        names: ["电量", "Battery"],
        big: "82%",
        notes: ["在充电", "Charging"],
        sizes: &[S],
    },
    Sample {
        widget: "network",
        icon: "wifi",
        names: ["网速", "Network"],
        big: "3.2",
        notes: ["MB/s", "MB/s"],
        sizes: &[S, M],
    },
    Sample {
        widget: "todos",
        icon: "list-checks",
        names: ["待办", "Tasks"],
        big: "5",
        notes: ["今天还剩五件", "Left for today"],
        sizes: &[M, L],
    },
    Sample {
        widget: "music",
        icon: "music",
        names: ["正在播放", "Now playing"],
        big: "2:14",
        notes: ["一首很长名字的歌", "A song with a long name"],
        sizes: &[M, W],
    },
];

pub struct Fake {
    pub lang: Lang,
}

impl Fake {
    fn words(&self, pair: [&'static str; 2]) -> &'static str {
        match self.lang {
            Lang::Zh => pair[0],
            Lang::En => pair[1],
        }
    }

    pub fn new(lang: Lang) -> Rc<Self> {
        Rc::new(Self { lang })
    }

    pub fn kinds(&self) -> Vec<WidgetKind> {
        let kind = |sample: &Sample| WidgetKind {
            plugin: "sample".into(),
            widget: sample.widget.into(),
            title: self.words(sample.names).into(),
            maker: self.words(["示例插件", "Sample plugin"]).into(),
            icon: IconSource::Name(sample.icon.into()),
            sizes: sample.sizes.to_vec(),
            standing: Standing::Ready,
            settings: sample.widget == "weather",
        };
        SAMPLES.iter().map(kind).collect()
    }
}

pub fn layout(items: &[(&str, WidgetSize)]) -> Layout {
    let mut made = Layout::default();
    for (widget, size) in items {
        made.add("sample", widget, *size);
    }
    made
}

pub fn usual() -> Layout {
    layout(&[
        ("today", L),
        ("weather", M),
        ("todos", M),
        ("battery", S),
        ("network", S),
    ])
}

impl BoardHost for Fake {
    fn step(&self, _: &SharedString, _: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        div()
            .flex()
            .flex_col()
            .gap(theme.space(Size::S))
            .child(self.words(["这一段由插件自己画。", "The plugin draws this part."]))
            .into_any_element()
    }

    fn widget(&self, piece: &Piece, _: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        let Some(sample) = SAMPLES.iter().find(|sample| piece.widget == sample.widget) else {
            return div().into_any_element();
        };
        let head = div()
            .flex()
            .items_center()
            .gap(theme.space(Size::S))
            .text_size(theme.text_size(Size::S))
            .text_color(theme.colors.dim)
            .child(Icon::new(sample.icon).size(Size::S).paint(Tone::Dim))
            .child(self.words(sample.names));
        let tall = piece.widget_size == L;
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .child(head)
            .child(
                div()
                    .text_size(unit(if tall { 56.0 } else { 28.0 }))
                    .line_height(unit(if tall { 64.0 } else { 34.0 }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(sample.big),
            )
            .child(
                div()
                    .truncate()
                    .text_size(theme.text_size(Size::S))
                    .text_color(theme.colors.dim)
                    .child(self.words(sample.notes)),
            )
            .into_any_element()
    }
}
