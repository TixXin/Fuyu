#[path = "demo/appearance.rs"]
mod appearance;
#[path = "demo/held.rs"]
mod held;
#[path = "demo/more.rs"]
mod more;
#[path = "demo/notices.rs"]
mod notices;
#[path = "demo/plugin_edit.rs"]
mod plugin_edit;
#[path = "demo/shop.rs"]
mod shop;

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use app_kernel::{Did, Status, Trace, Why};
use app_kit::{Spec, Theme};
use app_shell_core::{
    arbiter::notices::Notices,
    bar::items::{Offered, Placement},
    open::apps::{AppAction, AppRule},
    settings::{IslandSettings, Language, LookSettings},
    desktop::settings::Saved,
    tray::TraySettings,
    wing::WingSettings,
};
use app_shell_settings::{
    BarItemsSave, BarMove, BarMoveSave, Desk, LookError, LookReceipt, LookSnapshot,
    FreshFacts, PluginPatchError, PluginSnapshot, SecretError,
    NoticeEdit, NoticeSave, NoticeSaveError, NoticeSnapshot,
    Act, Answer, AtLogin, Card, Command, Deputy, Doing, Entry, Facts, Going, Good, Hitch, Level,
    DesktopSave, GeneralSave, MacSettings, Moved, Offer, Proxy, ProxyMode, Reopen, Reporting, Safe, Searching, Shop, Source, Step,
    Stock, Tell, Trouble, Watching, good_icon,
};
use fuyu_api::{Setting, SettingKind, Words};
use fuyu_system_desktop::permission;
use serde_json::{Value, json};

use held::Held;
use more::MORE;

type Kept = Arc<Mutex<BTreeMap<String, Value>>>;

pub struct Demo {
    held: Held,
    empty: bool,
    fresh: bool,
    pub fresh_plugins: Option<(Vec<Card>, Vec<Entry>)>,
    pub fresh_bar: Option<(Arc<Desk>, Vec<Offer>)>,
    pub places: Option<[Vec<Offer>; 4]>,
    notices: notices::Sample,
    appearance: appearance::Sample,
    plugin_edit: plugin_edit::Sample,
    secrets: more::Secrets,
    set: Kept,
    on: Kept,
}

impl Demo {
    pub fn new(empty: bool, fresh: bool) -> Self {
        Self {
            held: Held::default(), empty, fresh,
            fresh_plugins: None, fresh_bar: None, places: None,
            notices: notices::Sample::new(empty),
            appearance: appearance::Sample::default(),
            plugin_edit: plugin_edit::Sample::default(), secrets: more::Secrets::default(),
            set: Kept::default(), on: Kept::default(),
        }
    }
}

fn keep(kept: &Kept, key: String, value: Value) {
    kept.lock().unwrap_or_else(PoisonError::into_inner).insert(key, value);
}

fn words(zh: &str, en: &str) -> Words {
    Words::new(zh.into(), en.into())
}

fn accent() -> String {
    let color = Theme::new(&Spec::default()).colors.accent.to_rgb();
    let [red, green, blue] = [color.r, color.g, color.b].map(|part| (part * 255.0).round() as u8);
    format!("#{red:02x}{green:02x}{blue:02x}")
}

fn clock() -> Words {
    words("计时器", "Timer")
}

fn issues() -> Words {
    words("GitHub Issues", "GitHub Issues")
}

fn clipboard() -> Words {
    words("剪贴板历史", "Clipboard history")
}

fn drawing(plugin: &str) -> &'static str {
    let known = [
        ("timer", "timer"),
        ("clipboard", "clipboard-list"),
        ("weather", "cloud-sun"),
        ("issues", "circle-dot"),
    ];
    let found = known.into_iter().find(|(part, _)| plugin.contains(part));
    found.map_or("puzzle", |(_, icon)| icon)
}

