use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
};
use app_shell_core::{
    pages::layout::arrange,
    settings::{CornerSplit, IslandSettings, MAX_CORNER_RADIUS, MIN_PANEL_HEIGHT},
};
use gpui::SharedString;

use crate::{
    Facts,
    row::{Item, Kind, Own, PERCENT, PIXELS, Part, key, row, say},
};

const PAGES: &str = "layout.pages";

pub const PARTS: &[Part] = &[
    Part {
        title: ("页面", "Pages"),
        items: &[Item::Own(Own {
            fields: pages,
            store: store_pages,
        })],
    },
    Part {
        title: ("大小", "Size"),
        items: &[
            row(
                "panel.width",
                ("面板宽度", "Panel width"),
                Kind::Slide {
                    min: 480.0,
                    max: 1_920.0,
                    step: 10.0,
                    unit: PIXELS,
                },
            )
            .item(),
            row(
                "panel.height",
                ("面板高度", "Panel height"),
                Kind::Slide {
                    min: MIN_PANEL_HEIGHT,
                    max: 1_200.0,
                    step: 10.0,
                    unit: PIXELS,
                },
            )
            .item(),
            row(
                "expanded_scale",
                ("展开面板整体缩放", "Scale of the open panel"),
                super::bar::SCALE,
            )
            .item(),
            row(
                "same_size_everywhere",
                ("所有页面一样大", "Same size for all pages"),
                Kind::Toggle,
            )
            .help(
                "关掉后，各页恢复原先保存的尺寸",
                "When off, each page goes back to the size it had",
            )
            .item(),
        ],
    },
];

pub const CORNERS: &[Part] = &[Part {
    title: ("形状", "Shape"),
    items: &[
        Item::Own(super::corners::PANEL),
        row(
            "corner_radius",
            ("面板圆角", "Panel corners"),
            Kind::Slide {
                min: 0.0,
                max: MAX_CORNER_RADIUS,
                step: 1.0,
                unit: PIXELS,
            },
        )
        .help(
            "悬浮时四个角一起变，贴着屏幕顶边时只变下面两个",
            "A floating island changes all four corners. One on the top edge changes only the lower two",
        )
        .when(|now| now.panel_corners.split == CornerSplit::All)
        .item(),
        row(
            "corner_smoothing",
            ("圆角曲线", "Corner curve"),
            Kind::Slide {
                min: 0.0,
                max: 100.0,
                step: 5.0,
                unit: PERCENT,
            },
        )
        .help(
            "0 是普通圆弧，越大过渡越长、看着越方。收起和展开都用它",
            "0 is a plain arc. Higher eases in longer and looks squarer. Used open and closed",
        )
        .item(),
    ],
}];

fn listed(facts: &Facts) -> Vec<&str> {
    facts.pages.iter().map(|page| page.key.as_str()).collect()
}

pub fn is_page_on(now: &IslandSettings, page: &str) -> bool {
    !now.layout.is_hidden(page)
}

pub fn turned_page(now: &IslandSettings, facts: &Facts, page: &str, on: bool) -> (SharedString, Value) {
    let shown = arrange(&listed(facts), &now.layout.order)
        .into_iter()
        .filter(|id| if id == page { on } else { is_page_on(now, id) })
        .map(SharedString::from)
        .collect();
    (key(PAGES), Value::Many(shown))
}

fn pages(now: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
    let listed = listed(facts);
    if listed.is_empty() {
        return Vec::new();
    }
    let options: Vec<Opt> = arrange(&listed, &now.layout.order)
        .iter()
        .filter_map(|id| facts.pages.iter().find(|page| page.key == *id))
        .map(|page| {
            let named = now.layout.name(&page.key).map(|name| SharedString::from(name.to_owned()));
            Opt::new(page.key.clone(), named.unwrap_or_else(|| facts.page_name(page, lang)))
        })
        .collect();
    let shown = |id: &str| !now.layout.is_hidden(id);
    let on = options
        .iter()
        .filter(|option| shown(&option.id))
        .map(|option| option.id.clone())
        .collect();
    let usual = listed
        .iter()
        .map(|id| SharedString::from((*id).to_owned()))
        .collect();
    let control = Control::Switches {
        options,
        on,
        least: 1,
    };
    let title = say(("显示哪些页，谁在前", "Which pages, in what order"), lang);
    let help = (
        "拖着排，关掉的页不在岛上出现",
        "Drag to sort. Pages that are off do not show on the island",
    );
    vec![
        Field::new(key(PAGES), title, control)
            .help(say(help, lang))
            .default(Value::Many(usual)),
    ]
}

fn store_pages(now: &mut IslandSettings, facts: &Facts, path: &str, value: &Value) -> bool {
    let Value::Many(on) = value else {
        return false;
    };
    if path != PAGES {
        return false;
    }
    let listed = listed(facts);
    let is_on = |id: &str| on.iter().any(|shown| shown == id);
    let before = arrange(&listed, &now.layout.order);
    let mut turn = on.iter();
    let order: Vec<String> = before
        .into_iter()
        .filter_map(|id| {
            if is_on(&id) {
                turn.next().map(ToString::to_string)
            } else {
                Some(id)
            }
        })
        .collect();
    now.layout.order = if order.iter().eq(listed.iter()) {
        Vec::new()
    } else {
        order
    };
    for id in listed {
        now.layout.set_hidden(id, !is_on(id));
    }
    true
}
