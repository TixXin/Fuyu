use app_kit::{
    Lang, Opt,
    form::{Control, Field, Section, Value},
};
use app_shell_core::{
    pages::layout::Dock,
    settings::IslandSettings,
    wing::{
        DRAWER_HEIGHT_RANGE, DRAWER_WIDTH_RANGE, GAP_RANGE, HANDLE_HEIGHT_RANGE,
        HANDLE_OPACITY_RANGE, HANDLE_WIDTH_RANGE, HOVER_RANGE, LEAVE_RANGE, Opens, RADIUS_RANGE,
        WingSettings,
    },
};
use gpui::SharedString;
use serde_json::to_value;

use crate::{
    Facts,
    row::{Item, Kind, MILLISECONDS, Own, PERCENT, PIXELS, Part, Row, Say, key, row, say},
};

pub const PREFIX: &str = "wings/";
const PLACE: &str = "wing_page/";
pub const TOP: &str = "top";
const LEFT: &str = "left";
const RIGHT: &str = "right";

type When = fn(&WingSettings) -> bool;
type Rows = &'static [(Row, When)];

const fn slide((min, max): (f64, f64), step: f64, unit: Say) -> Kind {
    Kind::Slide {
        min,
        max,
        step,
        unit,
    }
}

const ANY: When = |_| true;
const HOVERS: When = |now| now.opens == Opens::Hover;
const STRIP: When = |now| now.strip;

const SIDES: Rows = &[
    (
        row("left.on", ("左边", "Left side"), Kind::Toggle).help(
            "屏幕左边留一个小把手，打开是一个抽屉。岛贴在左边时先不显示",
            "A small handle on the left edge that opens a drawer. It steps aside while the island sits there",
        ),
        ANY,
    ),
    (
        row("right.on", ("右边", "Right side"), Kind::Toggle).help(
            "屏幕右边留一个小把手，打开是一个抽屉，放你选的页面",
            "A small handle on the right edge that opens a drawer with the pages you pick",
        ),
        ANY,
    ),
    (
        row(
            "hides_in_fullscreen",
            ("有程序全屏时隐藏", "Hide while an app is full screen"),
            Kind::Toggle,
        ),
        ANY,
    ),
];

const OPENING: Rows = &[
    (
        row(
            "opens",
            ("怎么打开", "How it opens"),
            Kind::Pick(&[
                ("hover", "鼠标停上去", "Rest on it"),
                ("click", "点一下", "Click"),
            ]),
        ),
        ANY,
    ),
    (
        row(
            "hover_delay_ms",
            ("停多久打开", "Time before it opens"),
            slide(HOVER_RANGE, 20.0, MILLISECONDS),
        ),
        HOVERS,
    ),
    (
        row(
            "leave_delay_ms",
            ("移开多久收起", "Time before it closes"),
            slide(LEAVE_RANGE, 50.0, MILLISECONDS),
        )
        .help(
            "正在里面打字时不收",
            "It stays open while you are typing in it",
        ),
        HOVERS,
    ),
    (
        row(
            "strip",
            ("旁边放一条图标", "Icons beside the drawer"),
            Kind::Toggle,
        ),
        ANY,
    ),
    (
        row(
            "reveals",
            ("打开时先出现什么", "What comes first"),
            Kind::Pick(&[
                ("auto", "直接出抽屉", "The drawer"),
                ("hover-item", "先出图标，停上去出抽屉", "Icons, rest on one"),
                ("click", "先出图标，点了出抽屉", "Icons, click one"),
            ]),
        ),
        STRIP,
    ),
    (
        row(
            "takes_files",
            ("能接拖过来的文件", "Take files dragged onto it"),
            Kind::Toggle,
        ),
        ANY,
    ),
];

const LOOKS: Rows = &[
    (
        row(
            "drawer_width",
            ("抽屉宽度", "Drawer width"),
            slide(DRAWER_WIDTH_RANGE, 10.0, PIXELS),
        ),
        ANY,
    ),
    (
        row(
            "drawer_height",
            ("抽屉高度", "Drawer height"),
            slide(DRAWER_HEIGHT_RANGE, 10.0, PIXELS),
        ),
        ANY,
    ),
    (
        row(
            "radius",
            ("圆角", "Corner radius"),
            slide(RADIUS_RANGE, 1.0, PIXELS),
        ),
        ANY,
    ),
    (
        row(
            "header",
            ("顶上一行", "Top row"),
            Kind::Pick(&[
                ("full", "图标和名字", "Icon and name"),
                ("icons", "只有图标", "Icon only"),
                ("minimal", "只有名字", "Name only"),
            ]),
        ),
        ANY,
    ),
    (
        row(
            "strip_look",
            ("那条图标", "Icon strip"),
            Kind::Pick(&[
                ("label", "带名字", "With names"),
                ("icon", "只有图标", "Icons only"),
            ]),
        ),
        STRIP,
    ),
    (
        row(
            "density",
            ("图标的疏密", "Icon spacing"),
            Kind::Pick(&[("cozy", "宽松", "Roomy"), ("compact", "紧凑", "Compact")]),
        ),
        STRIP,
    ),
    (
        row(
            "gap",
            ("图标和抽屉的距离", "Gap between icons and drawer"),
            slide(GAP_RANGE, 1.0, PIXELS),
        ),
        STRIP,
    ),
];

