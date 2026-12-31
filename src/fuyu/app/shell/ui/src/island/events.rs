mod cover;
mod header_blank;
mod outside;

pub(super) use header_blank::HeaderPress;
pub(super) use outside::OutsidePresses;

use std::{ops::ControlFlow, rc::Rc};

use app_kit::DragOut;
use app_shell_core::{
    arbiter::{
        attention::{Cause, Refused},
        desk::Wishes,
    },
    open::{
        collapse::{Leaving, Trigger},
        focus::{DWELL_MS, FocusMove, Pointer},
        session::{Change, OpenedBy},
    },
    pages::start::{Opening, StartPage, active_page},
};
use app_shell_native::{Panel, Reason};
use futures::channel::oneshot;
use gpui::{Context, Pixels, Point, ScrollHandle, SharedString, Task, Window, px};

use super::{Face, Island, now, trail::{Drawn, Slot, TrailRoute}};
use crate::{NotBack, TrailReply, back, drag::is_beyond, host::Deed, panel::Pulse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    First(Reason),
    Again,
}

impl Island {
    pub(super) fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        if self.visit.tick(at) {
            self.host.visit_ended();
        }
        self.cancel_blocked_hover();
        if self.session.due_change(at) == Some(Change::Open)
            && let Some(wait) = self.aim_wait()
        {
            self.session.wait_to_open(wait);
        }
        self.peek_tick(window, cx);
        if self.session.due_change(at) == Some(Change::Close)
            && (self.is_hidden()
                || self.session.is_hovering()
                || self.pointer_is_inside()
                || !self.closes_on_leave())
        {
            self.session.cancel_close();
        }
        if let Some(change) = self.session.tick(at) {
            match change {
                Change::Open => {
                    self.presses.hover_opened(at);
                    self.opened(None, window, cx);
                }
                Change::Close => self.closed(window, cx),
            }
        }
        self.tuck_tick(window, cx);
        self.finish_flash(at, cx);
        self.end_borrowing(at);
        self.let_waiting_out(window, cx);
        self.fold_tag_in_time(at, window, cx);
        self.end_pointed_in_time(at, cx);
        self.ripple.finish(at);
        let told = self.desk.tick(at);
        self.hear(told, cx);
        if self
            .dwells_since
            .is_some_and(|since| at >= since + DWELL_MS)
        {
            self.dwells_since = None;
            self.move_keyboard(Reason::Hover, window, cx);
        }
        if self.retry.due_at().is_some() {
            let mut again = false;
            self.retry.tick(at, || {
                again = true;
                false
            });
            if again {
                self.ask_keyboard(Ask::Again, window, cx);
            }
        }
        self.changed(window, cx);
    }

    pub(crate) fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.catch_up(window, cx);
        cx.notify();
    }

    pub(super) fn catch_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.away.redraw_hidden) && self.relay != Some(window.window_handle()) {
            self.release_keyboard(window, cx);
            self.interrupt_page_gestures(now(cx));
            self.redraw_hidden(window, cx);
        }
        self.track_pause(window, cx);
        self.look_where(cx);
        self.settle_tags(cx);
        self.present_notice(window, cx);
        self.sync_turning(now(cx));
        self.sync_jelly(cx);
        self.lights.tick(&self.desk, &self.reminders.settings, now(cx));
        self.send_toasts(cx);
        self.give_way(window, cx);
        self.peek_sync(now(cx));
        self.note_tuck(cx);
        self.check_trail_layer(window, cx);
        self.settle_lines(cx);
        self.watch_quiet(now(cx));
        self.report_page(cx);
        self.report_hovers(cx);
        self.follow_missed(cx);
        self.report_keys(cx);
        self.schedule(window, cx);
    }

    fn live_page(&self, window: &Window, cx: &Context<Self>) -> Option<SharedString> {
        if self.settings.start != StartPage::Active || self.picture.is_some() || self.is_hidden() {
            return None;
        }
        let frame = self.painted(window)?;
        let line = frame.line.as_ref().map(|line| line.page.as_ref());
        let mut live = if frame.bar {
            self.peek.item_spots.borrow().live_entries(&self.trail, &self.settings)
        } else {
            Vec::new()
        };
        live.sort_by_key(|entry| std::cmp::Reverse(self.desk.lane(&entry.plugin, entry.lane)));
        let live = live.into_iter().map(|entry| entry.page.as_deref());
        let cards = self.live_hover_pages(&frame, now(cx));
        let page = active_page(&self.book(), [line], live, cards);
        page.map(|page| SharedString::from(page.to_owned()))
    }

    pub fn unfold(&mut self, by: OpenedBy, window: &mut Window, cx: &mut Context<Self>) {
        self.open_at(None, by, window, cx);
    }

    pub fn open_at(
        &mut self,
        page: Option<&str>,
        by: OpenedBy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.lets_open(by) {
            return;
        }
        let asked = matches!(by, OpenedBy::Click | OpenedBy::Shortcut);
        if asked { self.cancel_mount_focus(); }
        self.take_over_panel();
        if let Some(page) = page
            && self.host.opens_beside(page, by != OpenedBy::Plugin, cx)
        {
            return;
        }
        if by != OpenedBy::Hover {
            self.away.tuck.show();
        }
        if self.session.open(by) {
            self.opened(page, window, cx);
        } else if let Some(page) = page {
            self.go(page, window, cx);
        }
        if asked {
            self.focus_opening(page, window, cx);
        }
        self.changed(window, cx);
    }

    pub(super) fn page_of(&self, plugin: &str) -> Option<SharedString> {
        let order = self.book();
        let mut pages = order.order().into_iter().filter_map(|key| self.entry(key));
        pages
            .find(|page| page.plugin == plugin)
            .or_else(|| {
                let own = self.pages.iter().filter(|page| page.plugin == plugin);
                own.min_by_key(|page| self.settings.layout.is_hidden(&page.key))
            })
            .map(|page| page.key.clone())
    }

    pub fn open_beside(&mut self, plugin: &str, cx: &mut Context<Self>) -> bool {
        let page = self.page_of(plugin);
        let opened = page.is_some_and(|page| self.host.opens_beside(&page, true, cx));
        if opened { self.cancel_mount_focus(); }
        opened
    }

    pub fn open_page_of(&mut self, plugin: &str, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.page_of(plugin);
        self.open_at(page.as_deref(), OpenedBy::Click, window, cx);
    }

    pub fn fold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.close() {
            self.closed(window, cx);
        }
        self.changed(window, cx);
    }

    pub fn toggle(&mut self, by: OpenedBy, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            self.fold(window, cx);
        } else {
            self.unfold(by, window, cx);
        }
    }

    pub(super) fn opened(&mut self, page: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.visit.opened();
        self.pace.turned(true, now(cx));
        self.paging.changed(now(cx));
        self.repaint = None;
        self.needs_repaint = false;
        let urgent = self
            .desk
            .banners()
            .shown()
            .filter(|banner| banner.stays())
            .and_then(|banner| {
                self.pages
                    .iter()
                    .find(|page| page.plugin == banner.plugin)
                    .map(|page| page.key.to_string())
            });
        let urgent = urgent.or_else(|| self.line_leads_to());
        let live = self.live_page(window, cx);
        let book = self.book();
        let chosen = Opening {
            start: self.settings.start,
            home: self
                .entry("fuyu#home")
                .filter(|page| page.plugin.is_empty())
                .map(|page| page.key.as_ref()),
            fixed: self.settings.fixed_page.as_deref(),
            active: live.as_deref(),
            urgent: page.or(urgent.as_deref()),
            last: self.last.as_deref(),
        }
        .page(&book)
        .map(|page| SharedString::from(page.to_owned()));
        self.active = chosen.filter(|key| self.entry(key).is_some());
        self.opened_line(window, cx);
        self.turned = false;
        self.pulse = None;
        self.forget_arrows();
        self.scroll = ScrollHandle::new();
        self.listing = false;
        self.close_peek(true);
        self.remember(cx);
    }

    pub(super) fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_mount_focus();
        self.locked = false;
        self.outside.page_ended();
        self.pace.turned(false, now(cx));
        self.close_notice_panel(cx);
        self.end_resize(cx);
        self.resize.close_menu();
        self.paging = Default::default();
        self.popups.close_all(window, cx);
        self.shown.asking = None;
        self.needs_repaint = cfg!(windows);
        self.visit.folded(now(cx));
        self.presses.reset();
        self.away.tuck.closed(now(cx));
        if let Some(plugin) = self.desk.folded(now(cx)) {
            self.check_demotion(&plugin, cx);
        }
        self.dwells_since = None;
        self.release_keyboard(window, cx);
    }

    fn remember(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self
            .active
            .clone()
            .filter(|key| self.last.as_ref() != Some(key))
        {
            self.last = Some(key.clone());
            self.tell(Deed::LastPage { key }, cx);
        }
    }

    pub fn go(&mut self, page: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.entry(page).map(|page| page.key.clone()) else {
            return;
        };
        if self.is_open() && self.active.as_ref() != Some(&key) {
            self.take_over_panel();
            self.paging.changed(now(cx));
            self.resize.close_menu();
            self.popups.close_all(window, cx);
            self.turned = true;
            self.scroll = ScrollHandle::new();
        }
        self.active = Some(key);
        self.remember(cx);
        self.changed(window, cx);
    }

    pub fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        use app_shell_core::pages::layout::Step;
        let step = if forward { Step::Forward } else { Step::Back };
        let next = self
            .active
            .as_deref()
            .and_then(|page| self.book().cycle(page, step))
            .map(str::to_owned);
        if let Some(page) = next {
            self.go(&page, window, cx);
            self.light_arrow(forward, cx);
        }
    }

    fn light_arrow(&mut self, forward: bool, cx: &mut Context<Self>) {
        let number = self.pulse.map_or(0, |pulse| pulse.number.wrapping_add(1));
        self.pulse = Some(Pulse {
            forward,
            number,
            lit: true,
        });
        let lit = cx.background_executor().timer(Self::theme(cx).motion.slow);
        cx.spawn(async move |island, cx| {
            lit.await;
            drop(island.update(cx, |island, cx| {
                if let Some(pulse) = &mut island.pulse
                    && pulse.number == number
                {
                    pulse.lit = false;
                    cx.notify();
                }
            }));
        })
        .detach();
    }

    pub(super) fn back_to_top(&mut self, cx: &mut Context<Self>) -> bool {
        let scrolled = self.scroll.offset().y < px(-1.0);
        if scrolled {
            self.scroll.set_offset(Point::default());
            cx.notify();
        }
        scrolled
    }

    pub(crate) fn watch_carrying(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window.set(Some(window.window_handle()));
        self.carrying = Some(cx.observe_global_in::<DragOut>(window, |island, window, cx| {
            if !DragOut::is_on(cx) {
                island.away.pressing = false;
                island.put_out(window, cx);
            }
        }));
    }

    pub(super) fn pointer_seen(
        &mut self,
        spot: Option<(f64, f64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_hidden() {
            return;
        }
        if DragOut::is_on(cx) || (self.away.pressing && cx.has_active_drag()) {
            self.spot = spot;
            self.away.carrying = true;
            self.carried(window, cx);
            return;
        }
        self.away.carrying = false;
        self.files.outside = false;
        if spot.is_some_and(|(x, y)| self.covers((x as f32, y as f32))) {
            self.wake_up(window, cx);
        }
        self.pointer_moved(spot, window, cx);
    }

    pub(crate) fn heard(
        &mut self,
        at: Point<Pixels>,
        held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let beyond = is_beyond(at, window);
        if beyond {
            let spot = (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)));
            self.pointer_seen(Some(spot), window, cx);
        }
        if self.away.pressing && !held && (beyond || !cx.has_active_drag()) {
            self.pressing(false, window, cx);
        }
    }

    pub(super) fn put_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.away.carrying) {
            cx.defer_in(window, |island, window, cx| {
                let spot = island.pointer_spot().or(island.spot);
                island.pointer_moved(spot, window, cx);
            });
        }
    }

    pub(crate) fn pointer_moved(
        &mut self,
        spot: Option<(f64, f64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_hidden() || self.put.is_dragging() || self.resizing() {
            return;
        }
        self.track_grip(spot, cx);
        if self.resize.released {
            if spot.is_none() || spot == self.spot {
                return;
            }
            self.resize.released = false;
        }
        if self.away.pressing && self.is_open() && spot.is_some() {
            self.spot = spot;
            return;
        }
        let moved = spot.is_some() && spot != self.spot;
        self.spot = spot;
        self.nears_arrow(spot, cx);
        let held = self.linger.held();
        let inside = self.pointer_is_inside();
        if held != self.linger.held() {
            cx.notify();
        }
        let at = now(cx);
        let entering = inside && !self.session.is_hovering();
        let peek_changed = self.peek_moved(spot, inside, at);
        self.pointer(inside, window, cx);
        let resumed = moved && inside && !entering && self.resume_aim(window, cx);
        if peek_changed && !resumed {
            self.report_hovers(cx);
            self.schedule(window, cx);
            cx.notify();
        }
        if moved {
            self.away.idle.touched(at);
            if inside && self.is_tucked() && self.away.tuck.due_at().is_none() {
                self.away.tuck.moved(self.reach(), at);
                self.schedule(window, cx);
            }
        }
        if spot.is_none() {
            self.away.pressing = false;
        }
    }

    fn banner_blocks_hover(&self) -> bool {
        self.desk.banners().shown().is_some_and(|banner| {
            !self.host.plugin_banner(&banner.plugin) || banner.buttons.is_empty()
        })
    }

    pub(super) fn hover_blocked(&self) -> bool {
        self.is_hidden()
            || self.resize.blocks_hover()
            || self.over_bar_grip()
            || self.holds_back()
            || self.popups.is_open()
            || self.shown.asking.is_some()
            || self.said.is_some()
            || self.lists_more()
            || self.away.is_away()
            || self.away.pressing
            || self.away.carrying
            || self.files.is_over()
            || self.files.stands_aside()
            || self.put.is_dragging()
            || self.put.was_dragged()
            || self.away.yielding.quiet
            || (self.face == Face::Bar
                && self.spot.zip(self.bounds()).is_none_or(|(at, bar)| !bar.contains(at)))
    }

    fn panel_hover_blocked(&self) -> bool {
        self.locked || self.hover_blocked() || self.banner_blocks_hover() || self.line_only_acts()
    }

    pub(super) fn cancel_blocked_hover(&mut self) {
        if self.session.opening().is_some()
            && (self.settings.trigger != Trigger::Hover || self.panel_hover_blocked())
        {
            self.session.stand_down();
        }
    }

    fn closes_on_leave(&self) -> bool {
        self.collapse_rules().on_leave(Leaving {
            opened_by_hover: self.session.opened_by() == Some(OpenedBy::Hover),
            focused: self.keyboard.holds(),
            quiet: self.away.yielding.quiet,
            overlay_open: self.popups.is_open() || self.shown.asking.is_some() || self.resize.menu,
        })
    }

    pub(super) fn pointer(&mut self, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        if inside == self.session.is_hovering() {
            if !inside && self.listing {
                self.listing = false;
                self.changed(window, cx);
            }
            return;
        }
        let at = now(cx);
        #[cfg(target_os = "macos")]
        self.look_haptic(inside, cx);
        let quiet = self.away.yielding.quiet;
        let waits = self.panel_hover_blocked();
        let rules = self.settings.hover_rules(waits, self.closes_on_leave());
        self.listing &= inside;
        self.away.tuck.hover(inside, self.reach(), at);
        self.session.hover(inside, rules, at);
        self.peek_hover(inside, at);
        self.desk.hover_banner(inside, at);
        self.touch_card(inside);
        self.tags.hover(inside, self.settings.close_delay_ms, at);
        let dwells = inside && !quiet && self.settings.hover_takes_keyboard;
        self.dwells_since = dwells.then_some(at);
        if !inside {
            self.move_keyboard(Reason::Hover, window, cx);
        }
        self.tick(window, cx);
    }

    pub(crate) fn move_keyboard(&mut self, why: Reason, window: &mut Window, cx: &mut Context<Self>) {
        let pointer = Pointer {
            expanded: self.is_open(),
            hovering: self.session.is_hovering() || (self.is_open() && why == Reason::Asked),
            editing: self.keyboard.holds() && !self.session.is_hovering(),
            selecting: false,
            blocked: false,
        };
        match pointer.focus() {
            FocusMove::Take => self.ask_keyboard(Ask::First(why), window, cx),
            FocusMove::Keep => {}
            FocusMove::Release => self.release_keyboard(window, cx),
        }
    }

    fn ask_keyboard(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_hidden() || self.waiting_for_mount() || (self.keyboard.is_away() && ask == Ask::First(Reason::Hover)) {
            return;
        }
        let Some(seat) = &self.seat else {
            return;
        };
        let Some(number) = self.keyboard.ask() else {
            return;
        };
        let why = match ask {
            Ask::First(why) => why,
            Ask::Again => Reason::Asked,
        };
        let (answer, answered) = oneshot::channel();
        let live = Rc::downgrade(&self.live);
        seat.panel.soon(move |panel| {
            if live.upgrade().is_none() {
                return;
            }
            if answer.send(panel.take_keyboard(why)).is_err() {
                panel.give_back_keyboard(why);
            }
        });
        cx.spawn_in(window, async move |island, cx| {
            let taken = answered.await.unwrap_or(false);
            drop(island.update_in(cx, |island, window, cx| {
                if !island.keyboard.answer(number, taken) {
                    return;
                }
                if taken {
                    island.retry.stop();
                } else if ask == Ask::First(Reason::Asked) {
                    island.retry.start(now(cx));
                }
                island.changed(window, cx);
            }));
        })
        .detach();
    }

    fn release_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.retry.stop();
        if !self.keyboard.release() {
            return;
        }
        window.blur(cx);
        if let Some(seat) = self.seat() {
            seat.panel
                .soon(|panel| panel.give_back_keyboard(Reason::Asked));
        }
    }

    pub fn hand_back(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), NotBack>> {
        let Some(panel) = self.seat().map(|seat| seat.panel.clone()).filter(Panel::in_front) else {
            return Task::ready(Ok(()));
        };
        let back = back::hand_back(&panel, cx);
        if self.is_open() && self.collapse_rules().on_blur() {
            self.fold(window, cx);
        }
        self.release_keyboard(window, cx);
        back
    }

    pub fn pressed_outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.owns_press_window(window.window_handle()) {
            return;
        }
        self.cancel_trail();
        if self.dismiss_overlay(window, cx) {
            return;
        }
        if self.is_open() {
            let Some(body) = self.current_panel_body() else { return };
            if body && self.back_from_page(cx) {
                return;
            }
            if self.collapse_rules().on_blur() {
                self.fold(window, cx);
            }
            return;
        }
        self.listing = false;
        self.close_peek(false);
        self.fold_tag();
        let told = self.desk.looked_away(now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub(super) fn pressed_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let live = Rc::downgrade(&self.live);
        cx.defer_in(window, move |island, window, cx| {
            if !island.is_hidden() && island.is_open() && live.ptr_eq(&Rc::downgrade(&island.live)) {
                island.focus_opening(None, window, cx);
            }
        });
    }

    pub(crate) fn bar_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_hidden() && !self.locked_shut() {
            self.unfold(OpenedBy::Click, window, cx);
        }
    }

    pub(super) fn perform_trail(
        &mut self,
        drawn: &Drawn,
        keyboard: Option<&gpui::FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current_trail(drawn, window, cx) {
            return;
        }
        let mut restore = None;
        let page = match &drawn.route {
            TrailRoute::Rejected if drawn.local() => {
                let Some(original) = drawn.manual_pause() else { return };
                self.apply_pause(original, window, cx);
                restore = keyboard;
                None
            }
            TrailRoute::Rejected => return,
            TrailRoute::Legacy => {
                self.tell(Deed::TrailPressed { key: drawn.key.clone() }, cx);
                drawn.page.as_ref()
            }
            TrailRoute::Bound(target) if self.sent.holds_trail(target) => return,
            TrailRoute::Bound(target) => match self.host.submit_trail(target, cx) {
                ControlFlow::Continue(receipt) => {
                    return self.await_trail(drawn.clone(), target.clone(), receipt, keyboard, window, cx);
                }
                ControlFlow::Break(TrailReply::Rejected) => return,
                ControlFlow::Break(TrailReply::Accepted) => {
                    restore = keyboard;
                    None
                }
                ControlFlow::Break(TrailReply::Open(page)) => {
                    if target.page() != Some(&page) || !self.current_trail(drawn, window, cx) {
                        return;
                    }
                    target.page()
                }
            },
        };
        let more = matches!(drawn.slot, Slot::More(_));
        if let Some(page) = page {
            if !self.book().is_enabled(page) || self.settings.layout.is_hidden(page) {
                return;
            }
            if self.book().is_shown(page) {
                self.open_at(Some(page), OpenedBy::Click, window, cx);
            } else if !self.host.opens_beside(page, true, cx) {
                return;
            }
        }
        if more && !self.is_open() {
            self.close_more(restore, window, cx);
        }
    }

    pub fn plugin_stopped(&mut self, plugin: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.resize.plugin_stopped(plugin);
        if self.active_entry().is_some_and(|page| page.plugin == plugin) {
            self.cancel_mount_focus();
            self.outside.page_ended();
            self.cancel_page_waits();
        }
        for page in self.pages.iter().filter(|page| page.plugin == plugin) {
            self.holds.set(&page.key, false);
        }
        let told = self.desk.plugin_stopped(plugin, now(cx));
        self.hear(told, cx);
        self.reminders.stopped(plugin);
        self.lights.signals.stop(plugin);
        self.banner_notes.retain(|((owner, _), _)| owner != plugin);
        self.trail.retain(|entry| entry.plugin != plugin);
        self.closed.stopped(plugin);
        self.drop_alerts(plugin, cx);
        self.recheck_trail();
        self.drop_headers(plugin);
        self.drop_center(plugin, cx);
        self.drop_lines(plugin, cx);
        self.drop_hovers(plugin, cx);
        self.changed(window, cx);
    }

    pub fn set_quiet(&mut self, quiet: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.reminders.pause.invalidate_read();
        self.reminders.settings.paused = quiet;
        self.away.paused = quiet;
        self.look_where(cx);
        self.changed(window, cx);
    }

    pub fn set_wishes(&mut self, wishes: Wishes) {
        self.desk.set_wishes(wishes);
    }

    pub fn restore_plugin(&mut self, plugin: &str) {
        self.desk.restore(plugin);
    }

    pub fn jump(
        &mut self,
        plugin: &str,
        page: &str,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Refused> {
        if self.entry(page).is_none_or(|page| page.plugin != plugin) {
            return Err(Refused::NotItsPage);
        }
        let at = now(cx);
        self.desk.own_page(plugin, cause.clone(), at)?;
        if !self.is_open() {
            self.desk.pulled_out(plugin, cause, at);
        } else if self.collapse_rules().held
            && !matches!(cause.checked(|_| false, at), Cause::UserEvent { .. })
        {
            if self.host.opens_beside(page, false, cx) || self.active.as_deref() == Some(page) {
                return Ok(());
            }
            return Err(Refused::CurrentPageHeld);
        }
        self.open_at(Some(page), OpenedBy::Plugin, window, cx);
        Ok(())
    }

    pub fn pressed_inside(&mut self, plugin: &str, cx: &mut Context<Self>) {
        self.desk.pressed_inside(plugin, now(cx));
    }
}
