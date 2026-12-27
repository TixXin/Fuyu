use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
};
use app_shell_core::{
    bar::{
        items::{Placement, Zone},
        room::{MAX_STRIP_PERCENT, MIN_FIXED_WIDTH, MIN_STRIP_PERCENT, WidthMode},
    },
    settings::IslandSettings,
};
use gpui::SharedString;

use crate::{
    Facts,
    row::{Item, Kind, Own, PERCENT, PIXELS, Part, key, row, say},
};

const WHERE: &str = "bar_items.";

const GESTURES: Kind = Kind::Drop(&[
    ("none", "什么都不做", "Do nothing"),
    ("toggle-expand", "展开或收起", "Open or close"),
]);

pub const PARTS: &[Part] = &[
    Part {
        title: ("收起的岛上放什么", "On the closed island"),
        items: &[
            Item::Own(Own {
                fields: items,
                store: store_item,
            }),
            row(
                "shows_more",
                (
                    "放不下的项目收进「更多」",
                    "Put items that do not fit in the overflow",
                ),
                Kind::Toggle,
            )
            .help(
                "关掉后放不下的项目不显示",
                "When off, items that do not fit are not shown",
            )
            .item(),
            row(
                "shows_text",
                (
                    "在收起的岛上显示文字",
                    "Show text on the closed island",
                ),
                Kind::Toggle,
            )
            .help(
                "关掉后只留图标、进度和时间，提醒照常出现",
                "When off, only icons, progress and times stay. Alerts still show",
            )
            .item(),
            row(
                "shows_name",
                ("显示「浮屿」这个名字", "Show the name Fuyu"),
                Kind::Toggle,
            )
            .when(|now| now.shows_text)
            .item(),
            row(
                "text_align",
                ("文字对齐", "Text alignment"),
                Kind::Pick(&[("left", "靠左", "Left"), ("center", "居中", "Center")]),
            )
            .when(|now| now.shows_text)
            .item(),
        ],
    },
    Part {
        title: ("大小", "Size"),
        items: &[
            row(
                "bar_mode",
                ("收起的岛宽度", "Collapsed island width"),
                Kind::Pick(&[
                    ("auto", "跟着内容", "Fit the content"),
                    ("fixed", "固定", "Fixed"),
                    ("strip", "顶部长条", "Top strip"),
                ]),
            )
            .item(),
            row(
                "bar_width_extra",
                ("宽度微调", "Width adjustment"),
                Kind::Slide {
                    min: -60.0,
                    max: 400.0,
                    step: 2.0,
                    unit: PIXELS,
                },
            )
            .help(
                "在跟着内容变的宽度上加宽或收窄",
                "Wider or narrower than the content needs",
            )
            .when(|now| now.bar_mode == WidthMode::Auto)
            .item(),
            row(
                "bar_fixed_width",
                ("固定成多宽", "Fixed width"),
                Kind::Slide {
                    min: MIN_FIXED_WIDTH,
                    max: 1_920.0,
                    step: 10.0,
                    unit: PIXELS,
                },
            )
            .when(|now| now.bar_mode == WidthMode::Fixed)
            .item(),
            row(
                "bar_strip_percent",
                ("占屏幕多宽", "Share of the screen"),
                Kind::Slide {
                    min: MIN_STRIP_PERCENT,
                    max: MAX_STRIP_PERCENT,
                    step: 1.0,
                    unit: PERCENT,
                },
            )
            .when(|now| now.bar_mode == WidthMode::Strip)
            .item(),
            row(
                "bar_height",
                ("收起的岛厚度", "Collapsed island height"),
                Kind::Slide {
                    min: 30.0,
                    max: 44.0,
                    step: 1.0,
                    unit: PIXELS,
                },
            )
            .item(),
        ],
    },
    Part {
        title: ("手势", "Gestures"),
        items: &[
            row(
                "gestures.double_click",
                ("双击收起的岛", "Double-click the closed island"),
                GESTURES,
            )
            .help(
                "选了以后，单击要多等一小会儿才展开",
                "Once chosen, a single click waits a moment before it opens the island",
            )
            .item(),
            row(
                "gestures.middle_click",
                ("中键点收起的岛", "Middle-click the closed island"),
                GESTURES,
            )
            .item(),
            row(
                "gestures.wheel_up",
                ("在收起的岛上往上滚", "Scroll up on the closed island"),
                GESTURES,
            )
            .item(),
            row(
                "gestures.wheel_down",
                ("在收起的岛上往下滚", "Scroll down on the closed island"),
                GESTURES,
            )
            .item(),
        ],
    },
    Part {
        title: ("位置", "Place"),
        items: &[row(
            "screen",
            ("显示在", "Show on"),
            Kind::Drop(&[
                ("primary", "主显示器", "The main display"),
                ("cursor", "鼠标所在的显示器", "The display with the pointer"),
                (
                    "foreground",
                    "正在用的窗口所在的显示器",
                    "The display with the front window",
                ),
            ]),
        )
        .item()],
    },
];