fn card(plugin: &str, title: Words, summary: Words, status: Status) -> Card {
    Card {
        runtime: fuyu_api::PluginRuntime::Rust,
        plugin: plugin.into(),
        title,
        summary,
        version: "0.3.1".into(),
        icon: Some(drawing(plugin).into()),
        categories: Vec::new(),
        settings: !plugin.contains("issues"),
        status,
        part_of: None,
        head_off: false,
        official: !plugin.contains("weather"),
        slowed: false,
        services: Vec::new(),
        traces: Vec::new(),
    }
}

fn trace(did: Did, what: &str, times: u64, last: u64) -> Trace {
    Trace { did, what: what.into(), times, first: last, last }
}

fn family() -> Vec<Card> {
    let part = |id: &str, title: Words, summary: Words, status: Status| Card {
        icon: Some("bot".into()),
        categories: vec!["ai".into()],
        part_of: Some("demo/agents".into()),
        ..card(id, title, summary, status)
    };
    let head = Card {
        part_of: None,
        ..part(
            "demo/agents",
            words("AI 会话", "AI sessions"),
            words("各家 AI 代理的会话、审批和提问都在这里", "The sessions, approvals and questions of every AI agent"),
            Status::Running,
        )
    };
    let sees = |zh: &str, en: &str| words(&format!("把 {zh} 的会话接进来"), &format!("Brings in the sessions of {en}"));
    let mut other = part("@someone/agent-aider", words("Aider", "Aider"), sees("Aider", "Aider"), Status::Running);
    other.official = false;
    vec![
        head,
        part("demo/agent-notices", words("会话提醒", "Agent notices"), words("做完、出错或等你时弹提醒", "Banners when a session finishes, fails or waits"), Status::Running),
        part("demo/agent-history", words("会话历史", "Session history"), words("按天回看几天前的会话", "Browse the sessions of past days"), Status::Idle),
        part("demo/agent-claude", words("Claude Code", "Claude Code"), sees("Claude Code", "Claude Code"), Status::Running),
        part("demo/agent-codex", words("Codex", "Codex"), sees("Codex", "Codex"), Status::Running),
        part("demo/agent-kimi", words("Kimi Code", "Kimi Code"), sees("Kimi Code", "Kimi Code"), Status::NotNeeded),
        other,
    ]
}

fn cards(fresh: bool) -> Vec<Card> {
    let mut history = card(
        "demo/clipboard-history",
        clipboard(),
        words(
            "记住复制过的文字、图片和文件，随时找回来",
            "Remembers the text, pictures and files you copied",
        ),
        Status::Running,
    );
    history.traces = vec![
        trace(Did::Clipboard, "read content marked not to be recorded", 248, 1_798_100_000_000),
        trace(Did::Program, "ffmpeg.exe", 3, 1_798_000_000_000),
        trace(
            Did::OutsideWrite,
            "C:/Users/me/Pictures/Screenshots/a long folder name/**",
            12,
            1_797_900_000_000,
        ),
        trace(Did::Domain, "api.github.com", 40, 1_797_800_000_000),
    ];
    let broken = Status::Broken {
        why: "main.wasm: unknown import fuyu/net".into(),
    };
    let faults = Status::Off {
        why: Some(Why::Faults {
            detail: "panicked at src/lib.rs:41: index out of bounds".into(),
        }),
    };
    let mut all = vec![
        history,
        card(
            "demo/timer",
            clock(),
            words(
                "倒计时、番茄钟和秒表",
                "Countdowns, focus sessions and a stopwatch",
            ),
            Status::Idle,
        ),
        card(
            "demo/github-issues",
            issues(),
            words(
                "盯着几个仓库的 issue",
                "Watches the issues of a few repositories",
            ),
            faults,
        ),
        card(
            "@someone/weather",
            words("天气", "Weather"),
            words("今天和明后天的天气", "The weather today and the days after"),
            broken,
        ),
    ];
    if fresh {
        all.extend(family());
    }
    all.extend(MORE.iter().enumerate().map(|(at, (zh, en))| {
        let mut demo = card(&format!("demo/more-{at}"), words(zh, en), Words::default(), Status::Idle);
        if fresh {
            demo.summary = words("演示用的插件，不会真的运行", "A plugin for the preview. It does not run");
            demo.status = if at % 3 == 1 { Status::Off { why: None } } else { Status::Running };
        } else if at % 3 == 0 {
            demo.runtime = fuyu_api::PluginRuntime::Node;
            demo.status = Status::Off { why: Some(Why::User) };
        }
        demo
    }));
    if !fresh {
        for card in &mut all {
            card.icon = None;
            card.settings = true;
        }
    }
    all
}

