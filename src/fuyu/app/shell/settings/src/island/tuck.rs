use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
    input::Limits,
};
use app_shell_core::{
    open::scenes::When,
    place::{TUCK_LIP_HEIGHT_RANGE, TUCK_LIP_WIDTH_RANGE, TuckStyle},
    settings::{IslandSettings, TuckSettings},
};

use crate::{
    Facts,
    row::{Item, Kind, MILLISECONDS, Own, PIXELS, Part, key, row, say},
};

const WHEN: &str = "scenes.when";
const HEIGHT: &str = "tuck.lip_height";
const NARROW: &str = "tuck.narrow";
const NARROWED: f64 = 160.0;

pub const PARTS: &[Part] = &[
    Part {
        title: ("什么时候藏", "When to tuck"),
        items: &[
            Item::Own(Own {
                fields: when,
                store: store_when,
            }),
            row(
                "tuck.idle_seconds",
                ("闲置多久后隐藏", "Idle time"),
                Kind::Slide {
                    min: 5.0,
                    max: 600.0,
                    step: 5.0,
                    unit: (" 秒", " s"),
                },
            )
            .when(|now| now.scenes.when() == When::Idle)
            .item(),
            row(
                "tuck.waits",
                ("插件有事时先不收", "Stay out while plugins are busy"),
                Kind::Toggle,
            )
            .help(
                "比如正在放歌、有进行中的待办。每个插件自己的设置里能单独关",
                "Such as a song playing or a to-do in progress. Each plugin has its own switch",
            )
            .when(|now| now.scenes.when() == When::Idle)
            .item(),
            row(
                "scenes.tucks_in",
                ("这些时候藏起来", "Tuck at these times"),
                Kind::Many(&[
                    ("fullscreen", "有程序全屏", "An app is full screen"),
                    (
                        "maximized",
                        "前台窗口最大化",
                        "The front window is maximized",
                    ),
                    ("browser", "浏览器在前台", "A browser is in front"),
                    ("apps", "指定的软件在前台", "A chosen app is in front"),
                ]),
            )
            .help(
                "离开就恢复。哪些软件算，在「全屏与软件」里加",
                "It comes back afterwards. Choose the apps under Full screen and apps",
            )
            .when(|now| now.scenes.when() != When::Never)
            .item(),
        ],
    },
    Part {
        title: ("藏起来的细节", "Details when tucked"),
        items: &[
            row(
                "tuck.style",
                ("藏起来的样子", "How it looks when tucked"),
                Kind::Pick(&[
                    ("edge", "露一条边", "Edge"),
                    ("line", "一根细线", "Thin line"),
                    ("hidden", "完全不露", "Hidden"),
                ]),
            )
            .help(
                "「完全不露」时看不到岛，鼠标推到屏幕边缘照常唤醒",
                "Hidden shows nothing; pushing the pointer to the screen edge still wakes it",
            )
            .item(),
            Item::Own(Own {
                fields: lip,
                store: store_lip,
            }),
            row(
                "tuck.lip_width",
                ("露出宽度", "Strip width"),
                Kind::Slide {
                    min: TUCK_LIP_WIDTH_RANGE.0,
                    max: TUCK_LIP_WIDTH_RANGE.1,
                    step: 10.0,
                    unit: PIXELS,
                },
            )
            .when(|now| now.tuck.style != TuckStyle::Hidden && now.tuck.lip_width > 0.0)
            .item(),
        ],
    },
    Part {
        title: ("怎么回来", "Coming back"),
        items: &[
            row(
                "tuck.touched",
                ("鼠标移到隐藏的岛上", "Pointer on a tucked island"),
                Kind::Pick(&[
                    ("shows", "只露出岛", "Show the island"),
                    ("opens", "展开面板", "Open the panel"),
                ]),
            )
            .item(),
            row(
                "tuck.touch_delay_ms",
                ("停多久才露出", "Hover time before it slides out"),
                Kind::Slide {
                    min: 0.0,
                    max: 1_000.0,
                    step: 50.0,
                    unit: MILLISECONDS,
                },
            )
            .help(
                "快速擦过屏幕边不会弹出",
                "Brushing past the edge does not open it",
            )
            .item(),
            row(
                "tuck.shows_messages",
                ("有新消息时露出", "Slide out for new messages"),
                Kind::Toggle,
            )
            .item(),
            row(
                "tuck.retracts",
                ("鼠标移开后再次隐藏", "Tuck again when the pointer leaves"),
                Kind::Toggle,
            )
            .item(),
            row(
                "tuck.retract_delay_ms",
                ("再次隐藏前等待", "Wait before tucking again"),
                Kind::Slide {
                    min: 0.0,
                    max: 3_000.0,
                    step: 100.0,
                    unit: MILLISECONDS,
                },
            )
            .when(|now| now.tuck.retracts)
            .item(),
        ],
    },
];

