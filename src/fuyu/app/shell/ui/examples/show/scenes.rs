use std::rc::Rc;

use app_kit::{Lang, Look, Spec};
use app_shell_core::{
    bar::peek::PeekLayout,
    open::{collapse::Trigger, session::OpenedBy},
    pages::size::{MAX_WIDTH, MIN_WIDTH},
    place::{Edge, Position, STAGE_HEIGHT, STAGE_WIDTH},
    settings::{IslandForm, IslandSettings},
};
use app_shell_native::{Pixels, Screen};
use app_shell_ui::{Ground, Island, Room};
use gpui::{Context, Window};

use crate::{
    Done, crowd,
    fake::Fake,
    home::{self, View},
    shoot::{ROOM, STATES, Set},
};

thread_local! {
    pub static CURSOR: std::cell::Cell<Option<app_shell_native::Point>> = const { std::cell::Cell::new(None) };
}

#[derive(Clone, Copy)]
pub enum Scene {
    Original(Set),
    Popup,
    Bare,
    NoPages,
    Hidden,
    Status(&'static str),
    Home(View),
    Bar,
    More,
    Peek,
    Banner,
    Pages,
    Menu,
    Actions,
    Rust,
    Narrow,
    Wide,
    Limit,
    Dock(Edge, bool),
    Floating(bool),
    Notch(bool),
    NotchBanner,
}

use Scene::*;

const EXTRA: &[(&str, &str, Scene)] = &[
    ("empty", "bare-bar", Bare),
    ("empty", "bare-panel", NoPages),
    ("empty", "bare-home", Home(View::Empty)),
    ("empty", "pages-hidden", Hidden),
    ("empty", "page-loading", Status("late/main")),
    ("empty", "page-failed", Status("gone/main")),
    ("empty", "page-ready", Status("levels/main")),
    ("crowd", "crowd-bar", Bar),
    ("crowd", "crowd-more", More),
    ("crowd", "crowd-peek", Peek),
    ("crowd", "crowd-banner", Banner),
    ("crowd", "crowd-menu", Menu),
    ("crowd", "crowd-pages", Pages),
    ("crowd", "crowd-actions", Actions),
    ("crowd", "crowd-rust", Rust),
    ("sizes", "crowd-narrow", Narrow),
    ("sizes", "crowd-wide", Wide),
    ("sizes", "crowd-limit", Limit),
    ("home", "home-first", Home(View::First)),
    ("home", "home-last", Home(View::Last)),
    ("home", "home-edit", Home(View::Edit)),
    ("home", "home-narrow", Home(View::Narrow)),
    ("edges", "top-bar", Dock(Edge::Top, false)),
    ("edges", "top-panel", Dock(Edge::Top, true)),
    ("edges", "bottom-bar", Dock(Edge::Bottom, false)),
    ("edges", "bottom-panel", Dock(Edge::Bottom, true)),
    ("edges", "left-bar", Dock(Edge::Left, false)),
    ("edges", "left-panel", Dock(Edge::Left, true)),
    ("edges", "right-bar", Dock(Edge::Right, false)),
    ("edges", "right-panel", Dock(Edge::Right, true)),
    ("edges", "float-bar", Floating(false)),
    ("edges", "float-panel", Floating(true)),
    ("edges", "float-top", Floating(true)),
    ("edges", "float-top-corner", Floating(true)),
    ("edges", "float-corner", Floating(true)),
    ("edges", "float-lifted", Floating(true)),
    ("edges", "float-outside", Floating(true)),
    ("edges", "size-near", Dock(Edge::Top, true)),
    ("edges", "bar-rim", Dock(Edge::Top, false)),
    ("edges", "bar-wide", Dock(Edge::Top, false)),
    ("edges", "bar-fits", Dock(Edge::Top, false)),
    ("edges", "bar-float-wide", Floating(false)),
    ("edges", "size-on", Dock(Edge::Top, true)),
    ("edges", "size-height", Dock(Edge::Top, true)),
    ("edges", "size-corner", Dock(Edge::Top, true)),
    ("edges", "size-corner-on", Floating(true)),
    ("edges", "bottom-top-corner", Dock(Edge::Bottom, true)),
    ("edges", "top-corner", Dock(Edge::Top, true)),
    ("edges", "camera-bar", Notch(false)),
    ("edges", "camera-panel", Notch(true)),
    ("edges", "camera-banner", NotchBanner),
];

#[derive(Clone, Copy)]
pub struct Shot {
    pub name: &'static str,
    pub style: &'static str,
    pub scene: Scene,
}

impl Shot {
    pub fn spec(self) -> Spec {
        Spec {
            lang: if self.style.starts_with("en") {
                Lang::En
            } else {
                Lang::Zh
            },
            look: if self.style.ends_with("light") {
                Look::Light
            } else {
                Look::Dark
            },
            contrast: self.style.ends_with("strong"),
            ..Spec::default()
        }
    }
}

pub fn select(words: &[String]) -> Done<Vec<Shot>> {
    let mut shots = Vec::new();
    let mut found = vec![false; words.len()];
    for style in ["zh-dark", "en-light", "zh-strong", "zh-light", "en-dark"] {
        let original = STATES
            .iter()
            .map(|&(name, set)| ("original", name, Original(set)));
        let original = original.chain([("original", "popup", Popup)]);
        for (group, name, scene) in original.chain(EXTRA.iter().copied()) {
            let classic = group == "original";
            let included = match scene {
                Original(_) | Popup => !matches!(style, "zh-light" | "en-dark"),
                Narrow | Wide => true,
                Peek | Banner | Home(View::Empty) => matches!(style, "zh-dark" | "en-light"),
                _ => style == "zh-dark",
            };
            let mut selected = words.is_empty() && classic && included;
            let filename = format!("{style}-{name}");
            for (word, matched) in words.iter().zip(&mut found) {
                if word.strip_suffix(".png").unwrap_or(word) == filename
                    || (included
                        && (word == name || word == group || (!classic && word == "stress")))
                {
                    *matched = true;
                    selected = true;
                }
            }
            if selected {
                shots.push(Shot { name, style, scene });
            }
        }
    }
    if let Some(index) = found.iter().position(|matched| !matched) {
        return Err(format!(
            "未知出图选项 / Unknown --shoot selection: {}. original | stress | empty | crowd | sizes | home | edges | <scene> | <style>-<scene> (e.g. zh-dark-crowd-wide)",
            words[index]
        ).into());
    }
    Ok(shots)
}

const PANEL_SPACE: f64 = 56.0;

impl Scene {
    pub fn available(self) -> f64 {
        (self.work().width - PANEL_SPACE).min(MAX_WIDTH)
    }

