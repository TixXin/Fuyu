use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashSet},
    rc::Rc,
};

use app_kit::{
    Lang, Size, Tone,
    button::{Button, ButtonStyle},
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
    icon::IconSource,
    stack::Stack,
    text::Text,
};
use app_shell_ui::{Deed, HeaderEntry, Host, PageEntry, Standing};
use gpui::{
    AnyElement, App, Bounds, IntoElement, ParentElement, Pixels, SharedString, Styled, Window,
    canvas, div,
};

pub const PAGE_WITH_ACTIONS: &str = "rust-pier/notes";
pub const PAGE_WITHOUT_ACTIONS: &str = "node-pier/quiet";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dataset {
    Icons4,
    Wide350,
    Four80More,
    Mixed12,
    LateTail,
}

#[derive(Clone)]
pub enum ControlKind {
    IconOnly {
        icon: &'static str,
        zh: &'static str,
        en: &'static str,
    },
    TextButton {
        icon: &'static str,
        zh: &'static str,
        en: &'static str,
        primary: bool,
    },
    Menu {
        icon: &'static str,
        zh: &'static str,
        en: &'static str,
        items: &'static [(&'static str, &'static str, &'static str)],
    },
}

#[derive(Clone)]
pub struct ActionSpec {
    pub key: &'static str,
    pub plugin: &'static str,
    pub page_scoped: bool,
    pub starts_loaded: bool,
    pub kind: ControlKind,
}

impl ActionSpec {
    pub fn label(&self, lang: Lang) -> &'static str {
        match (&self.kind, lang) {
            (ControlKind::IconOnly { zh, .. }, Lang::Zh)
            | (ControlKind::TextButton { zh, .. }, Lang::Zh)
            | (ControlKind::Menu { zh, .. }, Lang::Zh) => zh,
            (ControlKind::IconOnly { en, .. }, Lang::En)
            | (ControlKind::TextButton { en, .. }, Lang::En)
            | (ControlKind::Menu { en, .. }, Lang::En) => en,
        }
    }

    pub fn entry(&self) -> HeaderEntry {
        HeaderEntry {
            key: self.key.into(),
            plugin: self.plugin.into(),
            pages: if self.page_scoped {
                vec![PAGE_WITH_ACTIONS.into()]
            } else {
                Vec::new()
            },
        }
    }
}

const VIEW_MENU_ITEMS: &[(&str, &str, &str)] = &[
    ("compact", "紧凑行距", "Compact rows"),
    ("timestamps", "显示时间戳", "Show timestamps"),
    ("tail-choice", "视图菜单末项", "View menu tail"),
];

const STATUS_MENU_ITEMS: &[(&str, &str, &str)] = &[
    ("all", "全部录音", "All recordings"),
    ("unfiled", "仅看未归档", "Unfiled only"),
    ("conflicts", "同名冲突", "Duplicate names"),
    ("tail-status", "筛选菜单末项", "Filter menu tail"),
];

const AUDIT_MENU_ITEMS: &[(&str, &str, &str)] = &[
    ("checksum", "核对校验和", "Check digests"),
    ("missing", "缺失封面", "Missing covers"),
    ("tail-audit", "审计菜单末项", "Audit menu tail"),
];

fn icon_action(
    key: &'static str,
    plugin: &'static str,
    page_scoped: bool,
    starts_loaded: bool,
    icon: &'static str,
    zh: &'static str,
    en: &'static str,
) -> ActionSpec {
    ActionSpec {
        key,
        plugin,
        page_scoped,
        starts_loaded,
        kind: ControlKind::IconOnly { icon, zh, en },
    }
}

fn text_action(
    key: &'static str,
    plugin: &'static str,
    page_scoped: bool,
    starts_loaded: bool,
    icon: &'static str,
    zh: &'static str,
    en: &'static str,
    primary: bool,
) -> ActionSpec {
    ActionSpec {
        key,
        plugin,
        page_scoped,
        starts_loaded,
        kind: ControlKind::TextButton {
            icon,
            zh,
            en,
            primary,
        },
    }
}

fn menu_action(
    key: &'static str,
    plugin: &'static str,
    page_scoped: bool,
    starts_loaded: bool,
    icon: &'static str,
    zh: &'static str,
    en: &'static str,
    items: &'static [(&'static str, &'static str, &'static str)],
) -> ActionSpec {
    ActionSpec {
        key,
        plugin,
        page_scoped,
        starts_loaded,
        kind: ControlKind::Menu {
            icon,
            zh,
            en,
            items,
        },
    }
}

