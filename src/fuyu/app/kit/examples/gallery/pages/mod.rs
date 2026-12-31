mod badge;
mod button;
mod calendar_month;
mod canvas;
mod capsule;
mod chart;
mod chat;
mod choice;
mod code;
mod context_menu;
mod crumbs;
mod desk_card;
mod diff;
mod empty;
mod entry;
mod form;
mod grid;
mod group_order;
mod icon;
mod image;
mod image_annotate;
mod image_viewer;
mod input;
mod jellyfish;
mod list;
mod look_card;
pub use list::clip;
mod markdown;
mod metric;
mod moving;
mod peek;
mod popover;
mod preview;
mod progress;
mod screen_pick;
mod select;
mod side_nav;
mod side_shell;
mod slider;
mod sprite;
mod stack;
mod strip;
mod switch_table;
mod tab_pill;
mod table;
mod tabs;
mod text;
mod textarea;
mod time_text;
mod timed_text;
mod timeline;
mod toast;
mod toggle;
mod waveform;

use std::rc::Rc;

use app_kit::{Draw, Lang, Theme};
use gpui::{AnyElement, App, IntoElement, SharedString, Window};

pub struct Page {
    pub name: &'static str,
    pub states: fn(&mut Window, &mut App) -> Vec<State>,
    pub keys: &'static [&'static str],
}

pub struct State {
    pub name: &'static str,
    pub draw: Draw,
}

pub fn state<E: IntoElement>(name: &'static str, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> State {
    State { name, draw: Rc::new(move |window, cx| -> AnyElement { draw(window, cx).into_any_element() }) }
}

pub fn say(cx: &App, zh: &'static str, en: &'static str) -> SharedString {
    match Theme::of(cx).lang {
        Lang::Zh => zh.into(),
        Lang::En => en.into(),
    }
}

pub fn now(cx: &App) -> u64 {
    let since = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or_default()
}

const fn page(name: &'static str, states: fn(&mut Window, &mut App) -> Vec<State>, keys: &'static [&'static str]) -> Page {
    Page { name, states, keys }
}

pub const ALL: &[Page] = &[
    page("stack", stack::states, &[]),
    page("text", text::states, &[]),
    page("time_text", time_text::states, &[]),
    page("icon", icon::states, &[]),
    page("badge", badge::states, &[]),
    page("empty", empty::states, &[]),
    page("button", button::states, &["tab"]),
    page("toggle", toggle::states, &["tab"]),
    page("choice", choice::states, &["tab"]),
    page("select", select::states, &["tab", "tab", "tab", "enter", "down"]),
    page("slider", slider::states, &["tab"]),
    page("input", input::states, &["tab"]),
    page("form", form::states, &[]),
    page("look_card", look_card::states, &["tab"]),
    page("list", list::states, &["tab", "down", "f2"]),
    page("grid", grid::states, &["tab", "right"]),
    page("group_order", group_order::states, &["tab", "down"]),
    page("table", table::states, &["tab", "down"]),
    page("switch_table", switch_table::states, &["tab", "right", "down"]),
    page("timeline", timeline::states, &["tab", "down"]),
    page("tabs", tabs::states, &["tab"]),
    page("tab_pill", tab_pill::states, &["tab", "right"]),
    page("capsule", capsule::states, &["tab"]),
    page("crumbs", crumbs::states, &["tab"]),
    page("entry", entry::states, &["tab"]),
    page("desk_card", desk_card::states, &["tab"]),
    page("strip", strip::states, &["tab"]),
    page("side_nav", side_nav::states, &["tab", "down"]),
    page("side_shell", side_shell::states, &[]),
    page("metric", metric::states, &[]),
    page("jellyfish", jellyfish::states, &[]),
    page("moving", moving::states, &[]),
    page("peek", peek::states, &[]),
    page("preview", preview::states, &[]),
    page("form_picks", form::picks, &["tab"]),
    page("form_tables", form::tables, &[]),
    page("progress", progress::states, &[]),
    page("image", image::states, &[]),
    page("image_annotate", image_annotate::states, &["r"]),
    page("screen_pick", screen_pick::states, &[]),
    page("context_menu", context_menu::states, &["tab", "shift-f10", "down", "down"]),
    page("popover", popover::states, &["tab"]),
    page("popover_middle", popover::middle, &[]),
    page("toast", toast::states, &[]),
    page("code", code::states, &["tab"]),
    page("diff", diff::states, &[]),
    page("markdown", markdown::states, &[]),
    page("textarea", textarea::states, &["tab"]),
    page("image_viewer", image_viewer::states, &["tab"]),
    page("calendar_month", calendar_month::states, &["tab", "tab", "tab", "right"]),
    page("canvas", canvas::states, &["tab", "right"]),
    page("chat", chat::states, &["tab"]),
    page("sprite", sprite::states, &["tab"]),
    page("chart", chart::states, &["tab", "left", "left", "left"]),
    page("waveform", waveform::states, &[]),
    page("timed_text", timed_text::states, &[]),
];
