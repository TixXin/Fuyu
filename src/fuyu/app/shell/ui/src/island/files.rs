use std::{rc::Rc, time::Duration};

use app_kit::{DragOut, Theme};
use app_shell_core::open::{
    session::OpenedBy,
    tuck::{RETRACT_MS, TuckedBy},
};
use app_shell_core::pages::size::PanelSize;
use app_shell_native::left_button_down;
use gpui::{
    AnyWindowHandle, App, Context, Div, ExternalPaths, SharedString, Styled, Subscription, Task,
    Window, div, px,
};

use super::{Face, Island};

mod finish;

const RELEASE_LOOKS_PER_SECOND: u32 = 10;
const INSET: f32 = 3.0;

#[derive(Clone, Debug)]
struct Before {
    open: bool,
    page: Option<SharedString>,
    card_serial: u64,
    tucked: Option<TuckedBy>,
    ringed: bool,
}

struct Incoming {
    window: AnyWindowHandle,
    payload: *const ExternalPaths,
    release: Option<Rc<()>>,
    passing: bool,
    _activation: Subscription,
    _visibility: Subscription,
}

#[derive(Default)]
pub(super) struct Files {
    incoming: Option<Incoming>,
    held: Option<Before>,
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
        self.held.as_ref().is_some_and(|before| before.ringed)
    }

    pub fn take_seen(&mut self) -> bool {
        std::mem::take(&mut self.seen)
    }

    pub fn stands_aside(&self) -> bool {
        self.aside.is_some() || self.incoming.as_ref().is_some_and(|drag| drag.passing)
    }
}

impl Island {
    fn file_window(&self, window: &Window) -> bool {
        let owner = Some(window.window_handle());
        self.window.get() == owner
            && self.relay != owner
            && !self.is_hidden()
            && self.picture.is_none()
    }

    fn file_page(&self) -> Option<SharedString> {
        if self.showing_page().is_some_and(|page| {
            page.key == "fuyu#home" && page.plugin.is_empty() && self.holds.holds(Some(&page.key))
        }) {
            return None;
        }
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
        payload: *const ExternalPaths,
        card_serial: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_window(window) {
            return;
        }
        let outgoing = DragOut::is_on(cx);
        if !outgoing {
            self.track_files(payload, window, cx);
        } else if self.files.incoming.is_some() {
            self.finish_files(window, cx);
        }
        self.files.seen = true;
        let before = self.spot.replace(spot);
        let inside = self.pointer_is_inside();
        self.makes_way_beside(!inside, window, cx);
        if outgoing {
            self.spot = before;
            return;
        }
        if !inside {
            self.restore_after_files(window, cx);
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
        if self.files.stands_aside() {
            self.stops_standing_aside();
        }
        self.files.held = Some(Before {
            open: self.is_open(),
            page: self.active.clone(),
            card_serial,
            tucked: self.away.tuck.by().filter(|_| self.away.is_away()),
            ringed: !stays,
        });
        if let Some(page) = &page {
            self.open_at(Some(page), OpenedBy::Hover, window, cx);
        }
        cx.notify();
    }

    fn restore_after_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn page_visible_for_files(&self, panel: Option<(PanelSize, bool)>, window: &Window) -> bool {
        if self.desk.banners().shown().is_none() {
            return true;
        }
        let Some((size, true)) = panel else { return false };
        if self.face != Face::Panel || self.panel_size() != size || self.painted(window).is_none() {
            return false;
        }
        let Some(outline) = self.outline_drawn() else { return false };
        let clip = outline.intersect(&window.fully_visible_bounds()).intersect(&self.scroll.bounds());
        self.scroll.bounds_for_item(0).is_some_and(|body| !body.intersect(&clip).is_empty())
    }

    pub(super) fn files_dropped(
        &mut self,
        paths: &ExternalPaths,
        card_serial: u64,
        panel: Option<(PanelSize, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.current_drag(window) else {
            return;
        };
        let Some(before) = &self.files.held else { return };
        if drag.release.is_none() || !std::ptr::eq(drag.payload, paths) {
            return;
        }
        if !paths.paths().is_empty()
            && before.card_serial == card_serial
            && self.shown.scroll.serial == card_serial
            && self.page_visible_for_files(panel, window)
            && self.open_page_takes_files(cx)
            && let Some(page) = &self.active
        {
            self.host.files_dropped(page, paths.paths().to_vec(), cx);
        }
        self.finish_files(window, cx);
    }

    pub(super) fn stops_standing_aside(&mut self) {
        self.files.aside = None;
        if let Some(drag) = &mut self.files.incoming {
            drag.passing = false;
        }
        self.files.beside = false;
        self.pass_clicks(self.lets_through());
    }

    pub(super) fn stand_aside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.files.stands_aside() {
            return;
        }
        self.pass_clicks(true);
        if let Some(drag) = &mut self.files.incoming {
            drag.passing = true;
            return;
        }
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
