use std::{path::PathBuf, time::Duration};

use app_kit::{DragOut, Theme};
use app_shell_core::open::{
    session::OpenedBy,
    tuck::{RETRACT_MS, TuckedBy},
};
use app_shell_native::left_button_down;
use gpui::{App, Context, Div, ExternalPaths, SharedString, Styled, Task, Window, div, px};

use super::Island;

const RELEASE_LOOKS_PER_SECOND: u32 = 10;
const INSET: f32 = 3.0;

#[derive(Clone, Debug)]
struct Before {
    open: bool,
    page: Option<SharedString>,
    tucked: Option<TuckedBy>,
}

#[derive(Default)]
pub(super) struct Files {
    held: Option<Before>,
    ringed: bool,
    aside: Option<Task<()>>,
    pub(super) beside: bool,
    pub(super) outside: bool,
    seen: bool,
}

impl Files {
    pub fn is_over(&self) -> bool {
        self.held.is_some()
    }

    pub fn is_ringed(&self) -> bool {
        self.is_over() && self.ringed
    }

    pub fn take_seen(&mut self) -> bool {
        std::mem::take(&mut self.seen)
    }

    pub fn stands_aside(&self) -> bool {
        self.aside.is_some()
    }
}

impl Island {
    fn file_page(&self) -> Option<SharedString> {
        let order = self.book().order();
        let mut pages = order.into_iter().filter_map(|key| self.entry(key));
        pages
            .find(|page| page.is_for_files())
            .map(|page| page.key.clone())
    }

    fn open_page_takes_files(&self, cx: &App) -> bool {
        let open = self.active_entry().filter(|_| self.is_open());
        open.is_some_and(|page| page.is_for_files() || self.host.takes_files(&page.key, cx))
    }

    pub(super) fn files_moved(
        &mut self,
        spot: (f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.files.seen = true;
        let before = self.spot.replace(spot);
        let inside = self.pointer_is_inside();
        self.makes_way_beside(!inside, window, cx);
        if DragOut::is_on(cx) {
            self.spot = before;
            return;
        }
        if !inside {
            self.files_left(window, cx);
            return;
        }
        if self.files.is_over() {
            return;
        }
        let stays = self.open_page_takes_files(cx);
        let turns = !stays && self.settings.opens_for_files;
        let page = turns.then(|| self.file_page()).flatten();
        if !stays && page.is_none() {
            self.stand_aside(window, cx);
            return;
        }
        self.files.ringed = !stays;
        self.files.held = Some(Before {
            open: self.is_open(),
            page: self.active.clone(),
            tucked: self.away.tuck.by().filter(|_| self.away.is_away()),
        });
        if let Some(page) = &page {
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
        if self.files.held.take().is_none() {
            return;
        }
        let paths: Vec<PathBuf> = paths.paths().to_vec();
        if let Some(page) = self.active.clone().filter(|_| !paths.is_empty()) {
            self.host.files_dropped(&page, paths, cx);
        }
        self.files_landed(window, cx);
    }

    pub(super) fn files_let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.files.is_over() {
            return;
        }
        cx.defer_in(window, |island, window, cx| {
            if island.files.held.take().is_some() {
                island.files_landed(window, cx);
            }
        });
    }

    fn files_landed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spot = self.spot;
        self.pointer_moved(spot, window, cx);
        self.changed(window, cx);
    }

    pub(super) fn stops_standing_aside(&mut self) {
        self.files.aside = None;
        self.files.beside = false;
        self.pass_clicks(self.lets_through());
    }

    pub(super) fn stand_aside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                drop(island.update(cx, |island, _| {
                    if island.files.beside {
                        island.pass_clicks(island.lets_through());
                    }
                }));
            }
            drop(island.update(cx, |island, _| island.stops_standing_aside()));
        }));
    }

    #[cfg(test)]
    pub fn stands_aside(&self) -> bool {
        self.files.stands_aside()
    }

    pub(super) fn pass_clicks(&self, through: bool) {
        if let Some(seat) = self.seat() {
            seat.panel.soon(move |panel| panel.pass_through(through));
        }
    }
}

pub(super) fn ring(theme: &Theme, (width, height): (f32, f32), radii: [f32; 4]) -> Div {
    let [top_left, top_right, bottom_right, bottom_left] = radii.map(|radius| (radius - INSET).max(0.0));
    div()
        .absolute()
        .top(px(INSET))
        .left(px(INSET))
        .w(px((width - 2.0 * INSET).max(0.0)))
        .h(px((height - 2.0 * INSET).max(0.0)))
        .rounded_tl(px(top_left))
        .rounded_tr(px(top_right))
        .rounded_br(px(bottom_right))
        .rounded_bl(px(bottom_left))
        .border_2()
        .border_color(theme.colors.accent)
}
