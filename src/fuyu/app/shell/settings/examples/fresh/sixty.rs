use app_kernel::{Status, Why, supports_runtime};
use app_shell_settings::{Card, Offer, Source};
use fuyu_api::{PluginRuntime, Words};

use crate::demo::Demo;

pub const PAGES: &[&str] = &[
    "core-plugins", "other-plugins", "rust", "node", "long", "broken", "missing",
    "disabled", "mixed", "no-match", "focus", "empty", "offline", "waiting", "no-settings",
    "missing-row", "long-row", "faults",
    "key-rust", "key-node", "return", "loading",
    "home-tab", "first-tab", "shift-tab", "reopen", "escape", "crumb", "capsule-back", "query-return", "filtered-out",
    "layout", "wings", "desktop", "tray", "home", "closing",
];

const PLACED: &[&str] = &["layout", "wings", "desktop", "tray", "home", "closing"];

pub const SAMPLES: &[&str] = &[
    "core-plugins en dark 600x420 left-open",
    "other-plugins en light 600x420 right-open",
    "core-plugins zh soft-light 600x420 right-open",
    "other-plugins zh soft-dark 600x420 left-open",
    "core-plugins zh soft-light 1120x760 left-open",
    "other-plugins en soft-dark 1120x760 right-open",
    "core-plugins en light 1600x1000 right-closed",
    "other-plugins zh dark 1600x1000 left-closed",
    "rust en soft-light 600x420 right-open",
    "node en soft-dark 600x420 left-open",
    "long en light 600x420 left-open",
    "broken zh dark 600x420 right-open",
    "missing en dark 600x420 right-open",
    "waiting zh soft-light 600x420 left-open",
    "no-settings en light 600x420 right-open",
    "mixed en light 1120x760 left-closed",
    "no-match zh soft-dark 600x420 left-open",
    "focus en dark 600x420 left-closed",
    "empty zh light 600x420 right-open",
    "offline en soft-light 600x420 left-open",
    "disabled en light 600x420 right-open",
    "disabled zh soft-light 1120x760 left-open",
    "missing-row en soft-dark 600x420 left-open",
    "long-row en light 600x420 right-open",
    "faults en dark 600x420 right-open",
    "key-rust en light 600x420 left-closed",
    "key-node en light 600x420 left-closed",
    "return en light 600x420 left-closed",
    "shift-tab zh dark 600x420 right-open",
    "reopen zh dark 600x420 right-open",
];

const CASES: [(&str, &str, &str, &str); 8] = [
    ("air", "Aero 便笺", "Aero Notes", "notebook"),
    ("air-pro", "Aero 便笺", "Aero Notes", "notebook"),
    ("archive", "Archive 跨设备归档和备份", "Archive and Restore Documents Across All Your Devices with Automatic Background Backups", "archive"),
    ("atlas", "Atlas 地图", "Atlas", "map"),
    ("audio", "Audio 音频输出", "Audio output", "volume-2"),
    ("beacon", "Beacon 提醒", "Beacon", "bell"),
    ("bookmarks", "Bookmarks 书签", "Bookmarks", "bookmark"),
    ("bridge", "Bridge 设备连接", "Bridge", "cable"),
];

fn sample(card: &mut Card, at: usize, official: bool) {
    let (id, zh, en, icon) = CASES[at];
    let author = if official { "demo" } else { "@sky" };
    card.plugin = format!("{author}/{id}");
    card.icon = Some(icon.into());
    card.title = Words::new(zh.into(), en.into());
    card.summary = match at {
        0 | 1 => Words::new("快速记下灵感".into(), "Jot down an idea".into()),
        2 => Words::new("保留最近的备份".into(), "Keep a recent backup".into()),
        _ => Words::default(),
    };
    card.status = match at {
        0 => Status::Running,
        1 => Status::Idle,
        2 => Status::Off { why: Some(Why::User) },
        3 => Status::Broken { why: Status::NODE_UNAVAILABLE.into() },
        4 => Status::Broken { why: "启动失败 / Could not start · main.wasm: unknown import audio".into() },
        5 => Status::Waiting { why: "正在等日历 / Waiting for Calendar".into() },
        6 => Status::Off { why: Some(Why::Faults { detail: "同步超时 / Sync timed out".into() }) },
        _ => Status::Off { why: None },
    };
    card.settings = at != 7;
}