    pub fn width(self) -> f64 {
        match self {
            Narrow | Rust | Pages | Menu | Actions | Home(View::Narrow) => MIN_WIDTH,
            Wide | Limit => MAX_WIDTH,
            _ => IslandSettings::default().panel.width,
        }
    }

    pub fn work(self) -> Room {
        match self {
            Original(_) | Popup => ROOM,
            Limit => Room {
                width: MAX_WIDTH + PANEL_SPACE,
                height: 400.0,
            },
            _ => Room {
                width: 1366.0,
                height: 768.0,
            },
        }
    }

    pub fn canvas(self) -> Room {
        let work = self.work();
        Room {
            width: (self.width() + PANEL_SPACE).max(1200.0).min(work.width),
            height: work.height.min(760.0),
        }
    }

    fn ground(self) -> Ground {
        let work = self.work();
        let width = work.width as i32;
        let area = Pixels::new(0, 0, width, work.height as i32);
        let notch = matches!(self, Notch(_) | NotchBanner)
            .then(|| Pixels::new(width / 2 - 100, 0, 200, 34));
        Ground {
            screens: Rc::new(move || {
                vec![Screen {
                    id: "demo".to_owned(),
                    area,
                    work: area,
                    primary: true,
                    scale: 1.0,
                    notch,
                }]
            }),
            cursor: Rc::new(|| CURSOR.get()),
        }
    }

