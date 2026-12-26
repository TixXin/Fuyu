use app_kit::{
    Lang,
    form::{Field, FormSpec, Section},
};
use app_shell_core::{
    desktop::settings::Saved,
    settings::{IslandSettings, Language, LookSettings},
    tray::TraySettings,
    wing::WingSettings,
};
use gpui::SharedString;

use crate::{
    Facts, MacSettings, Offer, commands, deputy, desktop, island, language, look, mac, permissions,
    proxy::{self, Draft, Proxy},
    row::{Part, Say, say},
    spec, startup, tray, updates, wings,
};

const TRAY_TITLE: Say = if cfg!(target_os = "macos") {
    ("菜单栏", "Menu bar")
} else {
    ("托盘", "Tray")
};

pub const OVERVIEW: &str = "overview";
pub const CHANGED: &str = "changed";
pub const PLUGINS: &str = "plugins";
pub const MARKET: &str = "market";
pub const PLUGIN_SETTINGS: &str = "plugin-settings";
pub const SHORTCUTS: &str = "shortcuts";
pub const LOOK: &str = "look";
pub const DESKTOP: &str = "desktop";
pub const TRAY: &str = "tray";
pub const WINGS: &str = "wings";
pub const NETWORK: &str = "network";
pub const GENERAL: &str = "general";
pub const PERMISSIONS: &str = "permissions";
pub const UPDATES: &str = "updates";
pub const TROUBLE: &str = "trouble";

pub struct Page {
    pub id: &'static str,
    pub icon: &'static str,
    title: Say,
    help: Say,
    parts: &'static [Part],
}

pub struct Group {
    title: Say,
    pub pages: &'static [Page],
}

const fn drawn(id: &'static str, icon: &'static str, title: Say, help: Say) -> Page {
    of(id, icon, title, help, &[])
}

const fn of(
    id: &'static str,
    icon: &'static str,
    title: Say,
    help: Say,
    parts: &'static [Part],
) -> Page {
    Page {
        id,
        icon,
        title,
        help,
        parts,
    }
}

pub const GROUPS: &[Group] = &[
    Group {
        title: ("", ""),
        pages: &[
            drawn(OVERVIEW, "layout-dashboard", ("概览", "Overview"), ("", "")),
            drawn(
                CHANGED,
                "history",
                ("我改过的", "Changed by me"),
                (
                    "和默认不一样的都在这里，点每一行右边的箭头恢复",
                    "Everything that differs from the default. Use the arrow on a row to put it back",
                ),
            ),
        ],
    },
    Group {
        title: ("岛", "Island"),
        pages: &[
            drawn(LOOK, "palette", ("外观", "Look"), ("", "")),
            of(
                "opening",
                "mouse-pointer-click",
                ("展开与收起", "Opening and closing"),
                ("", ""),
                island::OPENING,
            ),
            of(
                "motion",
                "sparkles",
                ("动画", "Animation"),
                ("", ""),
                island::MOTION,
            ),
            of(
                "tuck",
                "panel-top-close",
                ("贴边隐藏", "Tucking away"),
                ("", ""),
                island::TUCK,
            ),
            of(
                "yielding",
                "gamepad-2",
                ("全屏与指定软件", "Full screen and apps"),
                ("", ""),
                island::YIELDING,
            ),
            of(
                "bar",
                "rectangle-horizontal",
                ("收起的岛", "Closed island"),
                ("", ""),
                island::BAR,
            ),
            of(
                "panel",
                "app-window",
                ("展开的面板", "Open panel"),
                ("", ""),
                island::PANEL,
            ),
            of(
                "keys",
                "keyboard",
                ("岛上按键", "Keys on the island"),
                ("", ""),
                island::KEYS,
            ),
            of(
                WINGS,
                "panel-right",
                ("侧边翼", "Side panels"),
                ("", ""),
                wings::PLACES,
            ),
            drawn(
                DESKTOP,
                "layout-grid",
                ("桌面组件", "Desktop widgets"),
                ("", ""),
            ),
            drawn(TRAY, "panel-bottom", TRAY_TITLE, ("", "")),
        ],
    },
    Group {
        title: ("插件", "Plugins"),
        pages: &[
            drawn(
                PLUGINS,
                "puzzle",
                ("已安装", "Installed"),
                (
                    "插件什么都能碰。它碰过什么，点开那一行看流水",
                    "Plugins can reach everything. Open a row to see what each one has touched",
                ),
            ),
            drawn(MARKET, "package", ("插件市场", "Plugin market"), ("", "")),
            drawn(
                PLUGIN_SETTINGS,
                "sliders-horizontal",
                ("插件设置", "Plugin settings"),
                ("", ""),
            ),
            drawn(
                SHORTCUTS,
                "command",
                ("快捷键", "Shortcuts"),
                (
                    "点一下格子再按新的组合键",
                    "Click a box, then press the new keys",
                ),
            ),
        ],
    },
    Group {
        title: ("系统", "System"),
        pages: &[
            drawn(GENERAL, "settings", ("通用", "General"), ("", "")),
            drawn(
                PERMISSIONS,
                "shield-check",
                ("系统权限", "System permissions"),
                (
                    "macOS 要你点头的几样。缺了哪样，对应的功能就用不了",
                    "What macOS wants you to allow. A feature whose permission is missing does not work",
                ),
            ),
            drawn(NETWORK, "globe", ("网络", "Network"), ("", "")),
            drawn(UPDATES, "refresh-cw", ("更新", "Updates"), ("", "")),
            drawn(
                TROUBLE,
                "life-buoy",
                ("出问题时", "Troubleshooting"),
                ("", ""),
            ),
        ],
    },
];

