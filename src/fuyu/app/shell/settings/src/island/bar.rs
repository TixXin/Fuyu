use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
};
use app_shell_core::{
    bar::{
        closed::{BORROW_SECONDS, Content},
        items::{Placement, Zone},
        room::{MAX_STRIP_PERCENT, MIN_FIXED_WIDTH, MIN_STRIP_PERCENT, WidthMode},
    },
    settings::{CornerSplit, IslandForm, IslandSettings, MAX_BAR_CORNER_RADIUS},
};
use gpui::SharedString;

use crate::{
    Facts,
    row::{Item, Kind, Own, PERCENT, PIXELS, Part, key, row, say},
};

const WHERE: &str = "bar_items.";

pub(super) const SCALE: Kind = Kind::Slide {
    min: 0.75,
    max: 1.4,
    step: 0.05,
    unit: (" 倍", "×"),
};

const GESTURES: Kind = Kind::Drop(&[
    ("none", "什么都不做", "Do nothing"),
    ("toggle-expand", "展开或收起", "Open or close"),
    ("volume-up", "调高音量", "Volume up"),
    ("volume-down", "调低音量", "Volume down"),
    ("media-play-pause", "播放或暂停", "Play or pause"),
    ("media-previous", "上一首", "Previous track"),
    ("media-next", "下一首", "Next track"),
]);

