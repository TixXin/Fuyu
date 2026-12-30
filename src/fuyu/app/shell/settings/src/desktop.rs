use app_kit::{
    Lang, Tone,
    form::{Control, Field, Section, Value},
};
use app_shell_core::desktop::{cards::Card, frame::Frame, ground::Home, settings::Saved};
use gpui::SharedString;
use serde::{Deserialize, Serialize};

use crate::{Offer, row::say};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Waiting {
    pub waiting: usize,
}

fn waits(count: usize, lang: Lang) -> SharedString {
    match (count, lang) {
        (0, _) => SharedString::default(),
        (count, Lang::Zh) => {
            format!("有 {count} 张旧卡片暂时没有对应的，已经留着，以后有了会自动摆回来").into()
        }
        (1, Lang::En) => {
            "1 old widget has no match yet. It is kept and comes back once it has one".into()
        }
        (count, Lang::En) => {
            format!("{count} old widgets have no match yet. They are kept and come back once they have one").into()
        }
    }
}

pub const PREFIX: &str = "desktop/";
pub const OLD: &str = "old_desktop";
const ON: &str = "on";
const LOCKED: &str = "locked";
const CARD: &str = "card/";
const CLICK_THROUGH: &str = "click_through/";
const REMOVE: &str = "remove/";

fn key(name: &str) -> SharedString {
    format!("{PREFIX}{name}").into()
}

fn split(widget: &str) -> Option<(&str, &str)> {
    widget.rsplit_once('#')
}

fn is_there(now: &Saved, widget: &str) -> bool {
    split(widget).is_some_and(|(plugin, widget)| now.cards.has(plugin, widget))
}

pub fn is_on(now: &Saved, widget: &str) -> bool {
    is_there(now, widget)
}

pub fn card_key(widget: &str) -> SharedString {
    key(&format!("{CARD}{widget}"))
}

pub fn is_card(key: &str) -> bool {
    key.strip_prefix(PREFIX).is_some_and(|name| name.starts_with(CARD))
}

pub fn remove_key(id: &str) -> SharedString {
    key(&format!("{REMOVE}{id}"))
}

pub fn remove_id(key: &str) -> Option<&str> {
    key.strip_prefix(PREFIX)?.strip_prefix(REMOVE)
}

pub fn is_remove(key: &str) -> bool {
    remove_id(key).is_some()
}

pub fn copies_of(now: &Saved, card_key_value: &str) -> usize {
    let Some(widget) = card_key_value.strip_prefix(PREFIX).and_then(|name| name.strip_prefix(CARD)) else {
        return 0;
    };
    let Some((plugin, name)) = split(widget) else { return 0 };
    now.cards.items.iter().filter(|card| card.plugin == plugin && card.widget == name).count()
}

pub fn sections(now: &Saved, widgets: &[Offer], waiting: usize, lang: Lang) -> Vec<Section> {
    let main = Section {
        title: say(("桌面组件", "Desktop widgets"), lang),
        hint: waits(waiting, lang),
        fields: vec![
            Field::new(
                key(ON),
                say(("在桌面上显示组件", "Show widgets on the desktop"), lang),
                Control::Toggle(now.settings.on),
            )
            .help(say(
                (
                    "组件贴在桌面图标那一层，不挡别的窗口",
                    "Widgets sit at the level of the desktop icons, behind your windows",
                ),
                lang,
            ))
            .default(Value::Flag(false)),
            Field::new(
                key(LOCKED),
                say(("锁定位置和大小", "Lock position and size"), lang),
                Control::Toggle(now.settings.locked),
            )
            .help(say(
                (
                    "锁住以后拖不动、也改不了大小",
                    "Widgets can no longer be moved or resized",
                ),
                lang,
            ))
            .default(Value::Flag(false)),
        ],
    };
    let mut sections = vec![main];
    if !widgets.is_empty() {
        sections.push(available(now, widgets, lang));
    }
    if !now.cards.items.is_empty() {
        sections.push(instances(now, widgets, lang));
    }
    sections
}