pub fn demo(page: &str) -> Demo {
    if page == "offline" {
        return Demo::new(true, false);
    }
    let mut demo = Demo::new(false, true);
    let facts = demo.facts();
    let (mut cards, mut entries) = (Vec::new(), Vec::new());
    if page != "empty" {
        for official in [true, false] {
            for (index, base) in facts.cards.iter().enumerate() {
                let mut card = base.clone();
                card.official = official;
                card.runtime = if index % 2 == 0 || index == 3 { PluginRuntime::Rust } else { PluginRuntime::Node };
                if (4..4 + CASES.len()).contains(&index) {
                    sample(&mut card, index - 4, official);
                } else if !official {
                    card.plugin = format!("@sky/{}", base.plugin.rsplit('/').next().unwrap_or_default());
                }
                if !supports_runtime(card.runtime) {
                    card.status = Status::Broken { why: Status::NODE_UNAVAILABLE.into() };
                }
                let entry = facts.entries.iter().find(|entry| entry.plugin == base.plugin);
                card.settings &= entry.is_some();
                if let Some(entry) = entry.filter(|_| card.settings) {
                    let mut entry = entry.clone();
                    entry.plugin.clone_from(&card.plugin);
                    entry.title.clone_from(&card.title);
                    entries.push(entry);
                }
                cards.push(card);
            }
        }
    }
    if PLACED.contains(&page) {
        demo.places = Some(places(&cards));
    }
    demo.fresh_plugins = Some((cards, entries));
    demo
}

pub fn places(cards: &[Card]) -> [Vec<Offer>; 4] {
    let mut made: [Vec<Offer>; 4] = Default::default();
    let offer = |key: String, title: (&str, &str), from: &Words| Offer { key, title: Words::new(title.0.into(), title.1.into()), from: from.clone() };
    for (at, card) in cards.iter().enumerate() {
        let (plugin, from) = (&card.plugin, &card.title);
        if at % 3 != 2 {
            made[0].push(offer(format!("{plugin}#bar"), ("状态", "Status"), from));
        }
        if at % 8 == 3 {
            made[0].push(offer(format!("{plugin}#count"), ("数字", "Count"), from));
        }
        if at % 2 == 0 {
            made[1].push(offer(format!("{plugin}#main"), (from.zh.as_str(), from.en.as_str()), from));
        }
        match at % 5 {
            0 => made[2].push(offer(format!("{plugin}#card"), ("小卡片", "Small card"), from)),
            1 => {
                for (id, title) in [("small", ("小卡片", "Small card")), ("large", ("大卡片", "Large card")), ("line", ("一行字", "One line"))] {
                    made[2].push(offer(format!("{plugin}#{id}"), title, from));
                }
            }
            _ => {}
        }
        if at % 6 == 1 {
            made[3].push(offer(plugin.clone(), ("卡片", "Card"), from));
        }
    }
    made
}

pub fn target(page: &str) -> &'static str {
    match page {
        "rust" => "plugin:demo/air",
        "node" => "plugin:demo/air-pro",
        "long" => "plugin:@sky/archive",
        "broken" => "plugin:demo/audio",
        "missing" => "plugin:@sky/atlas",
        "waiting" => "plugin:demo/beacon",
        "faults" => "plugin:demo/bookmarks",
        "no-settings" => "plugin:@sky/bridge",
        "other-plugins" | "disabled" | "mixed" => "other-plugins",
        page => PLACED.iter().find(|placed| **placed == page).unwrap_or(&"core-plugins"),
    }
}

pub fn filter(page: &str) -> Option<(&'static str, &'static str)> {
    match page {
        "disabled" => Some(("Off", "")),
        "missing-row" => Some(("On", "Atlas")),
        "long-row" => Some(("All", "archive rust")),
        "mixed" => Some(("Settings", "便笺 node @sky")),
        "no-match" => Some(("On", "Zebra")),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Window,
    Rust,
    Node,
}

pub fn keys(page: &str) -> Option<(Start, &'static [&'static str])> {
    const BACK: &str = if cfg!(target_os = "macos") { "cmd-[" } else { "alt-left" };
    match page {
        "home-tab" | "first-tab" => Some((Start::Window, &["tab"])),
        "shift-tab" => Some((Start::Window, &["shift-tab"])),
        "focus" => Some((Start::Rust, &[])),
        "key-rust" => Some((Start::Rust, &["enter"])),
        "key-node" => Some((Start::Node, &["enter"])),
        "return" | "query-return" => Some((Start::Node, &["enter", BACK])),
        "reopen" | "filtered-out" => Some((Start::Node, &["enter", BACK, "enter"])),
        "escape" => Some((Start::Node, &["enter", "escape"])),
        "crumb" => Some((Start::Node, &["enter", "tab", "tab", "enter"])),
        "capsule-back" => Some((Start::Node, &["enter", "tab", "tab", "tab", BACK])),
        _ => None,
    }
}
