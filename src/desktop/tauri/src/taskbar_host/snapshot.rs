use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::Serialize;
use windows::Win32::Foundation::{HWND, RECT};

use super::layout::{self, BarEdge, Part, PartRole, Rect, Span};
use crate::win32::{
    taskbar_shell::{self, TaskbarWidget, TaskbarWindow},
    taskbar_uia::{self, PartKind, TaskbarPart},
};

const KEEP_LAST_READ: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Widest {
    pub class: String,
    pub length: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Named {
    part: Part,
    class: String,
}

struct LastRead {
    bar: Span,
    buttons: Vec<Named>,
    at: Instant,
}

static LAST_READS: LazyLock<Mutex<HashMap<isize, LastRead>>> = LazyLock::new(Mutex::default);

#[derive(Clone)]
pub(crate) struct Bar {
    pub handle: HWND,
    pub rect: Rect,
    pub monitor: Rect,
    pub primary: bool,
    pub edge: BarEdge,
    pub hidden: bool,
    pub parts: Vec<Part>,
    pub readable: bool,
    pub widest: Option<Widest>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarLayout {
    primary: bool,
    edge: BarEdge,
    hidden: bool,
    auto_hide: bool,
    rect: Rect,
    monitor: Rect,
    free: Vec<Rect>,
}

pub(crate) fn rect(raw: RECT) -> Rect {
    Rect::new(raw.left, raw.top, raw.right, raw.bottom)
}

fn button(found: TaskbarPart) -> Named {
    let role = if found.kind == PartKind::Tray { PartRole::Tray } else { PartRole::Obstacle };
    Named { part: Part { role, rect: rect(found.rect) }, class: found.class }
}

fn widget(found: TaskbarWidget) -> Named {
    Named { part: Part { role: PartRole::Obstacle, rect: rect(found.rect) }, class: found.class }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn read_or_last(read: Option<Vec<Named>>, last: Option<LastRead>, bar: Span, now: Instant) -> Option<LastRead> {
    match read.filter(|buttons| !buttons.is_empty()) {
        Some(buttons) => Some(LastRead { bar, buttons, at: now }),
        None => last.filter(|last| last.bar == bar && now.duration_since(last.at) < KEEP_LAST_READ),
    }
}

fn remember(key: isize, read: Option<Vec<Named>>, bar: Span) -> Option<Vec<Named>> {
    let mut lasts = LAST_READS.lock().unwrap_or_else(PoisonError::into_inner);
    let last = read_or_last(read, lasts.remove(&key), bar, Instant::now())?;
    let buttons = last.buttons.clone();
    lasts.insert(key, last);
    Some(buttons)
}

struct Taken {
    parts: Vec<Part>,
    readable: bool,
    widest: Option<Widest>,
}

fn taken(bar: Rect, horizontal: bool, buttons: Option<Vec<Named>>, widgets: Vec<Named>, tray: impl FnOnce() -> Option<Rect>) -> Taken {
    let readable = buttons.is_some();
    let named: Vec<Named> = buttons
        .unwrap_or_default()
        .into_iter()
        .chain(widgets.into_iter().filter(|widget| overlaps(widget.part.rect, bar)))
        .filter(|named| !layout::covers_bar(named.part.rect, bar, horizontal))
        .collect();
    let widest = named
        .iter()
        .max_by_key(|named| layout::along(named.part.rect, horizontal).len())
        .map(|named| Widest { class: named.class.clone(), length: layout::along(named.part.rect, horizontal).len() });
    let mut parts: Vec<Part> = named.into_iter().map(|named| named.part).collect();
    if !readable {
        parts.extend(layout::guessed_parts(bar, tray(), horizontal));
    }
    Taken { parts, readable, widest }
}

fn bar(window: TaskbarWindow) -> Bar {
    let (bar_rect, monitor) = (rect(window.rect), rect(window.monitor));
    let edge = layout::bar_edge(bar_rect, monitor);
    let horizontal = edge.horizontal();
    let read = taskbar_uia::taskbar_parts(window.handle).map(|parts| parts.into_iter().map(button).collect());
    let buttons = remember(window.handle.0 as isize, read, layout::along(bar_rect, horizontal));
    let widgets = taskbar_shell::widgets_owned_by(window.handle).into_iter().map(widget).collect();
    let taken = taken(bar_rect, horizontal, buttons, widgets, || taskbar_shell::tray_rect(window.handle).map(rect));
    Bar {
        handle: window.handle,
        rect: bar_rect,
        monitor,
        primary: window.primary,
        edge,
        hidden: layout::is_hidden(bar_rect, monitor, edge),
        parts: taken.parts,
        readable: taken.readable,
        widest: taken.widest,
    }
}

pub(crate) fn read() -> Vec<Bar> {
    let windows = taskbar_shell::taskbars();
    LAST_READS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|key, _| windows.iter().any(|window| window.handle.0 as isize == *key));
    windows.into_iter().map(bar).collect()
}

impl Bar {
    pub(crate) fn free(&self, margin: i32) -> Vec<Span> {
        layout::free_spans(self.rect, &self.parts, self.edge.horizontal(), margin)
    }

    pub(crate) fn tray_start(&self) -> Option<i32> {
        layout::tray_start(&self.parts, self.edge.horizontal())
    }

    pub(crate) fn describe(&self, auto_hide: bool, margin: i32) -> TaskbarLayout {
        let horizontal = self.edge.horizontal();
        TaskbarLayout {
            primary: self.primary,
            edge: self.edge,
            hidden: self.hidden,
            auto_hide,
            rect: self.rect,
            monitor: self.monitor,
            free: self.free(margin).into_iter().map(|span| layout::place(self.rect, horizontal, span)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Rect = Rect::new(0, 1032, 1920, 1080);
    const GAP: i32 = 8;

    fn named(role: PartRole, class: &str, start: i32, end: i32) -> Named {
        Named { part: Part { role, rect: Rect::new(start, 1032, end, 1080) }, class: class.into() }
    }

    fn buttons() -> Vec<Named> {
        vec![
            named(PartRole::Obstacle, "ToggleButton", 560, 604),
            named(PartRole::Obstacle, "TaskButton", 604, 860),
            named(PartRole::Tray, "SystemTray.NormalButton", 1500, 1920),
        ]
    }

    fn spot(taken: &Taken, size: i32) -> Option<(i32, i32)> {
        let free = layout::free_spans(BAR, &taken.parts, true, GAP);
        let want = [layout::Want { size, min: size, prefer: None }];
        layout::arrange(&free, layout::tray_start(&taken.parts, true), &want, GAP)[0].map(|span| (span.start, span.end))
    }

    fn with(buttons: Option<Vec<Named>>, widgets: Vec<Named>) -> Taken {
        taken(BAR, true, buttons, widgets, || Some(Rect::new(1500, 1032, 1920, 1080)))
    }

    #[test]
    fn a_window_or_element_over_the_whole_bar_does_not_push_the_island_out() {
        let overlay = named(PartRole::Obstacle, "Overlay", 0, 1920);
        let background = named(PartRole::Obstacle, "Background", 10, 1900);
        let mut all = buttons();
        all.push(background);
        let taken = with(Some(all), vec![overlay]);
        assert_eq!(spot(&taken, 265), Some((1227, 1492)));
        assert_eq!(taken.widest, Some(Widest { class: "SystemTray.NormalButton".into(), length: 420 }));
    }

    #[test]
    fn buttons_the_tray_and_a_normal_widget_of_another_program_stay_clear() {
        let widget = named(PartRole::Obstacle, "Lyrics", 1200, 1490);
        assert_eq!(spot(&with(Some(buttons()), vec![widget.clone()]), 265), Some((927, 1192)));
        assert_eq!(spot(&with(None, vec![widget]), 200), Some((992, 1192)));
        let long = named(PartRole::Obstacle, "Quotes", 0, 1490);
        let full = with(Some(buttons()), vec![long]);
        assert_eq!(spot(&full, 265), None);
        assert_eq!(full.widest, Some(Widest { class: "Quotes".into(), length: 1490 }));
        let above = Named { part: Part { role: PartRole::Obstacle, rect: Rect::new(1200, 700, 1490, 1000) }, class: "Popup".into() };
        assert_eq!(spot(&with(Some(buttons()), vec![above]), 265), Some((1227, 1492)));
    }

    #[test]
    fn a_failed_read_keeps_the_last_one_for_a_while_and_then_guesses() {
        let start = Instant::now();
        let bar = Span { start: 0, end: 1920 };
        let first = read_or_last(Some(buttons()), None, bar, start);
        let soon = read_or_last(None, first, bar, start + Duration::from_secs(5));
        assert_eq!(soon.as_ref().map(|last| last.buttons.clone()), Some(buttons()));
        let empty = read_or_last(Some(Vec::new()), soon, bar, start + Duration::from_secs(10));
        assert_eq!(empty.as_ref().map(|last| last.buttons.clone()), Some(buttons()));
        assert!(read_or_last(None, empty, bar, start + KEEP_LAST_READ).is_none());
        let resized = read_or_last(Some(buttons()), None, bar, start);
        assert!(read_or_last(None, resized, Span { start: 0, end: 2560 }, start).is_none());

        let guessed = with(None, Vec::new());
        assert!(!guessed.readable);
        assert_eq!(spot(&guessed, 265), Some((1227, 1492)));
    }
}