pub fn actions_for(dataset: Dataset) -> Vec<ActionSpec> {
    match dataset {
        Dataset::Icons4 => vec![
            icon_action("rust-note/pin", "rust-note", true, false, "pin", "置顶当前记录", "Pin current note"),
            icon_action("node-note/pin", "node-note", true, false, "pin", "置顶当前记录", "Pin current note"),
            icon_action("rust-global/refresh", "rust-global", false, false, "refresh-cw", "刷新全部索引", "Refresh all indexes"),
            icon_action("node-global/export", "node-global", false, false, "download", "导出归档清单", "Export archive list"),
        ],
        Dataset::Wide350 => vec![text_action(
            "rust-pier/batch-transcribe-export",
            "rust-pier",
            true,
            false,
            "sparkles",
            "立即将当前北码头全部未归档原声批量转写并导出归档清单",
            "Batch transcribe and export unfiled North Pier takes",
            true,
        )],
        Dataset::Four80More => vec![
            text_action("rust-pier/sync", "rust-pier", true, false, "refresh-cw", "同步录音", "Sync log", false),
            text_action("node-pier/sync", "node-pier", true, false, "refresh-cw", "同步录音", "Sync log", false),
            menu_action("rust-global/filter", "rust-global", false, false, "filter", "筛选条件", "Filters", STATUS_MENU_ITEMS),
            text_action("node-global/export", "node-global", false, false, "download", "导出清单", "Export", false),
            text_action("rust-global/share", "rust-global", false, false, "share-2", "分享链接", "Share", false),
            text_action("node-global/archive-tail", "node-global", false, false, "archive", "归档末项", "Archive", false),
        ],
        Dataset::Mixed12 => vec![
            text_action("rust-pier/quick-sync", "rust-pier", true, false, "refresh-cw", "同步原声", "Sync take", false),
            text_action("node-pier/quick-sync", "node-pier", true, false, "refresh-cw", "同步原声", "Sync take", false),
            menu_action("rust-pier/view-menu", "rust-pier", true, false, "sliders-horizontal", "视图选项", "View menu", VIEW_MENU_ITEMS),
            icon_action("node-pier/pin", "node-pier", true, false, "pin", "置顶本页", "Pin page"),
            icon_action("rust-global/search", "rust-global", false, false, "search", "全局检索", "Global search"),
            menu_action("node-global/status-menu", "node-global", false, false, "filter", "状态筛选", "Status filter", STATUS_MENU_ITEMS),
            text_action("rust-global/batch-tag", "rust-global", false, false, "tag", "批量打标签", "Batch tag", false),
            text_action("node-global/verify", "node-global", false, false, "check", "校验哈希", "Verify hash", false),
            icon_action("rust-global/copy", "rust-global", false, false, "copy", "复制摘要", "Copy digest"),
            text_action("node-global/share", "node-global", false, false, "share-2", "生成分享外链", "Create share link", false),
            menu_action("rust-global/audit-menu", "rust-global", false, false, "list", "审计菜单", "Audit menu", AUDIT_MENU_ITEMS),
            text_action("node-global/final-export", "node-global", false, false, "archive", "第十二项导出归档确认", "Item 12 Export Archive", true),
        ],
        Dataset::LateTail => vec![
            icon_action("rust-pier/pin", "rust-pier", true, true, "pin", "置顶当前记录", "Pin current note"),
            text_action("node-pier/sync", "node-pier", true, true, "refresh-cw", "同步录音", "Sync log", false),
            text_action("rust-global/export", "rust-global", false, true, "download", "导出清单", "Export", false),
            text_action(
                "node-global/late-fourth",
                "node-global",
                false,
                false,
                "sparkles",
                "迟到加载的长操作汇总按钮",
                "Late arriving wide status action",
                true,
            ),
            text_action("rust-global/share", "rust-global", false, true, "share-2", "分享链接", "Share", false),
            text_action(
                "node-global/late-tail",
                "node-global",
                false,
                false,
                "archive",
                "迟到末项最终归档",
                "Late tail final archive",
                false,
            ),
        ],
    }
}

