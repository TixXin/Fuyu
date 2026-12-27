use std::sync::Arc;

use app_kernel::{Preferences, Status};
use app_kit::Lang;
use app_shell_core::bar::items::{Placement, Zone};
use app_shell_settings::{Desk, Offer, Source, backups::{Backup, Reason}};
use app_shell_ui::Island;
use fuyu_api::{PluginRuntime, Words};
use futures::{StreamExt, channel::mpsc};
use gpui::{App, AppContext, Entity};

use crate::{demo::Demo, island};

pub struct Sample {
    pub plugin: &'static str,
    point: &'static str,
    title: (&'static str, &'static str),
    pub icon: &'static str,
    runtime: PluginRuntime,
}

impl Sample {
    pub fn key(&self) -> String {
        format!("{}#{}", self.plugin, self.point)
    }

    pub fn name(&self, lang: Lang) -> &'static str {
        if lang == Lang::Zh { self.title.0 } else { self.title.1 }
    }
}

fn samples(scene: &str) -> Vec<Sample> {
    if matches!(scene, "empty" | "home-empty") {
        return Vec::new();
    }
    let mut items = vec![
        Sample { plugin: "demo/timer", point: "left", title: ("计时器", "Timer"), icon: "timer", runtime: PluginRuntime::Rust },
        Sample { plugin: "demo/more-2", point: "count", title: ("待办", "To-dos"), icon: "list-checks", runtime: PluginRuntime::Rust },
        Sample { plugin: "demo/more-4", point: "now", title: ("天气", "Weather"), icon: "cloud-sun", runtime: PluginRuntime::Node },
    ];
    if scene == "home-long" {
        let title = ("跨时区天气和未来十天逐小时降水趋势", "International weather and hourly rainfall for the next ten days");
        items[2].title = title;
        items.push(Sample { plugin: "demo/more-9", point: "forecast", title, icon: "cloud-rain", runtime: PluginRuntime::Rust });
    }
    if matches!(scene, "rich" | "home-rich" | "home-many") {
        let more = [
            ("demo/more-1", "calendar-days", ("日历", "Calendar")), ("demo/more-3", "music", ("音乐", "Music")),
            ("demo/more-5", "clipboard", ("剪贴板历史", "Clipboard history")), ("demo/more-6", "bot", ("AI 会话", "AI sessions")),
            ("demo/more-7", "globe", ("世界时钟", "World clock")), ("demo/more-8", "message-square", ("消息", "Messages")),
            ("demo/more-9", "folder-down", ("文件中转", "File shelf")),
        ];
        items.extend(more.into_iter().enumerate().map(|(at, (plugin, icon, title))| Sample {
            plugin, point: "bar", title, icon, runtime: if at % 2 == 0 { PluginRuntime::Node } else { PluginRuntime::Rust },
        }));
    }
    if scene == "home-many" {
        items.extend((0..24).map(|_| Sample { plugin: "demo/more-10", point: "x", title: ("组件", "Item"), icon: "box", runtime: PluginRuntime::Rust }));
    }
    items
}

pub fn backups() -> Vec<Backup> {
    const HOUR: i64 = 3_600_000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_millis() as i64);
    [(2, Reason::Asked, "0.5.0", 3_400_000), (31, Reason::Update, "0.4.4", 3_100_000), (240, Reason::BeforeRestore, "0.4.3", 2_900_000)].map(|(hours, reason, version, bytes)| {
        let mut backup = Backup::default();
        backup.name = format!("{hours}");
        backup.version = version.into();
        backup.made_at = now - hours * HOUR;
        backup.reason = reason;
        backup.files = 128;
        backup.bytes = bytes;
        backup
    }).into()
}

pub fn arrangement() -> Vec<Placement> {
    let place = |id: &str, zone| Placement::new(id, zone);
    let off = |id: &str| Placement { hidden: true, ..Placement::new(id, Zone::Right) };
    vec![
        place("demo/timer#left", Zone::Left),
        place("demo/more-2#count", Zone::Center),
        place("demo/more-7#bar", Zone::Right),
        place("demo/more-4#now", Zone::Right),
        Placement { in_more: true, ..place("demo/more-1#bar", Zone::Right) },
        off("demo/more-3#bar"), off("demo/more-5#bar"), off("demo/more-6#bar"), off("demo/more-8#bar"), off("demo/more-9#bar"),
    ]
}

pub fn setup(source: &mut Demo, scene: &str, kept: &Preferences) -> Vec<Sample> {
    let items = samples(scene);
    let mut facts = source.facts();
    let mut offers = Vec::new();
    for item in &items {
        let title = Words::new(item.title.0.into(), item.title.1.into());
        let mut from = title.clone();
        if let Some(card) = facts.cards.iter_mut().find(|c| c.plugin == item.plugin) {
            card.status = Status::Running;
            card.runtime = item.runtime;
            card.icon = Some(item.icon.into());
            if scene == "home-long" && item.point == "forecast" {
                card.title = Words::new("雨量观测站".into(), "Rain gauge".into());
            }
            from.clone_from(&card.title);
        }
        offers.push(Offer { key: item.key(), title, from });
    }
    if scene == "home-missing" {
        let title = Words::new("日历".into(), "Calendar".into());
        offers.push(Offer { key: "demo/more-3#date".into(), title: title.clone(), from: title });
    }
    source.fresh_plugins = Some((facts.cards, facts.entries));
    source.fresh_bar = Some((Arc::new(Desk::new(kept.clone())), offers));
    items
}

pub fn seed(scene: &str, kept: &Preferences) -> Result<(), String> {
    let mut saved = Vec::new();
    match scene {
        "home-missing" | "home-offline" => {
            saved.push(Placement::new("demo/away#time", Zone::Center));
            saved.push(Placement::new("demo/github-issues#count", Zone::Right));
            if scene == "home-missing" {
                saved.push(Placement::new("demo/more-3#date", Zone::Right));
                saved.push(Placement { in_more: true, ..Placement::new(&samples(scene)[1].key(), Zone::Left) });
            }
        }
        "rich" | "home-rich" | "look" | "bar" | "panel" | "motion" => saved = arrangement(),
        "home-hidden" => {
            saved.extend(samples(scene).iter().map(|sample| Placement {
                hidden: true, ..Placement::new(&sample.key(), Zone::Left)
            }));
        }
        _ => return Ok(()),
    }
    kept.set("island", &serde_json::json!({"bar_items":saved}))
}

pub fn make(
    source: &Demo, items: &[Sample], kept: &Preferences, lang: Lang, cx: &mut App,
) -> Entity<Island> {
    let island = island::made(lang, items, source.island().0, cx);
    let Some((desk, _)) = &source.fresh_bar else { return island };
    let desk = Arc::downgrade(desk);
    let (changed, mut changes) = mpsc::unbounded();
    kept.on_change(move |part| {
        if part == "island" {
            let _ = changed.unbounded_send(());
        }
    });
    let real = island.clone();
    cx.spawn(async move |cx| {
        while changes.next().await.is_some() {
            let Some(desk) = desk.upgrade() else { break };
            let (settings, error) = cx.background_spawn(async move { desk.island() }).await;
            if error.is_none() {
                cx.update(|cx| real.update(cx, |island, cx| island.set_settings(settings, cx)));
            }
        }
    }).detach();
    island
}
