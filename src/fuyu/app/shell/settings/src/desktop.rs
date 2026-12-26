use app_kit::{
    Lang,
    form::{Control, Field, Section, Value},
};
use app_shell_core::desktop::{frame::Frame, ground::Home, settings::Saved};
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

fn key(name: &str) -> SharedString {
    format!("{PREFIX}{name}").into()
}

fn split(widget: &str) -> Option<(&str, &str)> {
    widget.rsplit_once('#')
}

fn is_there(now: &Saved, widget: &str) -> bool {
    split(widget).is_some_and(|(plugin, widget)| now.cards.has(plugin, widget))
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
                    "锁定后拖不动，里面的按钮照常能点",
                    "Locked widgets do not move; their buttons still work",
                ),
                lang,
            ))
            .default(Value::Flag(false)),
        ],
    };
    if widgets.is_empty() {
        return vec![main];
    }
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
            let mut field = Field::new(
                key(&format!("{CARD}{}", offer.key)),
                offer.name(lang),
                Control::Toggle(is_on),
            )
            .default(Value::Flag(false));
            if now.cards.is_full() && !is_on {
                field = field.blocked(limit.clone());
            }
            field
        })
        .collect();
    vec![
        main,
        Section {
            title: say(("桌面上的组件", "On the desktop"), lang),
            hint: say(
                (
                    "打开就放到桌面空的地方。拖动可以挪，拖边角改大小，右键有更多操作",
                    "Turning one on puts it in a free spot. Drag to move it, drag an edge to resize it, right-click for more",
                ),
                lang,
            ),
            fields,
        },
    ]
}

pub fn store(now: &mut Saved, key: &str, value: &Value) -> bool {
    let (Some(name), Value::Flag(on)) = (key.strip_prefix(PREFIX), value) else {
        return false;
    };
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
