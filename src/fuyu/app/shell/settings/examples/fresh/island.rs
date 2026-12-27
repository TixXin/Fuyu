use std::{rc::Rc, time::{SystemTime, UNIX_EPOCH}};

use app_kit::{
    Amount, Lang, Size, Tone,
    button::{Button, ButtonStyle},
    icon::IconSource,
    progress::{Progress, ProgressStyle},
    stack::Stack,
    text::Text,
    time_text::{Clock, TimeText},
};
use app_shell_core::{
    arbiter::{desk::{Desk, Wishes}, lane::Lane},
    bar::lanes::Side,
    settings::IslandSettings,
};
use app_shell_ui::{Deed, Host, Island, PageEntry, Room, Standing, TrailEntry};
use gpui::{AnyElement, App, AppContext, Entity, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div};

use crate::items::Sample;

const MINUTE: u64 = 60_000;

struct Shown {
    lang: Lang,
    now: u64,
}

impl Shown {
    fn say(&self, zh: &'static str, en: &'static str) -> SharedString {
        if self.lang == Lang::Zh { zh } else { en }.into()
    }

    fn page(&self, key: &'static str, icon: &'static str, title: SharedString, rank: i32) -> PageEntry {
        PageEntry {
            key: key.into(),
            plugin: key.split('/').next().unwrap_or(key).into(),
            title,
            icon: IconSource::Name(icon.into()),
            rank: Some(rank),
            height: None,
            takes_files: false,
            standing: Standing::Ready,
        }
    }

    fn trail(&self, item: &Sample, rank: u32) -> TrailEntry {
        TrailEntry {
            key: item.key().into(),
            plugin: item.plugin.into(),
            name: item.name(self.lang).into(),
            icon: Some(IconSource::Name(item.icon.into())),
            text: SharedString::default(),
            sung: None,
            time: None,
            progress: None,
            tone: Tone::Plain,
            lane: Lane::Ongoing,
            side: if rank == 0 { Side::Left } else { Side::Right },
            center: false,
            rank,
            page: None,
        }
    }
}

impl Host for Shown {
    fn page(&self, page: &PageEntry, _: gpui::Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement {
        if page.key != "timer/main" {
            return Text::plain("name", page.title.clone()).paint(Tone::Dim).into_any_element();
        }
        let until = self.now + 12 * MINUTE;
        let ring = Progress::new("ring", self.say("还剩", "Left"), Amount::Span { from: self.now - 13 * MINUTE, until }).style(ProgressStyle::Ring).size(Size::Xl);
        let words = Stack::new("words")
            .gap(Size::Xs)
            .child(Text::plain("name", self.say("专注", "Focus")).paint(Tone::Dim))
            .child(TimeText::new("left", Clock::Countdown(until)).size(Size::Xl).bold(true));
        let buttons = Stack::new("buttons")
            .across()
            .child(Button::new("pause", self.say("暂停", "Pause")).icon("pause").style(ButtonStyle::Primary))
            .child(Button::new("stop", self.say("结束", "Stop")).icon("square"));
        let top = Stack::new("top").across().gap(Size::Xl).child(ring).child(words);
        div().size_full().flex().flex_col().gap_4().child(top).child(buttons).into_any_element()
    }

    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn told(&self, _: Deed, _: &mut App) {}

    fn utc_offset_minutes(&self) -> i32 {
        480
    }
}

pub fn made(lang: Lang, items: &[Sample], settings: IslandSettings, cx: &mut App) -> Entity<Island> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let shown = Rc::new(Shown { lang, now: u64::try_from(now).unwrap_or_default() });
    let pages = vec![
        shown.page("timer/main", "timer", shown.say("计时器", "Timer"), 0),
        shown.page("todos/main", "list-checks", shown.say("待办", "To-dos"), 1),
        shown.page("weather/main", "cloud-sun", shown.say("天气", "Weather"), 2),
    ];
    let until = shown.now + 12 * MINUTE;
    let trail = items.iter().enumerate().map(|(at, item)| {
        let base = shown.trail(item, at as u32);
        match at {
            0 => TrailEntry { icon: None, time: Some(Clock::Countdown(until)), progress: Some(Amount::Span { from: shown.now - 13 * MINUTE, until }), page: Some("timer/main".into()), ..base },
            1 => TrailEntry { text: "3".into(), ..base },
            2 => TrailEntry { text: "23°".into(), center: true, ..base },
            _ => base,
        }
    }).collect();
    cx.new(|cx| {
        let room = Room { width: 1200.0, height: 760.0 };
        let mut island = Island::new(shown, settings, Desk::new(Wishes::default(), []), room);
        island.set_pages(pages, cx);
        island.set_trail(trail, cx);
        island
    })
}
