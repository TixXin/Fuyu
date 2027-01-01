use std::{
    cell::{Cell, OnceCell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use app_kit::{
    Amount, Lang, Live, Size, Tone,
    button::{Button, ButtonStyle},
    code::Code,
    icon::IconSource,
    list::{List, ListSpec, Row},
    progress::{Progress, ProgressStyle},
    slider::Slider,
    stack::Stack,
    text::Text,
    time_text::{Clock, TimeText},
    timed_text::{Sung, TimedLine, TimedWord},
    toggle::Toggle,
};
use app_shell_core::{
    place::Position,
    arbiter::{
        attention::Cause,
        banner::{Banner, Button as Answer},
        lane::Lane,
    },
    bar::lanes::Side,
};
use app_shell_ui::{
    Deed, HeaderEntry, Host, HoverButton, HoverCover, HoverEntry, Notice, PageEntry, Standing,
    TrailEntry,
};
use gpui::{
    AnyElement, App, AppContext, Entity, ImageFrame, IntoElement, ParentElement, Pixels,
    RenderImage, SharedString, Styled, Window, div,
};

pub const MINUTE: u64 = 60_000;

pub struct Fake {
    pub lang: Lang,
    pub now: u64,
    pub home: OnceCell<crate::home::Home>,
    pub glance: std::cell::OnceCell<crate::home::Glance>,
    pub locked: std::cell::Cell<bool>,
    pub position: Cell<Option<Position>>,
    pub issues: Entity<List>,
    pub heard: RefCell<Vec<Deed>>,
}

impl Fake {
    pub fn new(lang: Lang, now: u64, cx: &mut App) -> Rc<Self> {
        let zh = lang == Lang::Zh;
        let rows: Vec<Row> = (1..=12)
            .map(|at| {
                let title = if zh {
                    format!("第 {at} 条议题：悬停展开时偶尔闪一下")
                } else {
                    format!("Issue {at}: the island flickers when it opens on hover")
                };
                Row::new(format!("issue-{at}"), title)
            })
            .collect();
        let issues = cx.new(|cx| {
            let spec = ListSpec {
                name: "issues".into(),
                total: rows.len(),
                ..ListSpec::default()
            };
            let mut list = List::new(spec, cx);
            list.put_rows(0, rows, cx);
            list
        });
        Rc::new(Self {
            lang,
            now,
            issues,
            position: Cell::default(),
            home: OnceCell::new(),
            glance: Default::default(),
            locked: Default::default(),
            heard: RefCell::default(),
        })
    }

    pub fn say(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.lang == Lang::Zh { zh } else { en }
    }

    fn timer(&self) -> AnyElement {
        let until = self.now + 12 * MINUTE;
        let ring = Progress::new(
            "ring",
            self.say("还剩", "Left"),
            Amount::Span {
                from: self.now - 13 * MINUTE,
                until,
            },
        )
        .style(ProgressStyle::Ring)
        .size(Size::Xl);
        let words = Stack::new("words")
            .gap(Size::Xs)
            .child(Text::plain("name", self.say("专注", "Focus")).paint(Tone::Dim))
            .child(
                TimeText::new("left", Clock::Countdown(until))
                    .size(Size::Xl)
                    .bold(true),
            );
        let buttons = Stack::new("buttons")
            .across()
            .child(
                Button::new("pause", self.say("暂停", "Pause"))
                    .icon("pause")
                    .style(ButtonStyle::Primary),
            )
            .child(Button::new("stop", self.say("结束", "Stop")).icon("square"));
        let sound = Toggle::new("sound", self.say("到点响一声", "Play a sound"), true);
        let top = Stack::new("top")
            .across()
            .gap(Size::Xl)
            .child(ring)
            .child(words);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .child(top)
            .child(buttons)
            .child(sound)
            .into_any_element()
    }

    fn volume(&self) -> AnyElement {
        Stack::new("levels")
            .gap(Size::L)
            .child(
                Slider::new("volume", self.say("音量", "Volume"), 0.0, 100.0, 62.0).reading(true),
            )
            .child(
                Slider::new("light", self.say("亮度", "Brightness"), 0.0, 100.0, 80.0)
                    .reading(true),
            )
            .into_any_element()
    }

    pub fn headers(&self) -> Vec<HeaderEntry> {
        vec![HeaderEntry {
            key: "awake/button".into(),
            plugin: "awake".into(),
            pages: vec!["issues/main".into()],
        }]
    }

    pub fn pages(&self) -> Vec<PageEntry> {
        let page = |key: &'static str, icon: &'static str, title, height, standing| PageEntry {
            key: key.into(),
            plugin: key.split('/').next().unwrap_or(key).into(),
            title,
            icon: IconSource::Name(icon.into()),
            rank: None,
            height,
            takes_files: key == "issues/main",
            standing,
        };
        let pages = [
            page(
                "timer/main",
                "timer",
                self.say("计时器", "Timer").into(),
                None,
                Standing::Ready,
            ),
            page(
                "issues/main",
                "circle-dot",
                self.say("我的议题", "My issues").into(),
                Some(412.0),
                Standing::Ready,
            ),
            page(
                "levels/main",
                "volume-2",
                self.say("音量和亮度", "Volume and brightness").into(),
                None,
                Standing::Ready,
            ),
            page(
                "late/main",
                "cloud",
                self.say("天气", "Weather").into(),
                None,
                Standing::Starting,
            ),
            page(
                "gone/main",
                "music",
                self.say("音乐", "Music").into(),
                None,
                Standing::Stuck,
            ),
        ];
        let ranked = |(at, page)| PageEntry {
            rank: i32::try_from(at).ok(),
            ..page
        };
        pages.into_iter().enumerate().map(ranked).collect()
    }

    pub fn trail(&self, many: bool) -> Vec<TrailEntry> {
        let entry = |key: &'static str, icon: &'static str, rank| TrailEntry {
            key: key.into(),
            plugin: key.split('/').next().unwrap_or(key).into(),
            name: key.into(),
            icon: Some(IconSource::Name(icon.into())),
            text: "".into(),
            sung: None,
            time: None,
            progress: None,
            tone: Tone::Plain,
            lane: Lane::Ongoing,
            side: Side::Right,
            center: false,
            rank,
            page: None,
        };
        let until = self.now + 12 * MINUTE;
        let mut all = vec![
            TrailEntry {
                icon: None,
                time: Some(Clock::Countdown(until)),
                progress: Some(Amount::Span {
                    from: self.now - 13 * MINUTE,
                    until,
                }),
                side: Side::Left,
                center: false,
                page: Some("timer/main".into()),
                ..entry("timer/trail", "timer", 0)
            },
            TrailEntry {
                text: "3".into(),
                page: Some("issues/main".into()),
                ..entry("issues/trail", "circle-dot", 1)
            },
            TrailEntry {
                tone: Tone::Warn,
                ..entry("levels/mic", "mic", 2)
            },
        ];
        if many {
            all.extend((0..6).map(|at| {
                let key = ["a/1", "b/1", "c/1", "d/1", "e/1", "f/1"][at];
                TrailEntry {
                    text: self.say("正在同步文件", "Syncing files").into(),
                    ..entry(key, "refresh-cw", 10 + at as u32)
                }
            }));
        }
        all
    }

    pub fn sung_trail(&self) -> Vec<TrailEntry> {
        let build = |parts: &[&str], step: u64, at: f64| {
            let words = parts.iter().enumerate().map(|(index, part)| {
                TimedWord::new(*part, index as u64 * step, (index as u64 + 1) * step)
            });
            let line = TimedLine::of_words(words);
            let text = line.text.clone();
            (text, Sung::new(line, Live::number(at)))
        };
        let (short_text, short_sung) = match self.lang {
            Lang::Zh => build(&["晚风", "吹过", "旧码头"], 600, 900.0),
            Lang::En => build(&["Evening ", "wind ", "on ", "the ", "pier"], 400, 1_000.0),
        };
        let (long_text, long_sung) = match self.lang {
            Lang::Zh => build(
                &[
                    "沿途的",
                    "灯火",
                    "慢慢",
                    "在夜色里",
                    "亮起来，",
                    "远处的",
                    "潮声",
                    "轻轻",
                    "拍打着",
                    "堤岸",
                ],
                400,
                2_800.0,
            ),
            Lang::En => build(
                &[
                    "Lanterns ",
                    "along ",
                    "the ",
                    "harbor ",
                    "slowly ",
                    "brighten ",
                    "in ",
                    "the ",
                    "evening ",
                    "mist ",
                    "as ",
                    "waves ",
                    "roll ",
                    "in",
                ],
                300,
                2_900.0,
            ),
        };
        vec![
            TrailEntry {
                key: "music/short".into(),
                plugin: "music".into(),
                name: self.say("歌词", "Lyrics").into(),
                icon: Some(IconSource::Name("music".into())),
                text: short_text,
                sung: Some(short_sung),
                time: None,
                progress: None,
                tone: Tone::Plain,
                lane: Lane::Ongoing,
                side: Side::Left,
                center: false,
                rank: 0,
                page: None,
            },
            TrailEntry {
                key: "music/long".into(),
                plugin: "music".into(),
                name: self.say("歌词", "Lyrics").into(),
                icon: Some(IconSource::Name("music".into())),
                text: long_text,
                sung: Some(long_sung),
                time: None,
                progress: None,
                tone: Tone::Accent,
                lane: Lane::Ongoing,
                side: Side::Right,
                center: false,
                rank: 1,
                page: None,
            },
        ]
    }

    pub fn waiting_trail(&self) -> Vec<TrailEntry> {
        let mut all = self.trail(false);
        let mut asks = all[1].clone();
        asks.key = "agent/trail".into();
        asks.plugin = "agent".into();
        asks.name = self.say("AI 会话", "AI sessions").into();
        asks.icon = Some(IconSource::Name("hand".into()));
        asks.text = self.say("会话标题等你回答", "A session asks you").into();
        (asks.tone, asks.lane) = (Tone::Warn, Lane::NeedsYou);
        all.push(asks);
        all
    }

    pub fn chat(&self) -> Notice {
        Notice {
            banner: Banner {
                plugin: "issues".to_owned(),
                id: "chat".to_owned(),
                title: self.say("小林", "Lin").to_owned(),
                body: self.say("晚上八点还开会吗？", "Is the meeting still on at eight?").to_owned(),
                ..Banner::default()
            },
            icon: Some(IconSource::Name("message-circle".into())),
            tone: Tone::Info,
            ..Notice::default()
        }
    }

    pub fn reminder(&self, id: &str) -> Notice {
        Notice {
            banner: Banner {
                plugin: "timer".to_owned(),
                id: id.to_owned(),
                cause: Cause::Timer,
                title: self.say("时间到", "Time is up").to_owned(),
                body: self
                    .say(
                        "专注 25 分钟结束，起来走走。",
                        "Your 25-minute focus is over. Take a short walk.",
                    )
                    .to_owned(),
                ..Banner::default()
            },
            icon: Some(IconSource::Name("timer".into())),
            tone: Tone::Plain,
            ..Notice::default()
        }
    }

    pub fn question(&self, id: &str) -> Notice {
        let answer = |action: &str, label: &str, danger: bool| Answer {
            action: action.to_owned(),
            label: label.to_owned(),
            delay_ms: 500,
            danger,
            ..Answer::default()
        };
        Notice {
            banner: Banner {
                plugin: "issues".to_owned(),
                id: id.to_owned(),
                lane: Lane::NeedsYou,
                cause: Cause::NeedsAnswer,
                title: self.say("要不要关闭这条议题？", "Close this issue?").to_owned(),
                body: self.say("悬停展开时偶尔闪一下，已经有人提交了修复，合入之后两天没有新的回复。", "The island flickers when it opens on hover. A fix was merged two days ago and nobody has replied since.").to_owned(),
                buttons: vec![
                    answer("keep", self.say("先留着", "Keep it"), false),
                    answer("close", self.say("关闭", "Close it"), true),
                ],
                ..Banner::default()
            },
            icon: Some(IconSource::Name("circle-dot".into())),
            tone: Tone::Warn,
            ..Notice::default()
        }
    }

    pub fn request(&self, id: &str) -> Notice {
        let answer = |action: &str, label: &str, shortcut: &str| Answer {
            action: action.to_owned(),
            label: label.to_owned(),
            delay_ms: 500,
            primary: action == "allow",
            after_reading: action == "allow",
            shortcut: shortcut.to_owned(),
            ..Answer::default()
        };
        Notice {
            banner: Banner {
                plugin: "agent".to_owned(),
                id: id.to_owned(),
                lane: Lane::NeedsYou,
                cause: Cause::NeedsAnswer,
                title: self
                    .say(
                        "Claude Code 想运行命令",
                        "Claude Code wants to run a command",
                    )
                    .to_owned(),
                body: "E:/Projects/fuyu".to_owned(),
                has_view: true,
                buttons: vec![
                    answer("allow", self.say("允许", "Allow"), "Ctrl+Alt+Y"),
                    answer("deny", self.say("拒绝", "Deny"), "Ctrl+Alt+N"),
                    answer(
                        "back",
                        self.say("回终端处理", "Answer in the terminal"),
                        "Ctrl+Alt+E",
                    ),
                ],
                ..Banner::default()
            },
            icon: Some(IconSource::Name("terminal".into())),
            tone: Tone::Warn,
            ..Notice::default()
        }
    }

    fn approval(&self, id: &str) -> AnyElement {
        let lines = if id == "long" { 40 } else { 3 };
        let command: Vec<_> = (1..=lines)
            .map(|line| format!("echo {line} && pnpm test:regression page-{line}"))
            .collect();
        Code::new("command", command.join("\n"))
            .language("sh")
            .into_any_element()
    }

    pub fn caps_banner(&self) -> Notice {
        Notice {
            banner: Banner {
                plugin: "levels".to_owned(),
                id: "caps".to_owned(),
                cause: Cause::Timer,
                title: self.say("大写锁定已开启", "Caps Lock is on").to_owned(),
                ..Banner::default()
            },
            icon: Some(IconSource::Name("arrow-big-up".into())),
            tone: Tone::Plain,
            ..Notice::default()
        }
    }

    pub fn volume_banner(&self) -> Notice {
        Notice {
            banner: Banner {
                plugin: "levels".to_owned(),
                id: "volume".to_owned(),
                cause: Cause::Timer,
                title: self.say("音量", "Volume").to_owned(),
                has_view: true,
                ..Banner::default()
            },
            icon: Some(IconSource::Name("volume-2".into())),
            tone: Tone::Plain,
            ..Notice::default()
        }
    }

    fn album_cover() -> HoverCover {
        let side = 64_u32;
        let mut bgra = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                let b = (90 + (x * 2).min(140)) as u8;
                let g = (50 + (y * 2).min(130)) as u8;
                let r = (140 + ((x + y) / 2).min(100)) as u8;
                bgra.extend_from_slice(&[b, g, r, 255]);
            }
        }
        let frame = ImageFrame::from_bgra(side, side, bgra, Duration::ZERO).expect("cover frame");
        HoverCover::Image(Arc::new(RenderImage::from_frames(vec![frame])))
    }

    pub fn hover_cover(&self) -> Vec<HoverEntry> {
        vec![
            HoverEntry {
                key: "music/hover".into(),
                plugin: "music".into(),
                title: self.say("夜航船", "Night Ferry").into(),
                body: self
                    .say("旧码头乐队 · 02:14 / 04:08", "Old Pier Quartet - 02:14 / 04:08")
                    .into(),
                badge: self.say("播放中", "Playing").into(),
                cover: Some(Self::album_cover()),
                icon: Some(IconSource::Name("music".into())),
                tone: Tone::Accent,
                lane: Lane::Ongoing,
                buttons: vec![
                    HoverButton {
                        action: "pause".to_owned(),
                        label: self.say("暂停", "Pause").into(),
                        name: self.say("暂停", "Pause").into(),
                        icon: Some(IconSource::Name("pause".into())),
                        style: ButtonStyle::Primary,
                        ..HoverButton::default()
                    },
                    HoverButton {
                        action: "next".to_owned(),
                        name: self.say("下一首", "Next track").into(),
                        icon: Some(IconSource::Name("skip-forward".into())),
                        style: ButtonStyle::Plain,
                        ..HoverButton::default()
                    },
                ],
                page: Some("gone/main".into()),
                ..HoverEntry::default()
            },
            HoverEntry {
                key: "timer/hover".into(),
                plugin: "timer".into(),
                title: self.say("专注 12:00", "Focus 12:00").into(),
                body: self.say("还剩 12 分钟", "12 min left").into(),
                icon: Some(IconSource::Name("timer".into())),
                tone: Tone::Plain,
                lane: Lane::Ongoing,
                page: Some("timer/main".into()),
                ..HoverEntry::default()
            },
        ]
    }

    pub fn hover_dual(&self) -> Vec<HoverEntry> {
        vec![
            HoverEntry {
                key: "timer/hover".into(),
                plugin: "timer".into(),
                title: self.say("专注 12:00", "Focus 12:00").into(),
                body: self.say("还剩 12 分钟", "12 min left").into(),
                badge: self.say("进行中", "Active").into(),
                icon: Some(IconSource::Name("timer".into())),
                tone: Tone::Accent,
                lane: Lane::Ongoing,
                buttons: vec![
                    HoverButton {
                        action: "pause".to_owned(),
                        label: self.say("暂停", "Pause").into(),
                        name: self.say("暂停", "Pause").into(),
                        icon: Some(IconSource::Name("pause".into())),
                        style: ButtonStyle::Primary,
                        ..HoverButton::default()
                    },
                    HoverButton {
                        action: "stop".to_owned(),
                        label: self.say("结束", "Stop").into(),
                        name: self.say("结束", "Stop").into(),
                        ..HoverButton::default()
                    },
                ],
                page: Some("timer/main".into()),
                ..HoverEntry::default()
            },
            HoverEntry {
                key: "issues/hover".into(),
                plugin: "issues".into(),
                title: self.say("3 条待处理议题", "3 open issues").into(),
                body: self
                    .say("悬停展开时偶尔闪一下", "Flicker when opening on hover")
                    .into(),
                badge: "3".into(),
                icon: Some(IconSource::Name("circle-dot".into())),
                tone: Tone::Warn,
                lane: Lane::Ongoing,
                buttons: vec![HoverButton {
                    action: "view".to_owned(),
                    label: self.say("查看", "View").into(),
                    name: self.say("查看", "View").into(),
                    ..HoverButton::default()
                }],
                page: Some("issues/main".into()),
                ..HoverEntry::default()
            },
        ]
    }
}

