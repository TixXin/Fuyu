use app_kit::{Size, Tone, button::Button, icon::IconSource, stack::Stack, text::Text};
use app_shell_core::{
    arbiter::{
        attention::Cause,
        banner::{Banner, Button as Answer},
        lane::Lane,
    },
    bar::lanes::Side,
};
use app_shell_ui::{HeaderEntry, HoverButton, HoverEntry, Notice, PageEntry, Standing, TrailEntry};
use gpui::{AnyElement, IntoElement, ParentElement};

use crate::fake::Fake;

const BATCH: &str = "Archive20261226NorthPierFieldRecordingSessionFinalTake0000000000000000000000000000000000000000000123456789";
const COUNT: &str = "9,876,543,210";
const ACTIONS: &[(&str, &str, &str)] = &[
    ("search", "查找", "Search"),
    ("filter", "筛选", "Filter"),
    ("pin", "置顶", "Pin"),
    ("star", "收藏", "Star"),
    ("refresh-cw", "刷新", "Refresh"),
    ("archive", "归档", "Archive"),
    ("copy", "复制", "Copy"),
    ("share-2", "分享", "Share"),
    ("download", "下载", "Download"),
];

fn source(at: usize) -> &'static str {
    if at % 2 == 1 { "rust" } else { "node" }
}

fn plugin(at: usize) -> String {
    format!("{}-{at:02}", source(at))
}

fn icon(at: usize) -> IconSource {
    match at {
        3 => IconSource::Key("unavailable-cover".into()),
        4 => IconSource::Emoji("🎧".into()),
        60 => "flag".into(),
        _ => ACTIONS[(at - 1) % ACTIONS.len()].0.into(),
    }
}

impl Fake {
    fn origin(&self, rust: bool) -> &'static str {
        if rust {
            self.say("Rust 插件", "Rust plugin")
        } else {
            self.say("Node 插件", "Node plugin")
        }
    }

    fn subject(&self) -> &'static str {
        self.say(
            "🎧 夜航 · Night Ferry 码头录音归档与修订记录",
            "🎧 Night Ferry · 夜航 recordings and revision history",
        )
    }

    pub fn crowded_pages(&self, rust_last: bool) -> Vec<PageEntry> {
        (1..=60)
            .map(|at| {
                let plugin = if rust_last && at == 60 {
                    "rust-60".to_owned()
                } else {
                    plugin(at)
                };
                let title = match at {
                    1 | 2 | 9 | 10 => self.say("录音库", "Library").to_owned(),
                    8 | 59 | 60 => format!("{at:02} · {} · {BATCH}", self.subject()),
                    _ => format!("{at:02} · {}", self.subject()),
                };
                PageEntry {
                    key: format!("{plugin}/library").into(),
                    plugin: plugin.into(),
                    title: title.into(),
                    rank: Some(at as i32),
                    icon: icon(at),
                    height: None,
                    takes_files: false,
                    standing: Standing::Ready,
                }
            })
            .collect()
    }

    pub fn crowded_body(&self, page: &PageEntry) -> AnyElement {
        let origin = self.origin(page.plugin.starts_with("rust-"));
        let label = self.say("录音库", "Library");
        let size = self.say("条记录", "records");
        let body = self.say(
            "已整理北码头和旧船厂的录音。两份同名的原声保留在各自的专辑里，缺少封面，等待确认。",
            "Recordings from North Pier and the shipyard are sorted. Two tracks with the same name remain in separate albums. The covers are missing.",
        );
        Stack::new("library")
            .gap(Size::M)
            .child(
                Text::plain("source", format!("{origin} · {label} · {COUNT} {size}"))
                    .paint(Tone::Accent),
            )
            .child(Text::plain("record", page.title.clone()).bold(true))
            .child(Text::plain("description", body))
            .child(
                Button::new("review", self.say("查看同名录音", "Review duplicates")).icon("files"),
            )
            .into_any_element()
    }

    pub fn crowded_trail(&self) -> Vec<TrailEntry> {
        (1..=14)
            .map(|at| {
                let plugin = plugin(at);
                let text = match at {
                    1 => COUNT,
                    2 => self.say("夜航 Night Ferry 🎧", "Night Ferry 夜航 🎧"),
                    3..=7 => "",
                    14 => BATCH,
                    _ => self.say("等待归档", "Ready to archive"),
                };
                TrailEntry {
                    key: format!("{plugin}/trail").into(),
                    page: Some(format!("{plugin}/library").into()),
                    plugin: plugin.into(),
                    name: format!("{at:02} · {}", self.origin(source(at) == "rust")).into(),
                    icon: Some(icon(at)),
                    text: text.into(),
                    tone: if at == 1 { Tone::Accent } else { Tone::Plain },
                    lane: Lane::Ongoing,
                    side: if at % 2 == 1 { Side::Left } else { Side::Right },
                    center: false,
                    rank: at as u32,
                    time: None,
                    progress: None,
                    sung: None,
                }
            })
            .collect()
    }

    pub fn crowded_hovers(&self) -> Vec<HoverEntry> {
        (1..=2)
            .map(|at| {
                let plugin = plugin(at);
                let view = self.say("查看", "View");
                HoverEntry {
                    key: format!("{plugin}/peek").into(),
                    page: Some(format!("{plugin}/library").into()),
                    plugin: plugin.into(),
                    title: format!("{} · {}", self.origin(at == 1), self.subject()).into(),
                    body: format!("{} · {BATCH}", self.say("未归档", "Unfiled")).into(),
                    badge: COUNT.into(),
                    icon: Some(if at == 1 { icon(3) } else { icon(4) }),
                    lane: Lane::Ongoing,
                    buttons: vec![HoverButton {
                        action: "view".to_owned(),
                        name: view.into(),
                        label: view.into(),
                        ..HoverButton::default()
                    }],
                    ..HoverEntry::default()
                }
            })
            .collect()
    }

    pub fn crowded_banner(&self) -> Notice {
        let ask = self.say(
            "同名录音已存在。要保留两个版本并给新录音改名吗？原版的封面和备注会留在原来的专辑里。",
            "A recording with this name exists. Keep both takes and rename the new one? The original cover and notes will stay in the album.",
        );
        let answer = |action: &str, label: &str| Answer {
            action: action.to_owned(),
            label: label.to_owned(),
            ..Answer::default()
        };
        Notice {
            banner: Banner {
                plugin: plugin(60),
                id: "archive".to_owned(),
                lane: Lane::NeedsYou,
                cause: Cause::NeedsAnswer,
                title: format!("{} · {COUNT}", self.subject()),
                body: format!("{ask} {BATCH}"),
                buttons: vec![
                    answer("both", self.say("保留两个版本", "Keep both versions")),
                    answer("skip", self.say("跳过这段录音", "Skip this recording")),
                ],
                ..Banner::default()
            },
            icon: Some(icon(3)),
            ..Notice::default()
        }
    }

    pub fn action(&self, entry: &HeaderEntry) -> Option<AnyElement> {
        let icon = entry.key.strip_prefix("library/")?;
        let &(icon, zh, en) = ACTIONS.iter().find(|item| item.0 == icon)?;
        Some(
            Button::icon_only(entry.key.clone(), icon, self.say(zh, en))
                .size(Size::S)
                .into_any_element(),
        )
    }
}

pub fn headers() -> Vec<HeaderEntry> {
    ACTIONS
        .iter()
        .enumerate()
        .map(|(at, (icon, _, _))| HeaderEntry {
            key: format!("library/{icon}").into(),
            plugin: plugin(at + 1).into(),
            pages: Vec::new(),
        })
        .collect()
}
