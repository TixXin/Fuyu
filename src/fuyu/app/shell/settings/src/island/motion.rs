use app_shell_core::motion::preset::{MAX_SPEED, MIN_SPEED, Preset};

use crate::row::{Kind, Part, row};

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
            ("动画速度", "Speed"),
            Kind::Slide {
                min: MIN_SPEED,
                max: MAX_SPEED,
                step: 0.05,
                unit: (" 倍", "×"),
            },
        )
        .when(|now| !now.motion.reduced && now.motion.preset != Preset::Still)
        .item(),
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