pub fn all() -> impl Iterator<Item = &'static Page> {
    GROUPS.iter().flat_map(|group| group.pages)
}

pub fn ids() -> impl Iterator<Item = &'static str> {
    all().map(|page| page.id)
}

pub fn find(id: &str) -> Option<&'static Page> {
    all().find(|page| page.id == id)
}

impl Group {
    pub fn title(&self, lang: Lang) -> SharedString {
        say(self.title, lang)
    }
}

pub struct Now<'a> {
    pub island: &'a IslandSettings,
    pub look: &'a LookSettings,
    pub language: Language,
    pub desktop: &'a Saved,
    pub tray: &'a TraySettings,
    pub tray_cards: &'a [Offer],
    pub wings: &'a WingSettings,
    pub mac: &'a MacSettings,
    pub is_mac: bool,
    pub proxy: &'a Proxy,
    pub draft: &'a Draft,
    pub facts: &'a Facts,
    pub lang: Lang,
}

impl Page {
    pub fn is_listed(&self, facts: &Facts) -> bool {
        match self.id {
            PERMISSIONS => !facts.permissions.is_empty(),
            MARKET => facts.shop.is_some(),
            _ => true,
        }
    }

    pub fn title(&self, lang: Lang) -> SharedString {
        say(self.title, lang)
    }

    pub fn help(&self, lang: Lang) -> SharedString {
        say(self.help, lang)
    }

    pub fn sections(&self, now: &Now) -> Vec<Section> {
        let mut sections = match self.id {
            CHANGED => return changed(now),
            LOOK => look::sections(now.look, &now.facts.fonts, now.lang),
            DESKTOP => desktop::sections(now.desktop, &now.facts.widgets, now.facts.waiting_cards, now.lang),
            TRAY => tray::sections(now.tray, now.tray_cards, now.lang),
            WINGS => {
                let mut sections = wings::sections(now.wings, now.lang);
                if wings::is_on(now.wings) {
                    sections.extend(self.parts.iter().filter_map(|part| made(part, now)));
                }
                sections
            }
            NETWORK => proxy::sections(now.proxy, now.draft, now.facts.proxy_password, now.lang),
            GENERAL => general(now),
            UPDATES => updates::sections(now.facts.updates.as_ref(), now.lang),
            PERMISSIONS => permissions::sections(&now.facts.permissions, now.lang),
            PLUGIN_SETTINGS => by_plugin(now).into_iter().map(|(_, made)| made).collect(),
            SHORTCUTS => commands::sections(&now.facts.commands, now.lang),
            _ => self
                .parts
                .iter()
                .filter_map(|part| made(part, now))
                .collect(),
        };
        sections.extend(mac::sections(self.id, now.mac, now.is_mac, now.lang));
        sections
    }

    pub fn form(&self, now: &Now, plugin: Option<&str>) -> FormSpec {
        let sections = match plugin {
            Some(plugin) if self.id == PLUGIN_SETTINGS => by_plugin(now)
                .into_iter()
                .filter(|(id, _)| id == plugin)
                .map(|(_, made)| made)
                .collect(),
            _ => self.sections(now),
        };
        FormSpec {
            name: self.title(now.lang),
            sections,
            search: false,
        }
    }
}

fn made(part: &Part, now: &Now) -> Option<Section> {
    let fields = part.fields(now.island, now.facts, now.lang);
    (!fields.is_empty()).then(|| Section {
        title: say(part.title, now.lang),
        hint: SharedString::default(),
        fields,
    })
}

fn general(now: &Now) -> Vec<Section> {
    let mut sections = vec![language::section(now.language, now.lang)];
    sections.extend(startup::sections(now.facts.at_login, now.lang));
    sections
}

pub fn by_plugin(now: &Now) -> Vec<(String, Section)> {
    let facts = now.facts;
    deputy::section(&facts.deputy, &facts.phones, &facts.hooks, now.lang)
        .map(|section| (deputy::KEY.to_owned(), section))
        .into_iter()
        .chain(spec::sections(&facts.entries, now.lang))
        .collect()
}

fn changed(now: &Now) -> Vec<Section> {
    let pages = all().filter(|page| page.id != CHANGED);
    let sections = pages.flat_map(|page| {
        let title = page.title(now.lang);
        page.sections(now).into_iter().map(move |section| Section {
            title: if section.title.is_empty() {
                title.clone()
            } else {
                format!("{title} · {}", section.title).into()
            },
            ..section
        })
    });
    sections
        .filter_map(|mut section| {
            section.fields.retain(Field::changed);
            (!section.fields.is_empty()).then_some(section)
        })
        .collect()
}
