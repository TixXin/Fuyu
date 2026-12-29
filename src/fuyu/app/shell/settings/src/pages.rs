use app_kit::{
    Lang,
    form::Section,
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
    title: Say,
    pub parts: &'static [Part],
}

pub struct Group {
    title: Say,
    pub pages: &'static [Page],
}

const fn drawn(id: &'static str, title: Say) -> Page {
    of(id, title, &[])
}

const fn of(id: &'static str, title: Say, parts: &'static [Part]) -> Page {
    Page { id, title, parts }
}

const MAC_ONLY: &str = "island/menu_bar_placement";

pub const GROUPS: &[Group] = &[
    Group {
        title: ("首页", "Home"),
        pages: &[
            drawn(OVERVIEW, ("概览", "Overview")),
            drawn(CHANGED, ("我改过的", "Changed by me")),
        ],
    },
    Group {
        title: ("岛与外观", "Island and appearance"),
        pages: &[
            of(LOOK, ("外观", "Appearance"), island::CORNERS),
            of("bar", ("收起的岛", "Closed island"), island::BAR),
            of("panel", ("展开面板", "Open panel"), island::PANEL),
            of("glance", ("浮笺", "Glance"), island::GLANCE),
            of("opening", ("展开与收起", "Opening and closing"), island::OPENING),
            of("motion", ("动画", "Animation"), island::MOTION),
            of("tuck", ("贴边隐藏", "Tucking away"), island::TUCK),
            of("yielding", ("全屏与软件", "Full screen and apps"), island::YIELDING),
            of(WINGS, ("侧边翼", "Side panels"), wings::PLACES),
            drawn(DESKTOP, ("桌面组件", "Desktop widgets")),
            drawn(LAYOUT, ("界面布局", "Plugin layout")),
        ],
    },
    Group {
        title: ("已装插件", "Installed plugins"),
        pages: &[drawn(PLUGINS, ("已装插件", "Installed plugins"))],
    },
    Group {
        title: ("谁当家", "Default handlers"),
        pages: &[drawn(PROVIDERS, ("默认处理者", "Default handlers"))],
    },
    Group {
        title: ("快捷键", "Shortcuts"),
        pages: &[of(SHORTCUTS, ("快捷键", "Shortcuts"), island::KEYS)],
    },
    Group {
        title: ("插件市场", "Plugin market"),
        pages: &[drawn(MARKET, ("发现与更新", "Discover and update"))],
    },
    Group {
        title: ("通用", "General"),
        pages: &[
            drawn(GENERAL, ("启动与语言", "Startup and language")),
            drawn(NOTICES, ("提醒", "Notifications")),
            drawn(TRAY, TRAY_TITLE),
            drawn(NETWORK, ("网络", "Network")),
            drawn(PERMISSIONS, ("系统权限", "System permissions")),
            drawn(UPDATES, ("关于与更新", "About and updates")),
            drawn(TROUBLE, ("故障排查", "Troubleshooting")),
            drawn(DEVELOPER, ("开发者", "Developer")),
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
        if !now.is_mac {
            for section in &mut sections {
                section.fields.retain(|field| field.key != MAC_ONLY);
            }
        }
        sections.extend(mac::sections(self.id, now.mac, now.is_mac, now.lang));
        sections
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
