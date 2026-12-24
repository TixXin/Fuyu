use std::{path::PathBuf, time::Duration};

use app_kit::{DragOut, Theme};
use app_shell_core::open::{
    session::OpenedBy,
    tuck::{RETRACT_MS, TuckedBy},
};
use app_shell_native::left_button_down;
use gpui::{Context, Div, ExternalPaths, SharedString, Styled, Task, Window, div, px};

use super::Island;

const RELEASE_LOOKS_PER_SECOND: u32 = 10;
const INSET: f32 = 3.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taker {
    pub page: Option<SharedString>,
}

#[derive(Clone, Debug)]
struct Before {
    open: bool,
    page: Option<SharedString>,
    tucked: Option<TuckedBy>,
}

#[derive(Default)]
pub(super) struct Files {
    taker: Option<Taker>,
    held: Option<Before>,
    aside: Option<Task<()>>,
    seen: bool,
}

impl Files {
    pub fn is_over(&self) -> bool {
        self.held.is_some()
    }

    pub fn take_seen(&mut self) -> bool {
        std::mem::take(&mut self.seen)
    }

    pub fn stands_aside(&self) -> bool {
        self.aside.is_some()
    }
}

impl Island {
    pub fn set_file_taker(
        &mut self,
        taker: Option<Taker>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if taker.is_none() {
            self.files_left(window, cx);
        }
        self.files.taker = taker;
    }

    pub(super) fn files_moved(
        &mut self,
        spot: (f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.files.seen = true;
        if DragOut::is_on(cx) {
            return;
        }
        self.spot = Some(spot);
        let inside = self.pointer_is_inside();
        let Some(taker) = self.files.taker.clone() else {
            if inside {
                self.stand_aside(window, cx);
            }
            return;
        };
        if !inside {
            self.files_left(window, cx);
            return;
        }
        if self.files.is_over() {
            return;
        }
        self.files.held = Some(Before {
            open: self.is_open(),
            page: self.active.clone(),
            tucked: self.away.tuck.by().filter(|_| self.away.is_away()),
        });
        if let Some(page) = &taker.page {
            self.open_at(Some(page), OpenedBy::Hover, window, cx);
        }
        cx.notify();
    }

    pub(super) fn files_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = self.files.held.take() else {
            return;
        };
        if !before.open {
            self.fold(window, cx);
        } else if let Some(page) = &before.page {
            self.go(page, window, cx);
        }
        if let Some(by) = before.tucked {
            self.tuck_by(by, Some(RETRACT_MS), window, cx);
        }
        self.pointer_moved(None, window, cx);
        self.changed(window, cx);
    }

    pub(super) fn files_dropped(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(taker) = self.files.taker.clone() else {
            return;
        };
        self.files.held = None;
        let paths: Vec<PathBuf> = paths.paths().to_vec();
        if !paths.is_empty() {
            self.host.files_dropped(taker.page, paths, cx);
        }
        let spot = self.spot;
        self.pointer_moved(spot, window, cx);
        self.changed(window, cx);
    }

    fn stand_aside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.files.stands_aside() {
            return;
        }
        self.pass_clicks(true);
        self.files.aside = Some(cx.spawn_in(window, async move |island, cx| {
            loop {
                let wait = Duration::from_secs(1) / RELEASE_LOOKS_PER_SECOND;
                cx.background_executor().timer(wait).await;
                if !left_button_down() {
                    break;
                }
            }
            drop(island.update(cx, |island, _| {
                island.files.aside = None;
                island.pass_clicks(island.lets_through());
            }));
        }));
    }

    pub(super) fn pass_clicks(&self, through: bool) {
        if let Some(seat) = self.seat() {
            seat.panel.soon(move |panel| panel.pass_through(through));
        }
    }
}

pub(super) fn ring(theme: &Theme, (width, height): (f32, f32), radius: f32) -> Div {
    let radius = (radius - INSET).max(0.0);
    div()
        .absolute()
        .top(px(INSET))
        .left(px(INSET))
        .w(px((width - 2.0 * INSET).max(0.0)))
        .h(px((height - 2.0 * INSET).max(0.0)))
        .rounded(px(radius))
        .border_2()
        .border_color(theme.colors.accent)
}