    fn position(self) -> Option<Position> {
        let work = self.work();
        let (w, h) = (work.width as i32, work.height as i32);
        let dock = |edge, x, y| Position {
            edge: Some(edge),
            along: Some(0.5),
            ..Position::at(x, y)
        };
        match self {
            Dock(Edge::Left, _) => Some(dock(Edge::Left, 0, h / 2)),
            Dock(Edge::Right, _) => Some(dock(Edge::Right, w - STAGE_WIDTH as i32, h / 2)),
            Dock(Edge::Bottom, _) => Some(dock(
                Edge::Bottom,
                (w - STAGE_WIDTH as i32) / 2,
                h - STAGE_HEIGHT as i32,
            )),
            Floating(_) => Some(Position::at((w - STAGE_WIDTH as i32) / 2, 160)),
            _ => None,
        }
    }

    pub fn setup(
        self,
        island: &mut Island,
        fake: &Rc<Fake>,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) {
        if let Original(set) = self {
            island.set_pages(fake.pages(), cx);
            island.set_headers(fake.headers(), cx);
            island.set_trail(fake.trail(false), cx);
            set(island, fake, window, cx);
            return;
        }
        let mut settings = IslandSettings::default();
        settings.panel.width = self.width();
        if matches!(self, Notch(_) | NotchBanner) {
            settings.form = IslandForm::Notch;
        }
        if matches!(self, Peek) {
            settings.trigger = Trigger::Preview;
            settings.peek.layout = PeekLayout::Dual;
        }
        if matches!(self, Hidden) {
            let pages = fake.crowded_pages(false);
            settings.layout.hidden = pages.iter().map(|page| page.key.to_string()).collect();
            island.set_pages(pages, cx);
        }
        island.set_settings(settings, cx);
        island.set_ground(self.ground(), cx);
        if let Some(position) = self.position() {
            island.set_position(Some(position), cx);
        }
        match self {
            Original(_) | Popup | Bare => {}
            NoPages => island.unfold(OpenedBy::Click, window, cx),
            Hidden => {
                island.set_headers(crowd::headers(), cx);
                island.set_trail(fake.crowded_trail(), cx);
                island.unfold(OpenedBy::Click, window, cx);
            }
            Status(key) => {
                let mut pages = fake.pages();
                pages.retain_mut(|page| {
                    page.rank = Some(match page.key.as_ref() {
                        "late/main" => 0,
                        "gone/main" => 1,
                        "levels/main" => 2,
                        _ => return false,
                    });
                    true
                });
                island.set_pages(pages, cx);
                island.open_at(Some(key), OpenedBy::Click, window, cx);
            }
            Home(view) => {
                fake.home
                    .get_or_init(|| home::Home::new(fake.lang, view, window, cx));
                island.set_pages(vec![home::entry(fake)], cx);
                if view != View::Empty {
                    island.set_headers(vec![home::adjust()], cx);
                }
                island.unfold(OpenedBy::Click, window, cx);
            }
            _ => {
                let pages = fake.crowded_pages(matches!(self, Rust));
                let last = pages.last().map(|page| page.key.clone());
                island.set_pages(pages, cx);
                island.set_headers(crowd::headers(), cx);
                island.set_trail(fake.crowded_trail(), cx);
                island.set_hovers(fake.crowded_hovers(), cx);
                if matches!(self, Banner | NotchBanner | Notch(true)) {
                    island.notify_user(fake.crowded_banner(), window, cx);
                }
                match self {
                    Bar
                    | Banner
                    | Dock(_, false)
                    | Floating(false)
                    | Notch(false)
                    | NotchBanner => {}
                    More => island.list_more(window, cx),
                    Peek => island.peek(window, cx),
                    _ => island.open_at(last.as_deref(), OpenedBy::Click, window, cx),
                }
            }
        }
    }
}