fn available(now: &Saved, widgets: &[Offer], lang: Lang) -> Section {
    let limit = say(
        (
            "桌面上已经放满了，先移除一个",
            "The desktop is full; remove a widget first",
        ),
        lang,
    );
    let fields = widgets
        .iter()
        .map(|offer| {
            let is_on = is_there(now, &offer.key);
            let field_key = card_key(&offer.key);
            let copies = copies_of(now, &field_key);
            let mut field = Field::new(
                field_key,
                offer.name(lang),
                Control::Toggle(is_on),
            )
            .default(Value::Flag(false));
            if copies > 1 {
                let warn = match lang {
                    Lang::Zh => format!("当前有 {copies} 份，关掉会全部拿走，也可以在下面单独移除某一份"),
                    Lang::En => format!("{copies} copies on the desktop; turning off removes all of them, or remove a single copy below"),
                };
                field = field.help(warn);
            }
            if now.cards.is_full() && !is_on {
                field = field.blocked(limit.clone());
            }
            field
        })
        .collect();
    Section {
        title: say(("桌面上的组件", "On the desktop"), lang),
        hint: say(
            if !now.settings.on {
                ("上面的总开关还关着，打开它，下面放好的才会出现在桌面上", "The switch above is off. Turn it on to see these on the desktop")
            } else {
                (
                    "打开就放到桌面上。拖动挪位置，拖边角改大小，右键能再放一份。关掉会拿走同一种的全部",
                    "Turn one on to put it on the desktop. Drag to move, drag an edge to resize, right-click to add a copy. Turning it off removes every copy",
                )
            },
            lang,
        ),
        fields,
    }
}

fn location(card: &Card, several: bool, lang: Lang) -> SharedString {
    if !card.frame.is_good() {
        return say(("等待放到桌面上", "Waiting for a spot on the desktop"), lang);
    }
    let Frame { left, top, width, height } = card.frame;
    let mut place = match lang {
        Lang::Zh => format!("离左边 {left:.0}、离上边 {top:.0} · 大小 {width:.0} × {height:.0}"),
        Lang::En => format!("{left:.0} from the left, {top:.0} from the top · {width:.0} × {height:.0}"),
    };
    if several && let Some((_, size)) = card.home.key.split_once(':') {
        let size = size.replace('x', " × ");
        place = match lang {
            Lang::Zh => format!("{place} · 在 {size} 的屏幕上"),
            Lang::En => format!("{place} · on the {size} display"),
        };
    }
    place.into()
}

fn instances(now: &Saved, widgets: &[Offer], lang: Lang) -> Section {
    let cards = &now.cards.items;
    let several = cards.iter().any(|card| card.home != cards[0].home);
    let mut fields = Vec::with_capacity(cards.len() * 2);
    for card in cards {
        let kind = format!("{}#{}", card.plugin, card.widget);
        let offer = widgets.iter().find(|offer| offer.key == kind);
        let is_missing = offer.is_none();
        let name = offer
            .map(|offer| offer.name(lang))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| kind.clone().into());
        let copies = cards.iter().filter(|other| other.plugin == card.plugin && other.widget == card.widget).count();
        let title = if copies > 1 { format!("#{} · {name}", card.id).into() } else { name };
        let mut field = Field::new(
            key(&format!("{CLICK_THROUGH}{}", card.id)),
            title.clone(),
            Control::Toggle(card.click_through),
        )
        .help(location(card, several, lang))
        .default(Value::Flag(false));
        if is_missing && !card.click_through {
            field = field.blocked(say(
                (
                    "来源插件已停用或卸载，不能开启鼠标穿透，可以直接移除",
                    "The source plugin is off or uninstalled; click-through cannot be turned on. You can remove this copy",
                ),
                lang,
            ));
        }
        fields.push(field);
        if is_missing || copies > 1 {
            let (label, confirm, row_title) = if is_missing {
                (
                    say(("移除残留卡片", "Remove leftover"), lang),
                    say(("再点一次移除", "Press again to remove"), lang),
                    match lang {
                        Lang::Zh => format!("清理 · {title}"),
                        Lang::En => format!("Clean up · {title}"),
                    },
                )
            } else {
                (
                    say(("移除这一份", "Remove this copy"), lang),
                    say(("再点一次移除", "Press again to remove"), lang),
                    match lang {
                        Lang::Zh => format!("单副本 · {title}"),
                        Lang::En => format!("Single copy · {title}"),
                    },
                )
            };
            fields.push(Field::new(
                remove_key(&card.id),
                row_title,
                Control::Button { label, tone: Tone::Danger, confirm: Some(confirm) },
            ));
        }
    }
    Section {
        title: say(("让鼠标穿过去", "Click through"), lang),
        hint: say(
            (
                "打开后点它等于点它下面的桌面。想临时用一下，把鼠标放上去按住 Shift，等边框亮起",
                "Clicks go to the desktop below. To use the widget for a moment, hover over it and hold Shift until its border lights up",
            ),
            lang,
        ),
        fields,
    }
}

