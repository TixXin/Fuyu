use std::rc::Rc;

use app_kit::{
    Lang, Live, Size,
    icon::IconSource,
    text::{Span, Text},
    time_text::Clock,
    timed_text::{TimedLine, TimedLines, TimedText, TimedWord},
};
use app_shell_core::{
    arbiter::{
        banner::{Banner, Button},
        lane::Lane,
    },
    bar::lanes::Side,
};
use app_shell_ui::{CenterEntry, Deed, Host, Notice, PageEntry, TrailEntry};
use gpui::{AnyElement, App, AppContext, Entity, IntoElement, Pixels, SharedString, Window, div};

const HALF_SUNG: f64 = 1_700.0;

pub struct Fake {
    pub lang: Lang,
    place: Entity<Live>,
}

impl Fake {
    pub fn new(lang: Lang, cx: &mut App) -> Rc<Self> {
        let place = cx.new(|_| Live::number(HALF_SUNG));
        Rc::new(Self { lang, place })
    }

    pub fn say(&self, zh: &'static str, en: &'static str) -> &'static str {
        match self.lang {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }

    pub fn song(&self) -> [&'static str; 6] {
        match self.lang {
            Lang::Zh => ["晚风", "吹过", "旧码头，", "灯火", "慢慢", "亮起来"],
            Lang::En => ["The ", "evening ", "wind ", "crosses ", "the ", "pier"],
        }
    }

    pub fn trail(&self) -> Vec<TrailEntry> {
        let entry = |key: &'static str, icon: &'static str, text: &'static str, side| TrailEntry {
            key: key.into(),
            plugin: key.into(),
            name: key.into(),
            icon: Some(IconSource::Name(icon.into())),
            text: text.into(),
            sung: None,
            time: None::<Clock>,
            progress: None,
            tone: app_kit::Tone::Plain,
            lane: Lane::Ongoing,
            side,
            center: false,
            rank: 0,
            page: None,
        };
        vec![
            entry("timer", "timer", "12:40", Side::Left),
            entry("mail", "mail", "3", Side::Right),
        ]
    }

    pub fn message(&self) -> Notice {
        Notice {
            banner: Banner {
                plugin: "mail".to_owned(),
                id: "1".to_owned(),
                title: self.say("新邮件", "New mail").to_owned(),
                body: self
                    .say("周五的会改到下午三点", "Friday's meeting moved to 3 pm")
                    .to_owned(),
                buttons: vec![Button {
                    action: "open".to_owned(),
                    label: self.say("打开", "Open").to_owned(),
                    ..Button::default()
                }],
                ..Banner::default()
            },
            icon: Some(IconSource::Name("mail".into())),
            ..Notice::default()
        }
    }
}

impl Host for Fake {
    fn utc_offset_minutes(&self) -> i32 {
        480
    }

    fn page(
        &self,
        _: &PageEntry,
        _: gpui::Size<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        div().into_any_element()
    }

    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn told(&self, _: Deed, _: &mut App) {}

    fn center(&self, _: &CenterEntry, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        let words = self.say("插件在正中", "From a plugin");
        Some(Text::new("center-sample", [Span::new(words)]).size(Size::S).into_any_element())
    }

    fn line(
        &self,
        key: &SharedString,
        centered: bool,
        _: &mut Window,
        _: &mut App,
    ) -> Option<AnyElement> {
        if key != "song" {
            return None;
        }
        let words = self.song().into_iter().zip((0_u64..).step_by(500));
        let words = words.map(|(word, from)| TimedWord::new(word, from, from + 500));
        let lines = TimedLines::new([TimedLine::of_words(words)]);
        let name = self.say("歌词", "Lyrics");
        let text = TimedText::new("song", name, lines, self.place.clone());
        Some(text.size(Size::S).center(centered).into_any_element())
    }
}