pub fn pages_for(lang: Lang, count: usize, height: Option<f64>) -> Vec<PageEntry> {
    let say = |zh: &'static str, en: &'static str| if lang == Lang::Zh { zh } else { en };
    let mut pages = vec![
        PageEntry {
            key: PAGE_WITH_ACTIONS.into(),
            plugin: "rust-pier".into(),
            title: say(
                "北码头潮汐与夜间录音修订日志（含页内操作）",
                "North Pier Tide & Night Field Recording Revision Log",
            )
            .into(),
            icon: IconSource::Name("audio-lines".into()),
            rank: Some(1),
            height,
            takes_files: false,
            standing: Standing::Ready,
        },
        PageEntry {
            key: PAGE_WITHOUT_ACTIONS.into(),
            plugin: "node-pier".into(),
            title: say(
                "静默归档核对清单（无本页独有操作）",
                "Quiet Archive Verification Ledger (No Page Actions)",
            )
            .into(),
            icon: IconSource::Name("folder-check".into()),
            rank: Some(2),
            height,
            takes_files: false,
            standing: Standing::Ready,
        },
    ];
    let icons = [
        "clock",
        "calendar",
        "bookmark",
        "file-text",
        "compass",
        "layers",
        "music",
        "radio",
        "star",
        "terminal",
        "inbox",
        "flag",
        "bell",
        "cloud",
    ];
    for at in 3..=count {
        let rust = at % 2 == 1;
        let plugin = if rust {
            format!("rust-dock-{at:02}")
        } else {
            format!("node-dock-{at:02}")
        };
        let title = if lang == Lang::Zh {
            format!("{at:02} · 港湾记录卷宗与声道校对编号-{at:02}")
        } else {
            format!("{at:02} · Harbor Channel Ledger & Take Audit-{at:02}")
        };
        pages.push(PageEntry {
            key: format!("{plugin}/page").into(),
            plugin: plugin.into(),
            title: title.into(),
            icon: IconSource::Name(icons[(at - 3) % icons.len()].into()),
            rank: Some(at as i32),
            height,
            takes_files: false,
            standing: Standing::Ready,
        });
    }
    pages
}

#[derive(Default)]
pub struct ProbeLog {
    pub seen_calls: Vec<Vec<SharedString>>,
    pub active_seen: HashSet<SharedString>,
    pub seen_transitions: Vec<(SharedString, bool)>,
    pub loaded: HashSet<SharedString>,
    pub pending_load: HashSet<SharedString>,
    pub activated: Vec<SharedString>,
    pub menu_picks: Vec<(SharedString, SharedString)>,
    pub drawn_bounds: BTreeMap<SharedString, Bounds<Pixels>>,
    pub deeds: Vec<Deed>,
}

pub struct ProbeHost {
    pub lang: Lang,
    pub actions: Vec<ActionSpec>,
    pub log: Rc<RefCell<ProbeLog>>,
    pub settings_clicks: Cell<usize>,
    pub fresh_settings_clicks: Cell<usize>,
    pub stage_note: RefCell<SharedString>,
}

impl ProbeHost {
    pub fn new(lang: Lang, dataset: Dataset) -> Rc<Self> {
        let actions = actions_for(dataset);
        let mut log = ProbeLog::default();
        for action in &actions {
            if action.starts_loaded {
                log.loaded.insert(action.key.into());
            }
        }
        Rc::new(Self {
            lang,
            actions,
            log: Rc::new(RefCell::new(log)),
            settings_clicks: Cell::new(0),
            fresh_settings_clicks: Cell::new(0),
            stage_note: RefCell::new(SharedString::default()),
        })
    }

    pub fn entries(&self) -> Vec<HeaderEntry> {
        self.actions.iter().map(ActionSpec::entry).collect()
    }

    pub fn set_stage_note(&self, note: impl Into<SharedString>) {
        *self.stage_note.borrow_mut() = note.into();
    }

    pub fn deliver_pending(&self) -> Vec<SharedString> {
        let mut log = self.log.borrow_mut();
        let mut delivered: Vec<_> = log.pending_load.drain().collect();
        delivered.sort();
        for key in &delivered {
            log.loaded.insert(key.clone());
        }
        delivered
    }

    pub fn load_all(&self) {
        let mut log = self.log.borrow_mut();
        for action in &self.actions {
            log.loaded.insert(action.key.into());
        }
        log.pending_load.clear();
    }

    pub fn clear_drawn_bounds(&self) {
        self.log.borrow_mut().drawn_bounds.clear();
    }

    pub fn drawn_bounds(&self) -> BTreeMap<SharedString, Bounds<Pixels>> {
        self.log.borrow().drawn_bounds.clone()
    }

    pub fn seen_call_count(&self) -> usize {
        self.log.borrow().seen_calls.len()
    }

    pub fn last_seen(&self) -> Vec<SharedString> {
        self.log
            .borrow()
            .seen_calls
            .last()
            .cloned()
            .unwrap_or_default()
    }

    pub fn activated(&self) -> Vec<SharedString> {
        self.log.borrow().activated.clone()
    }

    pub fn clear_activated(&self) {
        let mut log = self.log.borrow_mut();
        log.activated.clear();
        log.menu_picks.clear();
    }

    pub fn action_spec(&self, key: &str) -> Option<&ActionSpec> {
        self.actions.iter().find(|action| action.key == key)
    }

    fn say(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.lang == Lang::Zh { zh } else { en }
    }
}

impl Host for ProbeHost {
    fn utc_offset_minutes(&self) -> i32 {
        480
    }

