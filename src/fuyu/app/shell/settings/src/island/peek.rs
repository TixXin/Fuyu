use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
};
use app_shell_core::{
    bar::peek::{MAX_TALLER, MAX_WIDER, MOST_ROWS},
    open::collapse::Trigger,
    settings::IslandSettings,
};

use crate::{
    Facts,
    row::{Choice, Item, Kind, Own, PIXELS, Part, key, row, say},
};

const AUTO_EXPAND: &str = "peek_auto_expand_ms";

const AUTO_EXPANDS: &[(f64, Choice)] = &[
    (0.0, ("0", "关闭", "Off")),
    (1_000.0, ("1000", "1 秒", "1 s")),
    (1_500.0, ("1500", "1.5 秒", "1.5 s")),
    (2_500.0, ("2500", "2.5 秒", "2.5 s")),
];

fn is_preview(now: &IslandSettings) -> bool {
    now.trigger == Trigger::Preview
}

pub const SIZE: &[Part] = &[Part {
    title: ("大小", "Size"),
    items: &[
        row(
            "peek.wider",
            ("加宽", "Extra width"),
            Kind::Slide {
                min: 0.0,
                max: MAX_WIDER as f64,
                step: 10.0,
                unit: PIXELS,
            },
        )
        .help(
            "在原本的宽度上再加多少，最宽到展开面板那么宽",
            "Added to the usual width, up to the width of the open panel",
        )
        .when(is_preview)
        .item(),
        row(
            "peek.taller",
            ("加高", "Extra height"),
            Kind::Slide {
                min: 0.0,
                max: MAX_TALLER as f64,
                step: 2.0,
                unit: PIXELS,
            },
        )
        .when(is_preview)
        .item(),
    ],
}, Part {
    title: ("形状", "Shape"),
    items: &[Item::Own(super::corners::PEEK)],
}];

pub const PART: Part = Part {
    title: ("先看一眼的浮笺", "Glance"),
    items: &[
        row(
            "peek.layout",
            ("预览布局", "Preview layout"),
            Kind::Pick(&[
                ("single", "单卡", "Single card"),
                ("dual", "双卡并排", "Side by side"),
            ]),
        )
        .help(
            "单卡更小，双卡一次能看两条",
            "Single card stays compact; side by side shows two cards when multiple items are active",
        )
        .when(is_preview)
        .item(),
        row(
            "peek.rotates",
            ("多卡自动轮播", "Auto-rotate cards"),
            Kind::Toggle,
        )
        .help(
            "有好几条时隔几秒换一条，鼠标停在卡上就先不换",
            "Cycles through multiple preview cards automatically; pauses while hovered",
        )
        .when(is_preview)
        .item(),
        row(
            "peek.follows_item",
            ("悬停项目显示详情", "Preview hovered bar item"),
            Kind::Toggle,
        )
        .help(
            "鼠标停在收起的岛上的项目时，优先显示它所属插件的预览卡",
            "Hovering an item on the closed island shows its plugin card first",
        )
        .when(is_preview)
        .item(),
        row(
            "peek.empty",
            ("没有活跃内容时", "When nothing is active"),
            Kind::Pick(&[
                ("summary", "今日概览", "Today overview"),
                ("clock", "显示时间", "Clock & date"),
                ("hide", "不弹出预览", "Stay closed"),
            ]),
        )
        .help(
            "没有卡片可显示时，浮笺上放什么",
            "What Glance shows when nothing is active",
        )
        .when(is_preview)
        .item(),
        Item::Own(Own {
            fields: auto_expand,
            store: store_auto_expand,
        }),
    ],
};

pub const PAGES: Part = Part {
    title: ("自己排的页", "Your own pages"),
    items: &[Item::Own(Own { fields: own_pages, store: store_rows })],
};

const ROWS: &str = "peek.rows";
pub(crate) const ARRANGE: &str = "island/peek.arrange";

fn own_pages(now: &IslandSettings, _: &Facts, lang: Lang) -> Vec<Field> {
    if !is_preview(now) {
        return Vec::new();
    }
    let option = |rows: u8| {
        let label = if rows == 1 { ("一行", "One row") } else { ("两行", "Two rows") };
        Opt::new(rows.to_string(), say(label, lang))
    };
    let button = Control::Button { label: say(("去岛上排", "Arrange on the island"), lang), tone: app_kit::Tone::Accent, confirm: None };
    let rows = Control::Choice {
        options: (1..=MOST_ROWS).map(option).collect(),
        value: now.peek.rows.to_string().into(),
        cards: false,
    };
    vec![
        Field::new(ARRANGE, say(("放哪些组件", "What goes there"), lang), button)
            .help(say(("和首页用同一套组件，放得多了自动分页。在浮笺上点右键也能进来", "Uses the same widgets as Home and splits into pages. Right-click Glance to get here too"), lang)),
        Field::new(key(ROWS), say(("每页几行", "Rows per page"), lang), rows)
            .default(Value::Text("1".into()))
            .help(say(("改回一行时，大号组件会换成中号", "Back to one row turns large widgets into medium ones"), lang)),
    ]
}