impl Host for Fake {
    fn glance_page(&self, page: usize, room: gpui::Size<f32>, _: &mut Window, cx: &mut App) -> AnyElement {
        self.glance.get().map_or_else(|| div().into_any_element(), |glance| glance.page(page, room, cx))
    }

    fn is_screen_locked(&self) -> bool {
        self.locked.get()
    }

    fn position_kept(&self, _: &App) -> Option<Position> {
        self.position.get()
    }

    fn utc_offset_minutes(&self) -> i32 {
        480
    }

    fn page(
        &self,
        page: &PageEntry,
        size: gpui::Size<Pixels>,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if page.key == "fuyu#glance" && let Some(glance) = self.glance.get() {
            return glance.editor(size, cx);
        }
        if let Some(home) = self.home.get() {
            return home.page(size, cx);
        }
        match page.key.as_ref() {
            key if key.ends_with("/library") => self.crowded_body(page),
            "timer/main" => self.timer(),
            "issues/main" => self.issues.clone().into_any_element(),
            _ => self.volume(),
        }
    }

    fn banner(&self, plugin: &str, id: &str, _: &mut Window, _: &mut App) -> AnyElement {
        if plugin == "agent" {
            return self.approval(id);
        }
        Progress::new("level", self.say("音量", "Volume"), Amount::Value(0.62)).into_any_element()
    }

    fn escape(&self, page: &SharedString, cx: &mut App) -> bool {
        page == "fuyu#home" && self.home.get().is_some_and(|home| home.finish_editing(cx))
    }

    fn header(&self, entry: &HeaderEntry, _: &mut Window, cx: &mut App) -> AnyElement {
        if let Some(home) = self.home.get() && *entry == crate::home::adjust() {
            return home.edit_button(cx);
        }
        if let Some(action) = self.action(entry) {
            return action;
        }
        Button::icon_only("awake", "coffee", self.say("防休眠", "Keep awake"))
            .size(Size::S)
            .on_press(|_, _| println!("header pressed"))
            .into_any_element()
    }

    fn settings_wanted(&self, _: &mut App) {
        println!("settings wanted");
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, _: &mut App) {
        println!("files {page:?} {paths:?}");
    }

    fn told(&self, deed: Deed, _: &mut App) {
        println!("{deed:?}");
        self.heard.borrow_mut().push(deed);
    }
}