pub fn store(now: &mut Saved, key: &str, value: &Value) -> bool {
    let (Some(name), Value::Flag(on)) = (key.strip_prefix(PREFIX), value) else {
        return false;
    };
    if let Some(id) = name.strip_prefix(CLICK_THROUGH) {
        return now.cards.set_click_through(id, *on);
    }
    match name {
        ON => now.settings.on = *on,
        LOCKED => now.settings.locked = *on,
        _ => {
            let Some((plugin, widget)) = name.strip_prefix(CARD).and_then(split) else {
                return false;
            };
            if !*on {
                now.cards
                    .items
                    .retain(|card| card.plugin != plugin || card.widget != widget);
            } else if !now.cards.has(plugin, widget) {
                let added = now
                    .cards
                    .add(plugin, widget, Home::default(), Frame::default());
                return added.is_some();
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_copy_can_be_restored_even_when_the_plugin_is_off() {
        let mut saved = Saved::default();
        saved.settings.locked = true;
        for left in [16.0, 400.0] {
            let frame = Frame::new(left, 32.0, 208.0, 144.0);
            saved.cards.add("p", "w", Home::default(), frame);
        }
        let before = saved.clone();
        let one = "desktop/click_through/1";
        let two = "desktop/click_through/2";
        assert!(store(&mut saved, one, &Value::Flag(true)));
        assert!(store(&mut saved, two, &Value::Flag(true)));
        let offer = crate::tests::source::offer("p#w");
        for lang in [Lang::Zh, Lang::En] {
            let offers = std::slice::from_ref(&offer);
            let rows = sections(&saved, offers, 0, lang).pop().unwrap().fields;
            assert_eq!(
                rows.iter().map(|row| row.key.clone()).collect::<Vec<_>>(),
                [one.into(), remove_key("1"), two.into(), remove_key("2")],
            );
            assert_ne!(rows[0].title, rows[2].title);
            assert!(rows[0].title.ends_with(offer.name(lang).as_ref()));
            assert_ne!(rows[0].help, rows[2].help);
            assert!([&rows[0], &rows[2]].iter().all(|row| row.changed() && row.blocked.is_empty()));
        }
        let missing = sections(&saved, &[], 0, Lang::Zh).pop().unwrap().fields;
        assert_eq!(missing.len(), 4);
        assert!(missing[0].title.contains("p#w"));
        assert!(!store(&mut saved, "desktop/click_through/3", &Value::Flag(false)));
        assert!(!store(&mut saved, one, &Value::Text("false".into())));
        assert!(store(&mut saved, one, &Value::Flag(false)));
        assert!(saved.cards.get("2").unwrap().click_through);
        assert!(store(&mut saved, two, &Value::Flag(false)));
        assert_eq!(saved, before);
    }
}