fn open_keys() -> Setting {
    let field = json!({ "key": "openKeys", "kind": "hotkey", "title": { "zh": "打开它的快捷键", "en": "Shortcut that opens it" }, "command": "open" });
    serde_json::from_value(field).expect("a shortcut setting")
}

fn setting(key: &str, kind: SettingKind, title: Words, default: Value) -> Setting {
    Setting::new(key.into(), kind, title)
        .with_default(default)
        .with_help(None)
        .with_options(Vec::new())
        .with_min(None)
        .with_max(None)
        .with_systems(Vec::new())
        .with_extra(BTreeMap::new())
}

fn entry(plugin: &str, title: Words, settings: Vec<Setting>) -> Entry {
    Entry {
        plugin: plugin.into(),
        title,
        values: settings
            .iter()
            .map(|setting| (setting.key.clone(), setting.default.clone()))
            .collect(),
        settings,
    }
}

fn entries() -> Vec<Entry> {
    let mut keep = setting(
        "retentionDays",
        SettingKind::Choice,
        words("自动清理", "Clean up"),
        json!(0),
    );
    keep.options = vec![
        json!({ "value": 0, "zh": "不清理", "en": "Never" }),
        json!({ "value": 7, "zh": "7 天", "en": "7 days" }),
        json!({ "value": 30, "zh": "30 天", "en": "30 days" }),
    ];
    let mut history = entry(
        "demo/clipboard-history",
        clipboard(),
        vec![
            setting(
                "enabled",
                SettingKind::Toggle,
                words("记录复制的内容", "Record what you copy"),
                json!(true),
            ),
            keep,
            setting(
                "excludedApps",
                SettingKind::List,
                words(
                    "不记录这些程序复制的内容",
                    "Never record from these programs",
                ),
                json!([]),
            ),
            open_keys(),
        ],
    );
    history.values.insert("retentionDays".into(), json!(7));
    let folder = setting(
        "folder",
        SettingKind::Folder,
        words("记录存在哪", "Where the log goes"),
        json!(""),
    );
    let at = setting(
        "at",
        SettingKind::Time,
        words("每天提醒", "Remind me at"),
        json!("09:30"),
    );
    let days = setting(
        "days",
        SettingKind::Weekday,
        words("哪几天", "On these days"),
        json!([1, 2, 3, 4, 5]),
    );
    let color = setting(
        "color",
        SettingKind::Color,
        words("圆环颜色", "Ring colour"),
        json!(accent()),
    );
    let mut all = vec![
        history,
        entry("demo/timer", clock(), vec![at, days, color, folder]),
    ];
    all.extend(MORE.iter().enumerate().map(|(at, (zh, en))| {
        entry(&format!("demo/more-{at}"), words(zh, en), more::settings(at))
    }));
    all
}

fn offer(key: &str, title: Words, from: Words) -> Offer {
    Offer { key: key.into(), title, from }
}

fn command(plugin: &str, of: Words, id: &str, title: Words, key: &str) -> Command {
    Command {
        plugin: plugin.into(),
        plugin_title: of,
        id: id.into(),
        title,
        hint: Words::default(),
        key: key.into(),
        usual: key.into(),
        held_by: None,
        not_free: None,
    }
}

