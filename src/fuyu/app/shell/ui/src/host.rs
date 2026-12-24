use std::path::PathBuf;

use app_kit::{Amount, Tone, icon::IconSource, time_text::Clock};
use app_shell_core::{
    arbiter::{
        banner::{Banner, Closed},
        lane::Lane,
    },
    bar::{gestures::Gesture, lanes::Side},
};
use gpui::{AnyElement, App, Pixels, SharedString, Size, Window};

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
    pub standing: Standing,
}

#[derive(Clone, Debug)]
pub struct TrailEntry {
    pub key: SharedString,
    pub plugin: SharedString,
    pub name: SharedString,
    pub icon: Option<IconSource>,
    pub text: SharedString,
    pub time: Option<Clock>,
    pub progress: Option<Amount>,
    pub tone: Tone,
    pub lane: Lane,
    pub side: Side,
    pub rank: u32,
    pub page: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub banner: Banner,
    pub icon: Option<IconSource>,
    pub tone: Tone,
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

    fn banner_read(&self, _plugin: &str, _id: &str, _read: bool, _cx: &mut App) {}

    fn card_keys(&self, _keys: &[String], _cx: &mut App) {}

    fn bar_gesture(&self, _gesture: &Gesture, _cx: &mut App) {}

    fn files_dropped(&self, _page: Option<SharedString>, _paths: Vec<PathBuf>, _cx: &mut App) {}
}