fn when(now: &IslandSettings, _: &Facts, lang: Lang) -> Vec<Field> {
    let name = |when| match when {
        When::Never => "never",
        When::Scenes => "scenes",
        When::Idle => "idle",
    };
    let options = [
        ("never", ("不隐藏", "Never")),
        ("scenes", ("特定时候", "At chosen times")),
        ("idle", ("闲着就藏", "When idle")),
    ];
    let control = Control::Choice {
        options: options
            .map(|(id, words)| Opt::new(id, say(words, lang)))
            .into(),
        value: name(now.scenes.when()).into(),
        cards: false,
    };
    let help = say(
        (
            "「不隐藏」时手动贴边不受影响",
            "Tucking it by hand always works",
        ),
        lang,
    );
    let usual = name(IslandSettings::default().scenes.when());
    let title = say(("自动贴边隐藏", "Tuck automatically"), lang);
    vec![
        Field::new(key(WHEN), title, control)
            .help(help)
            .default(Value::Text(usual.into())),
    ]
}

fn store_when(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    let Value::Text(chosen) = value else {
        return false;
    };
    if path != WHEN {
        return false;
    }
    now.scenes.choose(match chosen.as_ref() {
        "idle" => When::Idle,
        "scenes" => When::Scenes,
        _ => When::Never,
    });
    true
}

fn usual_height(tuck: &TuckSettings) -> f64 {
    TuckSettings {
        lip_height: 0.0,
        ..*tuck
    }
    .strip_height()
}

fn lip(now: &IslandSettings, _: &Facts, lang: Lang) -> Vec<Field> {
    if now.tuck.style == TuckStyle::Hidden {
        return Vec::new();
    }
    let height = Control::Slider {
        value: now.tuck.strip_height(),
        limits: Limits {
            min: TUCK_LIP_HEIGHT_RANGE.0,
            max: TUCK_LIP_HEIGHT_RANGE.1,
            step: 1.0,
        },
        unit: say(PIXELS, lang),
        bound: None,
    };
    let narrow_help = (
        "两侧的点击直接给下面的窗口，比如浏览器的标签页",
        "Clicks on either side go to the window below, such as browser tabs",
    );
    vec![
        Field::new(key(HEIGHT), say(("露出高度", "Strip height"), lang), height)
            .default(Value::Number(usual_height(&now.tuck))),
        Field::new(
            key(NARROW),
            say(("只在中间露一小段", "Show only a middle part"), lang),
            Control::Toggle(now.tuck.lip_width > 0.0),
        )
        .help(say(narrow_help, lang))
        .default(Value::Flag(false)),
    ]
}

fn store_lip(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    match (path, value) {
        (HEIGHT, Value::Number(height)) => {
            let usual = usual_height(&now.tuck);
            now.tuck.lip_height = if *height == usual { 0.0 } else { *height };
        }
        (NARROW, Value::Flag(on)) => now.tuck.lip_width = if *on { NARROWED } else { 0.0 },
        _ => return false,
    }
    true
}