fn commands() -> Vec<Command> {
    let history = "demo/clipboard-history";
    let mut taken = command(
        "demo/timer",
        clock(),
        "start",
        words("开始计时", "Start the timer"),
        "Ctrl+Shift+W",
    );
    taken.held_by = Some(words("打开剪贴板历史", "Open clipboard history"));
    vec![
        command(
            history,
            clipboard(),
            "open",
            words("打开剪贴板历史", "Open clipboard history"),
            "Ctrl+Shift+W",
        ),
        command(
            history,
            clipboard(),
            "pause",
            words("暂停或继续记录剪贴板", "Pause or resume recording"),
            "",
        ),
        taken,
    ]
}

impl Demo {
    fn entries(&self) -> Vec<Entry> {
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.fresh_plugins.as_ref().map_or_else(entries, |(_, entries)| entries.clone());
        for entry in &mut all {
            for setting in &entry.settings {
                let value = match set.get(&format!("{} {}", entry.plugin, setting.key)) {
                    Some(Value::Null) => setting.default.clone(),
                    Some(value) => value.clone(),
                    None => continue,
                };
                entry.values.insert(setting.key.clone(), value);
            }
        }
        all
    }

    fn cards(&self) -> Vec<Card> {
        let on = self.on.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.fresh_plugins.as_ref().map_or_else(|| cards(self.fresh), |(cards, _)| cards.clone());
        for card in &mut all {
            match on.get(&card.plugin) {
                Some(Value::Bool(true)) => card.status = Status::Running,
                Some(_) => card.status = Status::Off { why: None },
                None => {}
            }
        }
        all
    }
}

impl Demo {
    #[allow(dead_code)]
    pub fn look_changes(&self) -> futures::channel::mpsc::UnboundedReceiver<()> {
        let (changed, changes) = futures::channel::mpsc::unbounded();
        self.appearance.kept().1.on_change(move |_| {
            let _ = changed.unbounded_send(());
        });
        changes
    }
}

impl Source for Demo {
    fn notices(&self) -> (Notices, Option<String>) {
        self.notices.read()
    }

    fn set_notices(&self, notices: &Notices) -> Result<Option<PathBuf>, String> {
        let desk = self.notices.desk().map_err(|_| "通知示例不可用 / Notification sample unavailable")?;
        desk.set_notices(notices)
    }

    fn edit_notices(&self, original: &Notices, edit: &NoticeEdit) -> Result<NoticeSave, NoticeSaveError> {
        self.notices.desk()?.edit_notices(original, edit)
    }

    fn notice_sources(&self) -> Vec<Offer> {
        self.notice_snapshot()
            .and_then(|snapshot| snapshot.sources().map(<[Offer]>::to_vec))
            .unwrap_or_default()
    }

    fn notice_snapshot(&self) -> Option<NoticeSnapshot> {
        self.notices.snapshot()
    }

    fn edit_notices_from(&self, original: &NoticeSnapshot, edit: &NoticeEdit) -> Result<NoticeSave, NoticeSaveError> {
        self.notices.edit(original, edit)
    }

    fn island(&self) -> (IslandSettings, Option<String>) {
        if let Some((desk, _)) = &self.fresh_bar {
            return desk.island();
        }
        self.held.island.read(|| {
            let mut settings = IslandSettings::default();
            if self.empty {
                return settings;
            }
            settings.open_delay_ms = 150.0;
            settings.scenes.apps = vec![AppRule {
                process: "cs2.exe".into(),
                name: "Counter-Strike 2".into(),
                action: AppAction::Both,
                only_when_filled: true,
            }];
            settings.tuck.lip_width = 160.0;
            settings
        })
    }

    fn set_island(&self, settings: &IslandSettings) -> Result<Option<PathBuf>, String> {
        match &self.fresh_bar {
            Some((desk, _)) => desk.set_island(settings),
            None => self.held.island.write(settings),
        }
    }

    fn arrange_bar(&self, original: &[Placement], proposed: &[Placement]) -> Result<BarMoveSave, String> {
        self.fresh_bar.as_ref().ok_or("bar item settings unavailable")?.0.arrange_bar(original, proposed)
    }