fn place(now: &IslandSettings, item: &str) -> &'static str {
    let placed = now.bar_items.iter().find(|placed| placed.id == item);
    match placed {
        None => "",
        Some(placed) if placed.hidden => "hidden",
        Some(placed) if placed.in_more => "more",
        Some(placed) => match placed.zone {
            Zone::Left => "left",
            Zone::Center => "center",
            Zone::Right => "right",
        },
    }
}

pub fn is_on_island(now: &IslandSettings, item: &str) -> bool {
    now.bar_items.iter().find(|placed| placed.id == item).is_none_or(|placed| !placed.hidden)
}

pub fn turned(now: &IslandSettings, item: &str, on: bool) -> (SharedString, Value) {
    let placed = now.bar_items.iter().find(|placed| placed.id == item);
    let chosen = match placed {
        _ if !on => "hidden",
        Some(placed) if placed.in_more => "more",
        Some(placed) => match placed.zone {
            Zone::Left => "left",
            Zone::Center => "center",
            Zone::Right => "right",
        },
        None => "",
    };
    (key(&format!("{WHERE}{item}")), Value::Text(chosen.into()))
}

fn items(now: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
    let options = [
        ("", ("自动", "Automatic")),
        ("left", ("左边", "Left")),
        ("center", ("中间", "Middle")),
        ("right", ("右边", "Right")),
        ("more", ("收进「更多」", "In the overflow")),
        ("hidden", ("不显示", "Hidden")),
    ]
    .map(|(id, words)| Opt::new(id, say(words, lang)));
    let field = |item: &crate::Offer| {
        let control = Control::Select {
            options: options.to_vec(),
            value: place(now, &item.key).into(),
            search: false,
        };
        Field::new(
            key(&format!("{WHERE}{}", item.key)),
            item.name(lang),
            control,
        )
        .default(Value::Text(SharedString::default()))
    };
    facts.bar.iter().map(field).collect()
}

fn store_item(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    let (Some(item), Value::Text(chosen)) = (path.strip_prefix(WHERE), value) else {
        return false;
    };
    let at = now.bar_items.iter().position(|placed| placed.id == item);
    let zone = at.map_or_else(Zone::default, |at| now.bar_items[at].zone);
    let placed = Placement::new(item, zone);
    let placed = match chosen.as_ref() {
        "left" => Placement::new(item, Zone::Left),
        "center" => Placement::new(item, Zone::Center),
        "right" => Placement::new(item, Zone::Right),
        "more" => Placement {
            in_more: true,
            ..placed
        },
        "hidden" => Placement {
            hidden: true,
            ..placed
        },
        _ => {
            now.bar_items.retain(|placed| placed.id != item);
            return true;
        }
    };
    match at {
        Some(at) => now.bar_items[at] = placed,
        None => now.bar_items.push(placed),
    }
    true
}
