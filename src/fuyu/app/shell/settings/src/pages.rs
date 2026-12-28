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
    Facts, MacSettings, Offer, commands, deputy, desktop, island, island_keys, language, look, mac, permissions,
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

pub const PROVIDERS: &str = "providers";
pub const LAYOUT: &str = "layout";
pub const DEVELOPER: &str = "developer";
pub const NOTICES: &str = "notices";

pub struct Page {
    pub id: &'static str,
    pub icon: &'static str,
    title: Say,
    help: Say,
    pub parts: &'static [Part],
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
        title: ("首页", "Home"),
        pages: &[
            drawn(OVERVIEW, "layout-dashboard", ("概览", "Overview"), ("", "")),
            drawn(CHANGED, "history", ("我改过的", "Changed by me"), (
                "点一行右边的箭头，恢复默认值",
                "Use the arrow on a row to restore its default",
            )),
        ],
    },
    Group {
        title: ("岛与外观", "Island and appearance"),
        pages: &[
            of(LOOK, "palette", ("外观", "Appearance"), ("", ""), island::CORNERS),
            of("bar", "rectangle-horizontal", ("收起的岛", "Closed island"), ("", ""), island::BAR),
            of("panel", "app-window", ("展开面板", "Open panel"), ("", ""), island::PANEL),
            of("opening", "mouse-pointer-click", ("展开与收起", "Opening and closing"), ("", ""), island::OPENING),
            of("motion", "sparkles", ("动画", "Animation"), ("", ""), island::MOTION),
            of("tuck", "panel-top-close", ("贴边隐藏", "Tucking away"), ("", ""), island::TUCK),
            of("yielding", "gamepad-2", ("全屏与软件", "Full screen and apps"), ("", ""), island::YIELDING),
            of(WINGS, "panel-right", ("侧边翼", "Side panels"), ("", ""), wings::PLACES),
            drawn(DESKTOP, "layout-grid", ("桌面组件", "Desktop widgets"), ("", "")),
            drawn(LAYOUT, "layout-panel-left", ("界面布局", "Plugin layout"), ("", "")),
        ],
    },
    Group {
        title: ("已装插件", "Installed plugins"),
        pages: &[drawn(PLUGINS, "puzzle", ("已装插件", "Installed plugins"), ("", ""))],
    },
    Group {
        title: ("谁当家", "Default handlers"),
        pages: &[drawn(PROVIDERS, "arrow-left-right", ("默认处理者", "Default handlers"), ("", ""))],
    },
    Group {
        title: ("快捷键", "Shortcuts"),
        pages: &[of(SHORTCUTS, "keyboard", ("快捷键", "Shortcuts"), ("", ""), island::KEYS)],
    },
    Group {
        title: ("插件市场", "Plugin market"),
        pages: &[drawn(MARKET, "package", ("发现与更新", "Discover and update"), ("", ""))],
    },
    Group {
        title: ("通用", "General"),
        pages: &[
            drawn(GENERAL, "settings", ("启动与语言", "Startup and language"), ("", "")),
            drawn(NOTICES, "bell", ("提醒", "Notifications"), ("", "")),
            drawn(TRAY, "panel-bottom", TRAY_TITLE, ("", "")),
            drawn(NETWORK, "globe", ("网络", "Network"), ("", "")),
            drawn(PERMISSIONS, "shield-check", ("系统权限", "System permissions"), ("", "")),
            drawn(UPDATES, "refresh-cw", ("关于与更新", "About and updates"), ("", "")),
            drawn(TROUBLE, "life-buoy", ("故障排查", "Troubleshooting"), ("", "")),
            drawn(DEVELOPER, "code-xml", ("开发者", "Developer"), ("", "")),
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
    all().find(|page| page.id == id || page.aliases().contains(&id))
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
    pub fn group(&self) -> &'static Group {
        GROUPS.iter().find(|group| group.pages.iter().any(|page| page.id == self.id))
            .expect("each settings page belongs to a group")
    }

    pub fn aliases(&self) -> &'static [&'static str] {
        match self.id {
            OVERVIEW => &["home"],
            LOOK => &["island", "theme", "themeStyle", "appearance", "Look"],
            "bar" => &["islandLayout", "islandDisplay"],
            "opening" => &["behavior"],
            "motion" => &["behaviorMotion"],
            "tuck" => &["behaviorTuck"],
            "yielding" => &["apps", "behaviorPower", "全屏与指定软件"],
            "panel" => &["展开的面板"],
            WINGS => &["sideDocks"],
            DESKTOP => &["desktopWidgets"],
            PLUGINS => &[PLUGIN_SETTINGS, "pluginSettings", "pluginsV3", "aboutPlugins", "installed", "插件设置", "已安装"],
            PROVIDERS => &["owner", "deputy", "agentApprovals", "谁当家", "默认处理者", "Default handlers", "审批", "允许", "approve", "allow"],
            SHORTCUTS => &["keys", "shortcutsIsland", "shortcutsReference", "岛上按键", "Keys on the island"],
            MARKET => &["pluginMarket", "插件市场", "Plugin market"],
            NETWORK => &["generalNetwork"],
            NOTICES => &["notice", "noticeCenter"],
            UPDATES => &["about", "aboutChangelog", "aboutHelp", "aboutContributors"],
            TROUBLE => &["diagnostics", "出问题时"],
            DEVELOPER => &["dev", "开发者模式"],
            _ => &[],
        }
    }

    pub fn is_listed(&self, facts: &Facts) -> bool {
        match self.id {
            PERMISSIONS => !facts.permissions.is_empty(),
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
            LOOK => {
                let mut sections = look::sections(now.look, &now.facts.fonts, now.lang);
                sections.extend(self.parts.iter().filter_map(|part| made(part, now)));
                sections
            }
            DESKTOP => desktop::sections(now.desktop, &now.facts.widgets, now.facts.waiting_cards, now.lang),
            TRAY => tray::sections(now.tray, now.tray_cards, now.lang),
            WINGS => {
                let mut sections = wings::sections(now.wings, now.lang);
                if wings::is_on(now.wings) {
                    let placed = self.parts.iter().filter_map(|part| made(part, now)).map(|section| wings::offered(section, now.wings));
                    sections.splice(1..1, placed);
                }
                sections
            }
            NETWORK => proxy::sections(now.proxy, now.draft, now.facts.proxy_password, now.lang),
            GENERAL => general(now),
            UPDATES => updates::sections(now.facts.updates.as_ref(), now.lang),
            PERMISSIONS => permissions::sections(&now.facts.permissions, now.lang),
            PLUGINS => spec::sections(&now.facts.entries, now.lang).into_iter().map(|(_, made)| made).collect(),
            PROVIDERS => deputy::section(
                &now.facts.deputy, &now.facts.phones, &now.facts.hooks, now.lang,
            ).into_iter().collect(),
            SHORTCUTS => {
                let (global, plugins): (Vec<_>, Vec<_>) = now.facts.commands.iter().cloned()
                    .partition(|command| command.plugin == island_keys::OWNER);
                let mut sections = commands::sections(&global, now.lang);
                sections.extend(self.parts.iter().filter_map(|part| made(part, now)));
                sections.extend(commands::sections(&plugins, now.lang));
                sections
            }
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
            Some(plugin) if self.id == PLUGINS => now.facts.entries.iter()
                .filter(|entry| entry.plugin == plugin)
                .flat_map(|entry| spec::sections(std::slice::from_ref(entry), now.lang))
                .map(|(_, section)| section)
                .collect(),
            None if self.id == PLUGINS => Vec::new(),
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
    let mut sections = startup::sections(now.facts.at_login, now.lang);
    sections.push(language::section(now.language, now.lang));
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

pub(crate) fn changed(now: &Now, mut plugins: Vec<Section>) -> Vec<Section> {
    let mut changed = Vec::new();
    for page in all().filter(|page| page.id != CHANGED) {
        let title = page.title(now.lang);
        let sections = if page.id == PLUGINS {
            std::mem::take(&mut plugins)
        } else {
            page.sections(now)
        };
        for mut section in sections {
            if page.id != PLUGINS {
                section.fields.retain(Field::changed);
            }
            if section.fields.is_empty() { continue; }
            section.title = if section.title.is_empty() {
                title.clone()
            } else {
                format!("{title} · {}", section.title).into()
            };
            changed.push(section);
        }
    }
    changed
}