    fn clear_bar_items(&self, original: &[Placement], ids: &[String]) -> Result<BarMoveSave, String> {
        self.fresh_bar.as_ref().ok_or("bar item settings unavailable")?.0.clear_bar_items(original, ids)
    }

    fn save_bar_move(&self, plan: &BarMove, offered: &[Offered]) -> Result<BarMoveSave, String> {
        self.fresh_bar.as_ref().ok_or("bar item settings unavailable")?.0.save_bar_move(plan, offered)
    }

    fn island_snapshot(&self) -> app_shell_settings::IslandSnapshot {
        match &self.fresh_bar {
            Some((desk, _)) => desk.island_snapshot(),
            None => self.appearance.desk().island_snapshot(),
        }
    }

    fn edit_island(&self, edit: &app_shell_settings::IslandEdit) -> Result<Option<std::path::PathBuf>, app_shell_settings::IslandError> {
        let (desk, _) = self.fresh_bar.as_ref().ok_or(app_shell_settings::IslandError::Unavailable)?;
        desk.edit_island(edit)
    }

    fn set_bar_items(&self, original: &[Placement], next: &[Placement]) -> Result<BarItemsSave, String> {
        self.fresh_bar.as_ref().ok_or("bar item settings unavailable")?.0.set_bar_items(original, next)
    }

    fn reset_bar_item(&self, original: &[Placement], id: &str) -> Result<BarItemsSave, String> {
        self.fresh_bar.as_ref().ok_or("bar item settings unavailable")?.0.reset_bar_item(original, id)
    }

    fn reset_all_bar_items(&self, original: &[Placement]) -> Result<BarItemsSave, String> {
        self.fresh_bar.as_ref().ok_or("bar item settings unavailable")?.0.reset_all_bar_items(original)
    }

    fn look(&self) -> (LookSettings, Option<String>) {
        self.appearance.desk().look()
    }

    fn set_look(&self, settings: &LookSettings) -> Result<Option<PathBuf>, String> {
        self.appearance.desk().set_look(settings)
    }

    fn read_look(&self) -> Result<LookSnapshot, LookError> {
        self.appearance.desk().read_look()
    }

    fn theme_desk(&self) -> Option<&app_shell_settings::Desk> {
        Some(self.appearance.desk())
    }

    fn edit_look(&self, original: &LookSnapshot, key: &str, value: &app_kit::form::Value) -> LookReceipt {
        self.appearance.desk().edit_look(original, key, value)
    }

    fn reset_look(&self, original: &LookSnapshot, key: &str) -> LookReceipt {
        self.appearance.desk().reset_look(original, key)
    }

    fn desktop(&self) -> (Saved, Option<String>) {
        self.held.desktop.read(Saved::default)
    }

    fn set_desktop(&self, settings: &Saved) -> Result<Option<PathBuf>, String> {
        self.held.desktop.write(settings)
    }

    fn set_desktop_from(&self, original: &Saved, proposed: &Saved) -> Result<DesktopSave, String> {
        if self.desktop().0 != *original {
            return Ok(DesktopSave::Conflict);
        }
        self.held.desktop.write(proposed).map(|_| DesktopSave::Saved)
    }

    fn wings(&self) -> (WingSettings, Option<String>) {
        self.held.wings.read(WingSettings::default)
    }

    fn set_wings(&self, settings: &WingSettings) -> Result<Option<PathBuf>, String> {
        self.held.wings.write(settings)
    }

    fn mac(&self) -> (MacSettings, Option<String>) {
        self.held.mac.read(MacSettings::default)
    }

    fn set_mac(&self, settings: &MacSettings) -> Result<Option<PathBuf>, String> {
        self.held.mac.write(settings)
    }

    fn tray(&self) -> (TraySettings, Option<String>) {
        let cards = ["music", "agents", "tides", "tea"].map(str::to_owned);
        self.held.tray.read(|| TraySettings {
            cards: cards.to_vec(),
            ..TraySettings::default()
        })
    }

