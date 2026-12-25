use std::path::PathBuf;

use app_kit::{Amount, Tone, icon::IconSource, text::Span, time_text::Clock, timed_text::Sung};
use app_shell_core::{
    arbiter::{
        banner::{Banner, Closed},
        lane::Lane,
        outlet::Errand,
    },
    bar::{gestures::Gesture, lanes::Side},
    place::Position,
};
use gpui::{AnyElement, App, IntoElement, Pixels, SharedString, Size, Window, div};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    Ready,
    Starting,
    Stuck,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub title: SharedString,
    pub icon: IconSource,
    pub rank: Option<i32>,
    pub height: Option<f64>,
    pub takes_files: bool,
    pub standing: Standing,
}

impl PageEntry {
    pub(crate) fn is_for_files(&self) -> bool {
        self.takes_files && self.standing != Standing::Stuck
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub pages: Vec<SharedString>,
}

#[derive(Clone, Debug)]
pub struct TrailEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub name: SharedString,
    pub icon: Option<IconSource>,
    pub text: SharedString,
    pub sung: Option<Sung>,
    pub time: Option<Clock>,
    pub progress: Option<Amount>,
    pub tone: Tone,
    pub lane: Lane,
    pub side: Side,
    pub center: bool,
    pub rank: u32,
    pub page: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub name: SharedString,
    pub icon: Option<IconSource>,
    pub spans: Vec<Span>,
    pub measure: SharedString,
    pub lane: Lane,
    pub lasts_ms: Option<f64>,
    pub revision: u64,
    pub page: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub banner: Banner,
    pub icon: Option<IconSource>,
    pub tone: Tone,
    pub on: String,
    pub page: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    PageSeen {
        key: SharedString,
        seen: bool,
    },
    Retry {
        plugin: SharedString,
    },
    TrailPressed {
        key: SharedString,
    },
    BannerPressed {
        plugin: String,
        id: String,
        action: String,
    },
    BannerShown {
        plugin: String,
        id: String,
    },
    BannerClosed {
        plugin: String,
        id: String,
        why: Closed,
    },
    LastPage {
        key: SharedString,
    },
    Toast(Errand),
    ToastOpened {
        plugin: String,
        id: String,
    },
}

pub trait Host {
    fn page(
        &self,
        page: &PageEntry,
        size: Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement;

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement;

    fn told(&self, deed: Deed, cx: &mut App);

    fn settings_wanted(&self, _cx: &mut App) {}

    fn header(&self, _entry: &HeaderEntry, _window: &mut Window, _cx: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn headers_seen(&self, _keys: &[SharedString], _cx: &mut App) {}

    fn line(
        &self,
        _key: &SharedString,
        _centered: bool,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyElement> {
        None
    }

    fn line_seen(&self, _key: Option<&SharedString>, _cx: &mut App) {}

    fn line_pressed(&self, _key: &SharedString, _cx: &mut App) {}

    fn line_over(&self, _key: &SharedString, _revision: u64, _cx: &mut App) {}

    fn banner_read(&self, _plugin: &str, _id: &str, _read: bool, _cx: &mut App) {}

    fn card_keys(&self, _keys: &[String], _cx: &mut App) {}

    fn bar_gesture(&self, _gesture: &Gesture, _cx: &mut App) {}

    fn position_kept(&self, _cx: &App) -> Option<Position> {
        None
    }

    fn position_changed(&self, _position: Option<&Position>, _cx: &mut App) {}

    fn takes_files(&self, _page: &SharedString, _cx: &App) -> bool {
        false
    }

    fn escape(&self, _page: &SharedString, _cx: &mut App) -> bool {
        false
    }

    fn files_dropped(&self, _page: &SharedString, _paths: Vec<PathBuf>, _cx: &mut App) {}
}