fn store_rows(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    match (path, value) {
        (ROWS, Value::Text(chosen)) => match chosen.parse() {
            Ok(rows) if (1..=MOST_ROWS).contains(&rows) => {
                now.peek.rows = rows;
                true
            }
            _ => false,
        },
        _ => false,
    }
}

fn auto_expand(now: &IslandSettings, _: &Facts, lang: Lang) -> Vec<Field> {
    if !is_preview(now) {
        return Vec::new();
    }
    let options: Vec<Opt> = AUTO_EXPANDS
        .iter()
        .map(|(_, (id, zh, en))| Opt::new(*id, say((zh, en), lang)))
        .collect();
    let chosen = AUTO_EXPANDS
        .iter()
        .find(|(millis, _)| (*millis - now.peek_auto_expand_ms).abs() < 0.5)
        .map_or("0", |(_, (id, _, _))| *id);
    let control = Control::Choice {
        options,
        value: chosen.into(),
        cards: false,
    };
    let title = say(
        ("预览时继续停留自动展开", "Auto-open while hovering preview"),
        lang,
    );
    let help = say(
        (
            "预览出来以后，鼠标继续停着就展开面板",
            "Once the preview is out, keep the pointer there to open the panel",
        ),
        lang,
    );
    vec![
        Field::new(key(AUTO_EXPAND), title, control)
            .help(help)
            .default(Value::Text("0".into())),
    ]
}

fn store_auto_expand(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    if path != AUTO_EXPAND {
        return false;
    }
    let Value::Text(chosen) = value else {
        return false;
    };
    let Some((millis, _)) = AUTO_EXPANDS
        .iter()
        .find(|(_, (id, _, _))| *id == chosen.as_ref())
    else {
        return false;
    };
    now.peek_auto_expand_ms = *millis;
    true
}

#[cfg(test)]
mod tests {
    use app_shell_core::bar::peek::{PeekLayout, WhenEmpty};

    use super::*;

    #[test]
    fn preview_rows_appear_only_when_preview_is_chosen_and_keep_every_choice() {
        let facts = Facts::default();
        let mut settings = IslandSettings { trigger: Trigger::Hover, ..IslandSettings::default() };
        assert!(PART.fields(&settings, &facts, Lang::En).is_empty());
        assert!(super::super::store(
            &mut settings,
            &facts,
            &key("trigger"),
            &Value::Text("preview".into()),
        ));
        assert_eq!(settings.trigger, Trigger::Preview);
        let en = PART.fields(&settings, &facts, Lang::En);
        let zh = PART.fields(&settings, &facts, Lang::Zh);
        assert_eq!((en.len(), zh.len()), (5, 5));
        assert!(
            en.iter()
                .all(|field| !field.changed() && field.title.is_ascii() && field.help.is_ascii())
        );
        assert!(
            zh.iter()
                .all(|field| !field.title.is_ascii() && !field.help.is_ascii())
        );

        assert!(super::super::store(
            &mut settings,
            &facts,
            &key("peek.layout"),
            &Value::Text("dual".into())
        ));
        assert!(super::super::store(
            &mut settings,
            &facts,
            &key("peek.rotates"),
            &Value::Flag(false)
        ));
        assert!(super::super::store(
            &mut settings,
            &facts,
            &key("peek.follows_item"),
            &Value::Flag(false)
        ));
        assert!(super::super::store(
            &mut settings,
            &facts,
            &key("peek.empty"),
            &Value::Text("summary".into())
        ));
        assert!(super::super::store(
            &mut settings,
            &facts,
            &key("peek_auto_expand_ms"),
            &Value::Text("1500".into())
        ));
        assert!(!super::super::store(
            &mut settings,
            &facts,
            &key("peek_auto_expand_ms"),
            &Value::Text("999".into())
        ));

        assert_eq!(settings.peek.layout, PeekLayout::Dual);
        assert!(!settings.peek.rotates && !settings.peek.follows_item);
        assert_eq!(settings.peek.empty, WhenEmpty::Summary);
        assert_eq!(settings.peek_auto_expand_ms, 1_500.0);
        let after = PART.fields(&settings, &facts, Lang::En);
        assert!(after.iter().all(Field::changed));
    }
}
