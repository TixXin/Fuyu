use app_kit::{
    Lang, Opt,
    form::{Control, Field, Section, Value},
};
use app_shell_core::tray::{CardOffer, MAX_CARDS, TraySettings, TrayStyle, shown_cards, turn_card};
use gpui::SharedString;

use crate::{
    Offer,
    row::{Choice, Say, say},
};

pub const PREFIX: &str = "tray/";
const VISIBLE: &str = "visible";
const STYLE: &str = "style";
const CARD: &str = "card/";

const STYLES: [(TrayStyle, Choice); 3] = [
    (TrayStyle::Entry, ("entry", "入口型", "Quick actions")),
    (TrayStyle::Status, ("status", "状态型", "Status")),
    (TrayStyle::Compact, ("compact", "精简型", "Compact")),
];

fn key(name: &str) -> SharedString {
    format!("{PREFIX}{name}").into()
}

fn style(now: TrayStyle, lang: Lang) -> Control {
    let named = |(_, (id, zh, en)): &(TrayStyle, Choice)| Opt::new(*id, say((zh, en), lang));
    let picked = STYLES.iter().find(|(one, _)| *one == now);
    Control::Choice {
        options: STYLES.iter().map(named).collect(),
        value: picked.map_or("entry", |(_, (id, ..))| *id).into(),
        cards: false,
    }
}

fn offers(cards: &[Offer]) -> Vec<CardOffer> {
    cards
        .iter()
        .map(|offer| CardOffer {
            plugin: offer.key.clone(),
            empty: false,
        })
        .collect()
}

pub fn is_card(key: &str) -> bool {
    key.strip_prefix(PREFIX).is_some_and(|name| name.starts_with(CARD))
}

pub fn card_key(plugin: &str) -> SharedString {
    key(&format!("{CARD}{plugin}"))
}

pub fn is_full(now: &TraySettings, cards: &[Offer]) -> bool {
    shown_cards(&now.cards, &offers(cards)).len() >= MAX_CARDS
}

const fn icon_section() -> Say {
    if cfg!(target_os = "macos") {
        ("菜单栏图标", "Menu bar icon")
    } else {
        ("托盘图标", "Tray icon")
    }
}

const fn visible_title() -> Say {
    if cfg!(target_os = "macos") {
        ("在菜单栏显示图标", "Show icon in the menu bar")
    } else {
        ("在托盘显示图标", "Show icon in the system tray")
    }
}

const fn visible_help() -> Say {
    if cfg!(target_os = "macos") {
        (
            "图标隐藏后，再次打开浮屿会弹出这一页",
            "While the icon is hidden, opening Fuyu again brings up this page",
        )
    } else {
        (
            "图标隐藏后，从开始菜单或快捷方式再次打开浮屿会弹出这一页",
            "While the icon is hidden, opening Fuyu again from the Start menu or a shortcut brings up this page",
        )
    }
}

const fn style_title() -> Say {
    if cfg!(target_os = "macos") {
        ("菜单栏卡片样式", "Menu bar card style")
    } else {
        ("托盘卡片样式", "Tray card style")
    }
}

pub fn sections(now: &TraySettings, cards: &[Offer], lang: Lang) -> Vec<Section> {
    let hidden_hint = if now.visible {
        SharedString::default()
    } else {
        say(
            if cfg!(target_os = "macos") {
                (
                    "菜单栏图标已隐藏，下面的卡片样式和插件卡片将在重新显示图标后生效",
                    "The menu bar icon is hidden. The card style and plugin cards below apply once the icon is shown again",
                )
            } else {
                (
                    "托盘图标已隐藏，下面的卡片样式和插件卡片将在重新显示图标后生效",
                    "The tray icon is hidden. The card style and plugin cards below apply once the icon is shown again",
                )
            },
            lang,
        )
    };
    let main = Section {
        title: say(icon_section(), lang),
        hint: hidden_hint,
        fields: vec![
            Field::new(
                key(VISIBLE),
                say(visible_title(), lang),
                Control::Toggle(now.visible),
            )
            .help(say(visible_help(), lang))
            .default(Value::Flag(true)),
            Field::new(key(STYLE), say(style_title(), lang), style(now.style, lang))
                .help(say(
                    (
                        "左键点图标弹出的卡片，右键弹系统菜单",
                        "The card that opens on left-click; right-click opens the system menu",
                    ),
                    lang,
                ))
                .default(Value::Text("entry".into())),
        ],
    };
    if cards.is_empty() {
        return vec![main];
    }
    let full = is_full(now, cards);
    let limit = say(
        (
            "最多同时显示 4 张，先关掉一张",
            "Up to 4 cards at once; turn one off first",
        ),
        lang,
    );
    let fields = cards
        .iter()
        .map(|offer| {
            let is_on = now.cards.iter().any(|picked| picked == &offer.key);
            let mut field = Field::new(
                card_key(&offer.key),
                offer.name(lang),
                Control::Toggle(is_on),
            )
            .default(Value::Flag(false));
            if full && !is_on {
                field = field.blocked(limit.clone());
            }
            field
        })
        .collect();
    vec![
        main,
        Section {
            title: say(("插件卡片", "Plugin cards"), lang),
            hint: if now.visible {
                say(
                    (
                        "按打开的先后排列，最多同时显示 4 张",
                        "Shown in the order you turn them on, up to 4 at once",
                    ),
                    lang,
                )
            } else {
                say(
                    (
                        "图标隐藏期间仍可预先调整（最多 4 张），重新显示图标后生效",
                        "You can adjust these while the icon is hidden (up to 4); they apply once it is shown again",
                    ),
                    lang,
                )
            },
            fields,
        },
    ]
}

pub fn store(settings: &mut TraySettings, cards: &[Offer], key: &str, value: &Value) -> bool {
    match (key.strip_prefix(PREFIX), value) {
        (Some(VISIBLE), Value::Flag(on)) => settings.visible = *on,
        (Some(STYLE), Value::Text(id)) => {
            let Some((picked, _)) = STYLES.iter().find(|(_, (one, ..))| *one == id.as_ref()) else {
                return false;
            };
            settings.style = *picked;
        }
        (Some(rest), Value::Flag(on)) => {
            let Some(plugin) = rest.strip_prefix(CARD) else {
                return false;
            };
            let known = cards.iter().any(|offer| offer.key == plugin)
                || (!*on && settings.cards.iter().any(|picked| picked == plugin));
            if !known {
                return false;
            }
            let Ok(next) = turn_card(&settings.cards, &offers(cards), plugin, *on) else {
                return false;
            };
            settings.cards = next;
        }
        _ => return false,
    }
    *settings = settings.clone().cleaned();
    true
}