    fn page(
        &self,
        page: &PageEntry,
        size: gpui::Size<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        let log = self.log.borrow();
        let active_count = log.active_seen.len();
        let loaded_count = log.loaded.len();
        let total = self.actions.len();
        let activated = log.activated.len();
        let scope_text = if page.key == PAGE_WITH_ACTIONS {
            self.say("本页含页内操作 + 全局操作", "Page actions + global actions")
        } else if page.key == PAGE_WITHOUT_ACTIONS {
            self.say("本页无独有操作，仅显示全局操作", "No page-only actions; global only")
        } else {
            self.say("附加页，仅显示全局操作", "Extra page; global actions only")
        };
        let note = self.stage_note.borrow().clone();
        let summary = format!(
            "{} · {}×{} · seen={active_count} · loaded={loaded_count}/{total} · clicked={activated}",
            self.say("页头探针", "Header probe"),
            f32::from(size.width).round() as i32,
            f32::from(size.height).round() as i32,
        );
        Stack::new("probe-body")
            .gap(Size::S)
            .child(Text::plain("summary", summary).paint(Tone::Accent))
            .child(Text::plain("page-title", page.title.clone()).bold(true))
            .child(Text::plain("scope", scope_text))
            .child(Text::plain("stage", note).paint(Tone::Dim))
            .into_any_element()
    }

    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn header(&self, entry: &HeaderEntry, _: &mut Window, _: &mut App) -> AnyElement {
        let Some(spec) = self.action_spec(&entry.key) else {
            return div().into_any_element();
        };
        if !self.log.borrow().loaded.contains(&entry.key) {
            return div().into_any_element();
        }
        let label = spec.label(self.lang);
        let key = entry.key.clone();
        let log = Rc::clone(&self.log);
        let control: AnyElement = match spec.kind {
            ControlKind::IconOnly { icon, .. } => {
                let press_key = key.clone();
                let press_log = Rc::clone(&log);
                Button::icon_only(key.clone(), icon, label)
                    .size(Size::S)
                    .on_press(move |_, _| {
                        press_log.borrow_mut().activated.push(press_key.clone());
                    })
                    .into_any_element()
            }
            ControlKind::TextButton { icon, primary, .. } => {
                let press_key = key.clone();
                let press_log = Rc::clone(&log);
                Button::new(key.clone(), label)
                    .icon(icon)
                    .size(Size::S)
                    .style(if primary {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Plain
                    })
                    .on_press(move |_, _| {
                        press_log.borrow_mut().activated.push(press_key.clone());
                    })
                    .into_any_element()
            }
            ControlKind::Menu { icon, items, .. } => {
                let lang = self.lang;
                let pick_key = key.clone();
                let pick_log = Rc::clone(&log);
                let menu_name = SharedString::from(label);
                MenuButton::new(key.clone(), move |_, _| {
                    let entries = items
                        .iter()
                        .map(|(id, zh, en)| {
                            let text = if lang == Lang::Zh { *zh } else { *en };
                            MenuItem::new(*id, text)
                        })
                        .collect();
                    MenuSpec::new(menu_name.clone(), vec![MenuGroup::new(entries)])
                })
                .name(label)
                .label(label)
                .icon(icon)
                .size(Size::S)
                .on_pick(move |picked, _, _| {
                    let mut state = pick_log.borrow_mut();
                    state.activated.push(pick_key.clone());
                    state.menu_picks.push((pick_key.clone(), picked));
                })
                .into_any_element()
            }
        };
        let bounds_log = Rc::clone(&self.log);
        let bounds_key = entry.key.clone();
        let watch = canvas(
            move |bounds, _, _| {
                bounds_log
                    .borrow_mut()
                    .drawn_bounds
                    .insert(bounds_key.clone(), bounds);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .child(watch)
            .child(control)
            .into_any_element()
    }

    fn headers_seen(&self, keys: &[SharedString], _: &mut App) {
        let mut log = self.log.borrow_mut();
        log.seen_calls.push(keys.to_vec());
        let now: HashSet<SharedString> = keys.iter().cloned().collect();
        let before = log.active_seen.clone();
        let mut gone: Vec<_> = before.difference(&now).cloned().collect();
        gone.sort();
        for key in gone {
            log.seen_transitions.push((key, false));
        }
        let mut come: Vec<_> = now.difference(&before).cloned().collect();
        come.sort();
        for key in come {
            log.seen_transitions.push((key.clone(), true));
            if !log.loaded.contains(&key) {
                log.pending_load.insert(key);
            }
        }
        log.active_seen = now;
    }

    fn settings_wanted(&self, _: &mut App) {
        self.settings_clicks.set(self.settings_clicks.get() + 1);
    }

    fn fresh_settings_wanted(&self, _: &mut App) {
        self.fresh_settings_clicks
            .set(self.fresh_settings_clicks.get() + 1);
    }

    fn told(&self, deed: Deed, _: &mut App) {
        self.log.borrow_mut().deeds.push(deed);
    }
}