    fn set_tray(&self, settings: &TraySettings) -> Result<Option<PathBuf>, String> {
        self.held.tray.write(settings)
    }

    fn tray_cards(&self) -> Vec<Offer> {
        if let Some(places) = &self.places {
            return places[3].clone();
        }
        if self.empty {
            return Vec::new();
        }
        vec![
            offer(
                "music",
                words("正在播放", "Now playing"),
                words("音乐", "Music"),
            ),
            offer("agents", words("", ""), words("AI 会话", "AI sessions")),
            offer("tides", words("潮汐", "Tides"), words("赶海", "Shoreline")),
            offer("tea", words("", ""), words("泡茶", "Tea")),
            offer(
                "trains",
                words("下一班车", "Next train"),
                words("通勤", "Commute"),
            ),
        ]
    }

    fn language(&self) -> (Language, Option<String>) {
        self.held.language.read(|| Language::System)
    }

    fn set_language(&self, language: Language) -> Result<Option<PathBuf>, String> {
        self.held.language.write(&language)
    }

    fn set_language_from(&self, original: Language, proposed: Language) -> GeneralSave<Language> {
        let now = self.language().0;
        if now != original {
            return GeneralSave::Changed(now);
        }
        let _ = self.held.language.write(&proposed);
        GeneralSave::Saved
    }

    fn open_apps(&self) -> Vec<app_shell_native::OpenApp> {
        [("steam_osx", "Steam"), ("Keynote", "Keynote"), ("WeChat", "微信"), ("Google Chrome", "Google Chrome"), ("Code", "Visual Studio Code"), ("Music", "音乐")]
            .map(|(process, name)| app_shell_native::OpenApp { process: process.into(), name: name.into() })
            .into()
    }

    fn island_off(&self) -> bool {
        self.held.hidden.read(|| false).0
    }

    fn set_island_shown_from(&self, _: bool, proposed: bool) -> GeneralSave<bool> {
        let _ = self.held.hidden.write(&!proposed);
        GeneralSave::Saved
    }

    fn proxy(&self) -> (Proxy, Option<String>) {
        self.held.proxy.read(|| if self.empty { Proxy::default() } else {
            Proxy { mode: ProxyMode::Manual, host: "127.0.0.1".into(), port: Some(7890), ..Proxy::default() }
        })
    }

    fn set_proxy(&self, proxy: &Proxy) -> Result<Option<PathBuf>, String> {
        self.held.proxy.write(proxy)
    }