const HANDLE: Rows = &[
    (
        row(
            "handle_width",
            ("宽度", "Width"),
            slide(HANDLE_WIDTH_RANGE, 1.0, PIXELS),
        ),
        ANY,
    ),
    (
        row(
            "handle_height",
            ("高度", "Height"),
            slide(HANDLE_HEIGHT_RANGE, 4.0, PIXELS),
        ),
        ANY,
    ),
    (
        row(
            "handle_opacity",
            ("平时的浓淡", "Opacity at rest"),
            slide(HANDLE_OPACITY_RANGE, 5.0, PERCENT),
        )
        .help(
            "按住把手上下拖可以换位置，靠近中间会吸住",
            "Drag the handle up or down to move it; it catches the middle",
        ),
        ANY,
    ),
    (
        row(
            "handle_dot",
            ("带一个小圆点", "Show a small dot"),
            Kind::Toggle,
        ),
        ANY,
    ),
];

const ALL: [(Say, Rows); 4] = [
    (("放在哪边", "Which side"), SIDES),
    (("打开和收起", "Opening and closing"), OPENING),
    (("抽屉的样子", "Drawer"), LOOKS),
    (("把手", "Handle"), HANDLE),
];

pub const PLACES: &[Part] = &[Part {
    title: ("哪些页面放到侧边", "Pages on the side"),
    items: &[Item::Own(Own {
        fields: places,
        store: store_place,
    })],
}];

pub fn is_on(now: &WingSettings) -> bool {
    now.left.on || now.right.on
}

pub fn offered(mut section: Section, now: &WingSettings) -> Section {
    for field in &mut section.fields {
        if let Control::Choice { options, value, .. } = &mut field.control {
            options.retain(|side| match side.id.as_ref() {
                LEFT => now.left.on || *value == LEFT,
                RIGHT => now.right.on || *value == RIGHT,
                _ => true,
            });
        }
    }
    section
}

pub fn sections(now: &WingSettings, lang: Lang) -> Vec<Section> {
    let (json, usual) = (
        to_value(now).unwrap_or_default(),
        to_value(WingSettings::default()).unwrap_or_default(),
    );
    let shown = if is_on(now) { &ALL[..] } else { &ALL[..1] };
    shown
        .iter()
        .map(|(title, rows)| Section {
            title: say(*title, lang),
            hint: SharedString::default(),
            fields: rows
                .iter()
                .filter(|(_, when)| when(now))
                .filter_map(|(row, _)| row.field_in(PREFIX, &json, &usual, lang))
                .collect(),
        })
        .collect()
}

pub fn store(settings: &mut WingSettings, key: &str, value: &Value) -> bool {
    let Some(path) = key.strip_prefix(PREFIX) else {
        return false;
    };
    let mut rows = ALL.iter().flat_map(|(_, rows)| rows.iter());
    let changed = rows
        .find(|(row, _)| row.path == path)
        .and_then(|(row, _)| row.changed(&*settings, value));
    if let Some(changed) = changed {
        *settings = WingSettings::cleaned(changed);
        return true;
    }
    false
}

fn places(now: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
    let options = [
        (TOP, ("岛上", "Island")),
        (LEFT, ("左边", "Left")),
        (RIGHT, ("右边", "Right")),
    ];
    let made = facts.pages.iter().map(|page| {
        let value = match now.layout.docks.get(&page.key) {
            Some(Dock::Left) => LEFT,
            Some(Dock::Right) => RIGHT,
            _ => TOP,
        };
        let control = Control::Choice {
            options: options
                .map(|(id, words)| Opt::new(id, say(words, lang)))
                .into(),
            value: value.into(),
            cards: false,
        };
        Field::new(
            key(&format!("{PLACE}{}", page.key)),
            facts.page_name(page, lang),
            control,
        )
        .default(Value::Text(TOP.into()))
    });
    made.collect()
}

fn store_place(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    let (Some(page), Value::Text(side)) = (path.strip_prefix(PLACE), value) else {
        return false;
    };
    let docks = &mut now.layout.docks;
    match side.as_ref() {
        LEFT => _ = docks.insert(page.to_owned(), Dock::Left),
        RIGHT => _ = docks.insert(page.to_owned(), Dock::Right),
        _ => _ = docks.remove(page),
    }
    true
}
