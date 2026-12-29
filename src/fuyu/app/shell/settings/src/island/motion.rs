use app_kit::{
    Lang,
    form::{Control, Field, Value},
};
use app_shell_core::{
    motion::{
        pace::{Bend, Pace},
        preset::{MAX_SPEED, MIN_SPEED, Preset},
    },
    settings::IslandSettings,
};
use gpui::SharedString;

use crate::{
    Facts,
    row::{Choice, Item, Kind, Own, Part, key, row, say},
};

pub const OPEN_BEND: &str = "motion.open_bend";
pub const CLOSE_BEND: &str = "motion.close_bend";

const PACES: &[Choice] = &[
    ("preset", "跟随开合动画", "As the animation"),
    ("even", "匀速", "Even"),
    ("ease-out", "先快后慢", "Ease out"),
    ("ease-in-out", "两头慢中间快", "Ease in and out"),
    ("long-tail", "快起长收尾", "Long tail"),
    ("overshoot", "冲过头再回来", "Overshoot"),
    ("custom", "自定义", "Custom"),
];

fn moves(now: &IslandSettings) -> bool {
    !now.motion.reduced && now.motion.preset != Preset::Still
}

fn kept(pace: Pace, bend: Bend) -> SharedString {
    match pace {
        Pace::Custom => bend.written().into(),
        _ => format!("{} {}", pace.id(), bend.written()).into(),
    }
}

fn bends(now: &IslandSettings, _: &Facts, lang: Lang) -> Vec<Field> {
    let motion = now.motion;
    [
        (OPEN_BEND, ("展开曲线控制点", "Opening curve points"), motion.open_pace, motion.open_bend),
        (CLOSE_BEND, ("收起曲线控制点", "Closing curve points"), motion.close_pace, motion.close_bend),
    ]
    .into_iter()
    .filter(|_| moves(now))
    .map(|(path, title, pace, bend)| {
        let control = Control::Text { value: kept(pace, bend), placeholder: SharedString::default() };
        Field::new(key(path), say(title, lang), control).default(Value::Text(kept(Pace::default(), Bend::default())))
    })
    .collect()
}

fn store_bend(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    let Value::Text(text) = value else { return false };
    let named = text.split_once(' ').and_then(|(first, rest)| Pace::ALL.into_iter().find(|pace| pace.id() == first).map(|pace| (pace, rest)));
    let (pace, numbers) = named.unwrap_or((Pace::Custom, text));
    let Some(bend) = Bend::read(numbers) else { return false };
    match path {
        OPEN_BEND => (now.motion.open_pace, now.motion.open_bend) = (pace, bend),
        CLOSE_BEND => (now.motion.close_pace, now.motion.close_bend) = (pace, bend),
        _ => return false,
    }
    true
}

pub const PARTS: &[Part] = &[Part {
    title: ("展开和收起的动画", "Opening and closing"),
    items: &[
        row(
            "motion.reduced",
            ("减少动画", "Reduce motion"),
            Kind::Toggle,
        )
        .help(
            "只淡入淡出，不弹、不滑",
            "Fades only, without springs or slides",
        )
        .item(),
        row(
            "motion.preset",
            ("开合动画", "Animation"),
            Kind::Drop(&[
                ("unified", "一体弹", "Unified"),
                ("pop", "弹开", "Pop"),
                ("lively", "灵动", "Lively"),
                ("spring", "弹性", "Spring"),
                ("snappy", "利落", "Snappy"),
                ("soft", "柔弹", "Soft"),
                ("unfold", "先横后竖", "Unfold"),
                ("smooth", "平滑", "Smooth"),
                ("fast", "快速", "Fast"),
                ("bouncy", "Q 弹", "Bouncy"),
                ("still", "无动画", "None"),
            ]),
        )
        .when(|now| !now.motion.reduced)
        .item(),
        row(
            "motion.bounce",
            ("弹开的回弹", "How far it overshoots"),
            Kind::Pick(&[
                ("subtle", "轻微", "Subtle"),
                ("regular", "常规", "Regular"),
                ("bouncy", "弹动", "Bouncy"),
            ]),
        )
        .when(|now| !now.motion.reduced && now.motion.preset == Preset::Pop)
        .item(),
        row(
            "motion.speed",
            ("展开速度", "Opening speed"),
            Kind::Slide {
                min: MIN_SPEED,
                max: MAX_SPEED,
                step: 0.05,
                unit: (" 倍", "×"),
            },
        )
        .when(moves)
        .item(),
        row(
            "motion.close_speed",
            ("收起速度", "Closing speed"),
            Kind::Slide {
                min: MIN_SPEED,
                max: MAX_SPEED,
                step: 0.05,
                unit: (" 倍", "×"),
            },
        )
        .when(moves)
        .item(),
        row("motion.open_pace", ("展开速度曲线", "Opening curve"), Kind::Drop(PACES))
            .when(moves)
            .item(),
        row("motion.close_pace", ("收起速度曲线", "Closing curve"), Kind::Drop(PACES))
            .when(moves)
            .item(),
        Item::Own(Own {
            fields: bends,
            store: store_bend,
        }),
        row(
            "power_mode",
            ("省电", "Power saving"),
            Kind::Pick(&[
                ("normal", "不省电", "Off"),
                ("smart", "自动", "Automatic"),
                ("saver", "一直省电", "Always"),
            ]),
        )
        .item(),
    ],
}];