pub const PARTS: &[Part] = &[
    Part {
        title: ("收起的岛上放什么", "On the closed island"),
        items: &[
            row(
                "closed.content",
                ("显示方式", "What to show"),
                Kind::Pick(&[
                    ("auto", "自动", "Automatic"),
                    ("fixed", "固定", "Only my picks"),
                    ("borrow", "固定，急事借用", "My picks, urgent first"),
                ]),
            )
            .help(
                "固定时只放下面选的，别的不会自己冒出来",
                "With your own picks, nothing else appears by itself",
            )
            .item(),
            Item::Own(Own {
                fields: picks,
                store: store_picks,
            }),
            row(
                "closed.mark",
                ("有事没处理时", "When something is waiting"),
                Kind::Pick(&[
                    ("dot", "小色点", "Dot"),
                    ("glow", "边缘发光", "Glowing edge"),
                    ("none", "不提示", "Nothing"),
                ]),
            )
            .when(|now| now.closed.content != Content::Auto)
            .item(),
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
            Item::Own(super::corners::BAR),
            row(
                "bar_corner_radius",
                ("收起的岛圆角", "Collapsed island corners"),
                Kind::Slide {
                    min: 0.0,
                    max: MAX_BAR_CORNER_RADIUS,
                    step: 1.0,
                    unit: PIXELS,
                },
            )
            .help(
                "悬浮时四个角一起变，贴着屏幕顶边时只变下面两个",
                "A floating island changes all four corners. One on the top edge changes only the lower two",
            )
            .when(|now| now.bar_corners.split == CornerSplit::All)
            .item(),
            row(
                "collapsed_scale",
                ("收起的岛整体缩放", "Scale of the closed island"),
                SCALE,
            )
            .item(),
            row(
                "bar_resize",
                ("拖边缘改大小", "Resize by dragging the edge"),
                Kind::Drop(&[
                    ("alt", "按住 Alt 拖", "Hold Alt and drag"),
                    ("hold", "长按后拖", "Press and hold, then drag"),
                    ("hover", "停一下就能拖", "Rest on the edge, then drag"),
                    ("off", "不能拖", "Off"),
                ]),
            )
            .item(),
            row(
                "side_height",
                ("贴在左右两边时多高", "Height on a side edge"),
                Kind::Pick(&[("content", "跟着内容", "Fit the content"), ("panel", "跟面板一样", "As tall as the panel")]),
            )
            .item(),
        ],
    },
    Part {
        title: ("翻页", "Paging"),
        items: &[
            row(
                "hover_switch",
                ("鼠标停在页签上就换页", "Point at a tab to switch"),
                Kind::Toggle,
            )
            .item(),
            row(
                "hover_switch_delay_ms",
                ("停多久才换", "How long to point"),
                Kind::Slide {
                    min: 0.0,
                    max: 1_000.0,
                    step: 50.0,
                    unit: (" 毫秒", " ms"),
                },
            )
            .when(|now| now.hover_switch)
            .item(),
            row(
                "wheel_switch",
                ("在页签栏上滚滚轮换页", "Scroll on the tabs to switch"),
                Kind::Toggle,
            )
            .item(),
            row(
                "wheel_modifier",
                ("按住它在面板任意处滚轮换页", "Hold to switch by scrolling anywhere"),
                Kind::Pick(&[("off", "不用", "Off"), ("alt", "Alt", "Alt"), ("ctrl", "Ctrl", "Ctrl"), ("shift", "Shift", "Shift")]),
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
        items: &[
        row(
            "form",
            ("岛的样子", "Island shape"),
            Kind::Pick(&[
                ("auto", "跟随机型", "Match the computer"),
                ("top", "贴着顶边", "On the top edge"),
                ("pill", "悬浮胶囊", "Floating pill"),
                ("notch", "刘海", "Notch"),
            ]),
        )
        .item(),
        row(
            "margin_y",
            ("离顶边多远", "Distance from the top"),
            Kind::Slide {
                min: 0.0,
                max: 160.0,
                step: 2.0,
                unit: PIXELS,
            },
        )
        .help("岛还可以直接拖着换位置", "You can also drag the island to move it")
        .when(|now| now.form != IslandForm::Notch)
        .item(),
        row(
            "menu_bar_placement",
            ("和菜单栏怎么放", "With the menu bar"),
            Kind::Pick(&[("below", "放在菜单栏下面", "Below it"), ("notch", "盖在菜单栏上", "Over it")]),
        )
        .item(),
        row(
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
        .item(),
        ],
    },
];

const PICKS: &str = "closed.items";
const BORROW: &str = "closed.borrow_seconds";

fn picks(now: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
    if now.closed.content == Content::Auto {
        return Vec::new();
    }
    let mut options: Vec<Opt> = facts.bar.iter().map(|item| Opt::new(item.key.clone(), item.name(lang))).collect();
    let gone = now.closed.items.iter().filter(|id| !facts.bar.iter().any(|item| item.key == **id));
    options.extend(gone.map(|id| Opt::new(id.clone(), id.clone())));
    let mut fields = Vec::new();
    if options.is_empty() {
        let none = Control::Note(app_kit::Tone::Dim);
        fields.push(Field::new(key("closed.none"), say(("装了插件，这里就有得选", "Install plugins to have something to pick"), lang), none));
    } else {
        let values = now.closed.items.iter().map(|id| SharedString::from(id.clone())).collect();
        let help = ("最多四样。还没选时，先照自动的放", "Up to four. Until you pick, it works like Automatic");
        fields.push(Field::new(key(PICKS), say(("平时放什么", "Your picks"), lang), Control::Multi { options, values })
            .help(say(help, lang)).default(Value::Many(Vec::new())));
    }
    if now.closed.content == Content::Borrow {
        let seconds = |n: u8| Opt::new(n.to_string(), format!("{n}{}", say((" 秒", " s"), lang)));
        let control = Control::Choice {
            options: BORROW_SECONDS.into_iter().map(seconds).collect(),
            value: now.closed.borrow_seconds.to_string().into(),
            cards: false,
        };
        fields.push(Field::new(key(BORROW), say(("急事借用多久", "Urgent items stay for"), lang), control)
            .default(Value::Text("5".into())));
    }
    fields
}

fn store_picks(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    match (path, value) {
        (PICKS, Value::Many(all)) => {
            now.closed.items = all.iter().map(ToString::to_string).collect();
            now.closed = now.closed.clone().cleaned();
            for placed in &mut now.bar_items {
                if now.closed.items.contains(&placed.id) {
                    (placed.hidden, placed.in_more) = (false, false);
                }
            }
            true
        }
        (BORROW, Value::Text(chosen)) => match chosen.parse() {
            Ok(seconds) if BORROW_SECONDS.contains(&seconds) => {
                now.closed.borrow_seconds = seconds;
                true
            }
            _ => false,
        },
        _ => false,
    }
}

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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{IslandEdit, island};

    fn gestures(settings: &IslandSettings, lang: Lang) -> Vec<Field> {
        PARTS.iter()
            .flat_map(|part| part.fields(settings, &Facts::default(), lang))
            .filter(|field| field.key.starts_with("island/gestures."))
            .collect()
    }

    #[test]
    fn all_four_triggers_start_unbound_and_offer_only_supported_actions_in_both_languages() {
        let settings = IslandSettings::default();
        for lang in [Lang::Zh, Lang::En] {
            let fields = gestures(&settings, lang);
            assert_eq!(fields.len(), 4);
            for trigger in ["double_click", "middle_click", "wheel_up", "wheel_down"] {
                let path = key(&format!("gestures.{trigger}"));
                let field = fields.iter().find(|field| field.key == path).unwrap();
                let Control::Select { options, value, .. } = &field.control else { panic!() };
                assert_eq!(value.as_ref(), "none");
                assert!(!field.changed());
                let mut ids: Vec<&str> = options.iter().map(|opt| opt.id.as_ref()).collect();
                ids.sort_unstable();
                assert_eq!(ids, [
                    "media-next", "media-play-pause", "media-previous", "none",
                    "toggle-expand", "volume-down", "volume-up",
                ]);
                assert!(options.iter().all(|opt|
                    !opt.label.is_empty() && opt.label.is_ascii() == (lang == Lang::En)
                ));
            }
        }
    }

    #[test]
    fn dormant_bindings_cannot_be_picked_for_another_trigger_or_reselected_after_replacement() {
        let mut settings: IslandSettings = serde_json::from_value(json!({
            "gestures": {"double_click": "open-search", "middle_click": "screenshot"}
        })).unwrap();
        for before in [true, false] {
            for field in gestures(&settings, Lang::En) {
                let Control::Select { options, value, .. } = field.control else { panic!() };
                for option in options {
                    if matches!(option.id.as_ref(), "open-search" | "screenshot") {
                        assert!(before && option.id == value);
                    }
                }
            }
            if before {
                for path in ["gestures.double_click", "gestures.middle_click"] {
                    assert!(island::store(&mut settings, &Facts::default(), &key(path), &Value::Text("media-next".into())));
                }
            }
        }
    }

    #[test]
    fn opening_the_form_and_editing_other_fields_preserves_raw_bindings() {
        let mut raw = json!({"gestures": {
            "double_click": "command:node/p:go:now", "middle_click": "command:rust/p:run",
            "wheel_down": "future-action", "future_trigger": "other"
        }});
        let mut expected = raw.clone();
        let facts = Facts::default();
        for (path, value) in [
            ("shows_more", Value::Flag(false)),
            ("gestures.wheel_up", Value::Text("volume-up".into())),
        ] {
            let shown: IslandSettings = serde_json::from_value(raw.clone()).unwrap();
            let fields = gestures(&shown, Lang::En);
            for trigger in ["double_click", "middle_click"] {
                let name = key(&format!("gestures.{trigger}"));
                let field = fields.iter().find(|field| field.key == name).unwrap();
                let id = raw["gestures"][trigger].as_str().unwrap();
                assert_eq!(field.control.value(), Some(Value::Text(id.to_owned().into())));
            }
            let mut next = shown.clone();
            let name = key(path);
            assert!(island::store(&mut next, &facts, &name, &value));
            let edit = IslandEdit::plan(&raw, &shown, &mut next, &facts, &name, &value, [false; 2]).unwrap();
            edit.apply(&mut raw).unwrap();
            if path == "shows_more" {
                expected["shows_more"] = json!(false);
            } else {
                expected["gestures"]["wheel_up"] = json!("volume-up");
            }
            assert_eq!(raw, expected);
        }
    }
}