    fn set_proxy_password(&self, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn set_at_login(&self, on: bool) -> Result<(), String> {
        self.held.at_login.write(&if on { AtLogin::On } else { AtLogin::Off }).map(|_| ())
    }

    fn open_permission(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn watch_permissions(&self, _: Tell) -> Option<Watching> {
        None
    }

    fn facts(&self) -> Facts {
        if self.empty {
            let mut facts = Facts::default();
            facts.trouble.is_running = self.fresh;
            return facts;
        }
        let history = "demo/clipboard-history";
        Facts {
            shop: Some(shop::shop()),
            updates: Some(app_shell_settings::News {
                stage: app_shell_settings::Stage::Ready("0.6.0".into()),
                undone: Some(app_shell_settings::Undone { version: "0.5.9".into(), installed: true }),
                ..app_shell_settings::News::default()
            }),
            widgets: self.places.as_ref().map_or_else(|| self.tray_cards().into_iter().map(|card| Offer { key: format!("{}#card", card.key), ..card }).collect(), |places| places[2].clone()),
            waiting_cards: 2,
            roster: Default::default(),
            fonts: Vec::new(),
            proxy_password: Some(true),
            at_login: Some(self.held.at_login.read(|| AtLogin::Blocked).0),
            permissions: if self.fresh || cfg!(target_os = "macos") {
                vec![
                    (permission::ACCESSIBILITY, Some(permission::State::Granted)),
                    (permission::SCREEN_RECORDING, Some(permission::State::Missing)),
                    (permission::AUTOMATION, Some(permission::State::Unknown)),
                ]
            } else {
                Vec::new()
            },
            trouble: Trouble {
                safe: Some(Safe {
                    level: Level::Official,
                    crashed: true,
                }),
                is_running: true,
                step: Some(2),
            },
            entries: self.entries(),
            deputy: Deputy { chosen: self.held.deputy.read(|| None).0, ..Deputy::default() },
            hooks: Vec::new(),
            phones: ["8B2F-11C0-9D4E-73A6-52F1", "04CD-6A97-E1B3-2F58-90D4"]
                .map(|fingerprint| app_shell_settings::Phone {
                    public: fingerprint.into(),
                    name: "iPhone".into(),
                    fingerprint: fingerprint.into(),
                    since: "2026-12-20".into(),
                    may_allow: false,
                })
                .into(),
            cards: self.cards(),
            commands: self.held.commands(commands()),
            pages: if let Some(places) = &self.places { places[1].clone() } else if self.fresh_bar.is_some() { vec![
                offer("demo/timer#main", clock(), clock()),
                offer("demo/more-2#main", words("待办", "To-dos"), words("待办", "To-dos")),
                offer("demo/more-4#main", words("天气", "Weather"), words("天气", "Weather")),
            ] } else { vec![
                offer(&format!("{history}#main"), clipboard(), clipboard()),
                offer("demo/timer#main", clock(), clock()),
                offer("demo/github-issues#main", issues(), issues()),
            ] },
            bar: if let Some(places) = &self.places { places[0].clone() } else if let Some((_, offers)) = &self.fresh_bar { offers.clone() } else { vec![
                offer(
                    &format!("{history}#copied"),
                    words("刚复制的", "Just copied"),
                    clipboard(),
                ),
                offer("demo/timer#left", words("还剩多久", "Time left"), clock()),
            ] },
        }
    }

    fn fresh_facts(&self) -> FreshFacts {
        self.plugin_edit.read(self)
    }

    fn patch_plugin(
        &self, plugin: &str, expected: &PluginSnapshot, values: BTreeMap<String, Value>,
        clear: std::collections::BTreeSet<String>,
    ) -> Result<PluginSnapshot, PluginPatchError> {
        self.plugin_edit.patch(self, plugin, expected, values, clear)
    }

    fn is_secret_kept(&self, expected: &PluginSnapshot, key: &str) -> Result<bool, SecretError> {
        Ok(self.secrets.has(expected.plugin(), key))
    }

    fn keep_secret(&self, expected: &PluginSnapshot, key: &str, secret: Option<&str>) -> Result<(), SecretError> {
        self.secrets.keep(expected.plugin(), key, secret)
    }

    fn set(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        keep(&self.set, format!("{plugin} {key}"), value.unwrap_or_default());
        Ok(())
    }

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        self.held.deputy.write(&plugin.map(str::to_owned)).map(|_| ())
    }

    fn choose_hooks(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn set_key(&self, plugin: &str, command: &str, key: Option<&str>) -> Result<(), String> {
        let mut keys = self.held.keys.read(HashMap::default).0;
        keys.insert(format!("{plugin} {command}"), key.map(str::to_owned));
        self.held.keys.write(&keys).map(|_| ())
    }

    fn act(&self, plugin: &str, act: Act) -> Doing {
        if let Act::TurnOn | Act::TurnOff = act {
            keep(&self.on, plugin.to_owned(), json!(act == Act::TurnOn));
        }
        Box::pin(async { Ok(()) })
    }

    fn search(&self, _: Step) -> Searching {
        Box::pin(async { Ok(Answer::Looking) })
    }

    fn report(&self, _: bool) -> Reporting {
        Box::pin(async { "- Fuyu 0.5.0 on windows-x86_64\n- demo/timer 1.0.0 (Running)".into() })
    }

    fn copy_unrecorded(&self, _: &str) -> bool {
        false
    }

    fn reopen(&self, _: Reopen) -> Result<(), String> {
        Ok(())
    }
}
