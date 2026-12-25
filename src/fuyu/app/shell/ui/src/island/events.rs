use app_kit::DragOut;
use app_shell_core::{
    arbiter::{
        attention::{Cause, Refused},
        banner::{Closed, Told},
        desk::{Reply, Wishes},
    },
    open::{
        blank::BlankClick,
        collapse::Leaving,
        focus::{DWELL_MS, FocusMove, Pointer},
        session::{Change, HoverRules, OpenedBy},
    },
    pages::start::{Opening, active_page},
};
use app_shell_native::Reason;
use futures::channel::oneshot;
use gpui::{Context, MouseDownEvent, Pixels, Point, ScrollHandle, SharedString, Window, px};

use super::{Face, Island, now};
use crate::{
    drag::is_beyond,
    host::{Deed, Notice},
    panel::Pulse,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    First(Reason),
    Again,
}

impl Island {
    pub(super) fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        if self.is_aiming(at) {
            self.session.put_off(self.looks_again_at(at));
            return self.schedule(window, cx);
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
        self.look_where(cx);
        self.send_toasts(cx);
        self.give_way(window, cx);
        self.note_tuck(cx);
        self.follow_presses();
        self.turn_lines(cx);
        self.watch_quiet(now(cx));
        self.report_page(cx);
        self.report_keys(cx);
        self.schedule(window, cx);
        cx.notify();
    }

    fn follow_presses(&mut self) {
        let passes = self.desk.banners().shown().is_some_and(|one| !one.stays());
        let wanted = self.is_open() || self.lists_more() || passes;
        if wanted != self.follows_presses
            && let Some(seat) = &self.seat
        {
            seat.signals.follow_presses(wanted);
            self.follows_presses = wanted;
        }
    }

    fn live_page(&self) -> Option<SharedString> {
        let line = self.line_page();
        let plan = &self.plan;
        let bar = [&plan.center, &plan.left, &plan.right, &plan.more];
        let shown = bar.into_iter().flatten();
        let mut live: Vec<_> = shown.filter_map(|at| self.trail.get(*at)).collect();
        live.sort_by_key(|entry| std::cmp::Reverse(self.desk.lane(&entry.plugin, entry.lane)));
        let live = live.into_iter().map(|entry| entry.page.as_deref());
        let page = active_page(&self.book(), [line.as_deref()], live, []);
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
        if by != OpenedBy::Hover {
            self.away.tuck.show();
        }
        if self.session.open(by) {
            self.opened(page, window, cx);
        } else if let Some(page) = page {
            self.go(page, window, cx);
        }
        if by != OpenedBy::Hover && by != OpenedBy::Plugin {
            self.move_keyboard(Reason::Asked, window, cx);
        }
        self.changed(window, cx);
    }

    pub fn open_page_of(&mut self, plugin: &str, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.book();
        let mut pages = order.order().into_iter().filter_map(|key| self.entry(key));
        let page = pages.find(|page| page.plugin == plugin);
        let page = page.map(|page| page.key.clone());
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

    pub(super) fn opened(&mut self, page: Option<&str>, _: &mut Window, cx: &mut Context<Self>) {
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
        let live = self.live_page();
        let book = self.book();
        let first = book.order().first().copied();
        let chosen = Opening {
            start: self.settings.start,
            home: first,
            fixed: self.settings.fixed_page.as_deref(),
            active: live.as_deref(),
            urgent: page.or(urgent.as_deref()),
            last: self.last.as_deref(),
        }
        .page(&book)
        .map(|page| SharedString::from(page.to_owned()));
        self.active = chosen.filter(|key| self.entry(key).is_some());
        self.lines.looked(now(cx));
        self.turned = false;
        self.pulse = None;
        self.scroll = ScrollHandle::new();
        self.listing = false;
        self.remember(cx);
    }

    pub(super) fn closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.presses.reset();
        self.away.tuck.closed(now(cx));
        self.desk.folded(now(cx));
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

    pub(crate) fn watch_carrying(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_global_in::<DragOut>(window, |island, window, cx| {
            if !DragOut::is_on(cx) {
                island.away.pressing = false;
                island.put_out(window, cx);
            }
        })
        .detach();
    }

    pub(super) fn pointer_seen(
        &mut self,
        spot: Option<(f64, f64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        if self.put.is_dragging() {
            return;
        }
        if self.away.pressing && self.is_open() && spot.is_some() {
            self.spot = spot;
            return;
        }
        let moved = spot.is_some() && spot != self.spot;
        self.spot = spot;
        let held = self.linger.held();
        let inside = self.pointer_is_inside();
        if held != self.linger.held() {
            cx.notify();
        }
        let at = now(cx);
        if let Some(spot) = spot.filter(|_| moved && self.face == Face::Bar) {
            self.aimed(spot, at);
        }
        self.pointer(inside, window, cx);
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

    fn pointer(&mut self, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        if inside == self.session.is_hovering() {
            return;
        }
        let at = now(cx);
        #[cfg(target_os = "macos")]
        self.look_haptic(inside, at);
        let leaving = Leaving {
            opened_by_hover: self.session.opened_by() == Some(OpenedBy::Hover),
            focused: self.keyboard.holds(),
            quiet: self.away.yielding.quiet,
            overlay_open: false,
        };
        let closes = self.collapse_rules().on_leave(leaving);
        let quiet = self.away.yielding.quiet;
        let waits = self.desk.banners().shown().is_some()
            || self.said.is_some()
            || self.lists_more()
            || self.line_only_acts()
            || self.away.is_away()
            || self.put.was_dragged()
            || quiet;
        let rules = HoverRules {
            open_delay_ms: self.opens_after(),
            ..self.settings.hover_rules(waits, closes)
        };
        self.entered(inside, at);
        self.listing &= inside;
        self.away.tuck.hover(inside, self.reach(), at);
        self.session.hover(inside, rules, at);
        self.desk.hover_banner(inside, at);
        let dwells = inside && !quiet && self.settings.hover_takes_keyboard;
        self.dwells_since = dwells.then_some(at);
        if !inside {
            self.move_keyboard(Reason::Hover, window, cx);
        }
        self.tick(window, cx);
    }

    fn move_keyboard(&mut self, why: Reason, window: &mut Window, cx: &mut Context<Self>) {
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
        seat.panel.soon(move |panel| {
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

    pub fn pressed_outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            if self.collapse_rules().on_blur() {
                self.fold(window, cx);
            }
            return;
        }
        self.listing = false;
        let told = self.desk.looked_away(now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub(super) fn pressed_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.defer_in(window, |island, window, cx| {
            if island.is_open() {
                island.move_keyboard(Reason::Asked, window, cx);
            }
        });
    }

    pub(crate) fn bar_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.unfold(OpenedBy::Click, window, cx);
    }

    pub(crate) fn header_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.presses.pressed(true, false, now(cx));
        self.hand_down(event, window, cx);
    }

    pub(crate) fn header_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.put.was_dragged() {
            return;
        }
        let click = self.presses.blank_click(true, || false);
        if click == BlankClick::Collapses && self.collapse_rules().on_blank_click() {
            self.fold(window, cx);
        }
    }

    pub(crate) fn trail_pressed(
        &mut self,
        key: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.put.was_dragged() {
            return;
        }
        let page = self
            .trail
            .iter()
            .find(|entry| entry.key == *key)
            .and_then(|entry| entry.page.clone());
        self.tell(Deed::TrailPressed { key: key.clone() }, cx);
        if let Some(page) = page {
            self.open_at(Some(&page), OpenedBy::Click, window, cx);
        }
    }

    pub fn notify_user(
        &mut self,
        notice: Notice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let cleaned = Notice {
            banner: notice.banner.cleaned(),
            ..notice
        };
        let banner = cleaned.banner.clone();
        let place = self
            .notices
            .iter()
            .position(|notice| notice.banner.is(&banner.plugin, &banner.id));
        match place {
            Some(at) => self.notices[at] = cleaned,
            None => self.notices.push(cleaned),
        }
        let (reply, told) = self.desk.banner(banner.clone(), now(cx));
        if matches!(reply, Reply::Refused(_) | Reply::Nowhere) && place.is_none() {
            self.notices.pop();
        }
        self.hear(told, cx);
        self.changed(window, cx);
        reply
    }

    pub fn withdraw(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let told = self.desk.withdraw(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub(crate) fn dismiss(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.said_is(plugin, id) {
            return self.unsay(window, cx);
        }
        let told = self.desk.dismiss(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub(crate) fn answer(
        &mut self,
        plugin: &str,
        id: &str,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let deed = Deed::BannerPressed {
            plugin: plugin.to_owned(),
            id: id.to_owned(),
            action: action.to_owned(),
        };
        self.tell(deed, cx);
        let told = self.desk.act(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub fn toast_pressed(
        &mut self,
        plugin: &str,
        id: &str,
        action: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let banners = self.desk.banners();
        let Some(banner) = banners.banner(plugin, id).filter(|one| one.travels()) else {
            return;
        };
        let Some(action) = action else {
            let answered_here = banner.buttons.iter().any(|button| !button.travels());
            let deed = Deed::ToastOpened {
                plugin: plugin.to_owned(),
                id: id.to_owned(),
            };
            self.tell(deed, cx);
            if answered_here {
                return self.bring_up(plugin, id, window, cx);
            }
            let told = self.desk.act(plugin, id, now(cx));
            self.hear(told, cx);
            return self.changed(window, cx);
        };
        let mut buttons = banner.buttons.iter();
        if buttons.any(|button| button.action == action && button.travels()) {
            self.answer(plugin, id, action, window, cx);
        }
    }

    pub fn bring_up(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let told = self.desk.asked_for(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub fn more_pressed(&mut self) {
        self.desk.more_used_up();
    }

    pub fn toast_shown(&mut self, plugin: &str, id: &str) {
        self.desk.toast_shown(plugin, id);
    }

    pub fn toast_never_shown(
        &mut self,
        plugin: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.desk.toast_never_shown(plugin, id);
        self.changed(window, cx);
    }

    pub fn toast_refused(&mut self, plugin: &str, id: &str) {
        self.desk.toast_refused(plugin, id);
    }

    pub fn plugin_stopped(&mut self, plugin: &str, window: &mut Window, cx: &mut Context<Self>) {
        let told = self.desk.plugin_stopped(plugin, now(cx));
        self.hear(told, cx);
        self.trail.retain(|entry| entry.plugin != plugin);
        self.drop_headers(plugin);
        self.drop_lines(plugin, cx);
        self.changed(window, cx);
    }

    pub fn set_quiet(&mut self, quiet: bool, window: &mut Window, cx: &mut Context<Self>) {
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
        self.desk.own_page(plugin, cause.clone(), now(cx))?;
        if !self.is_open() {
            self.desk.pulled_out(plugin, cause, now(cx));
        }
        self.open_at(Some(page), OpenedBy::Plugin, window, cx);
        Ok(())
    }

    pub fn pressed_inside(&mut self, plugin: &str, cx: &mut Context<Self>) {
        self.desk.pressed_inside(plugin, now(cx));
    }

    pub(super) fn hear(&mut self, told: Vec<Told>, cx: &mut Context<Self>) {
        for one in told {
            let deed = match one {
                Told::Shown(banner) => {
                    if self.draws_a_card() {
                        self.leaving = None;
                    }
                    self.listing = false;
                    Deed::BannerShown {
                        plugin: banner.plugin,
                        id: banner.id,
                    }
                }
                Told::Closed(banner, why) => {
                    let at = self
                        .notices
                        .iter()
                        .position(|notice| notice.banner.is(&banner.plugin, &banner.id));
                    let gone = at.map(|at| self.notices.remove(at));
                    if self.shown.is_card(&banner.plugin, &banner.id) {
                        self.leaving = gone;
                    }
                    why_closed(banner.plugin, banner.id, why)
                }
            };
            self.tell(deed, cx);
        }
    }
}

fn why_closed(plugin: String, id: String, why: Closed) -> Deed {
    Deed::BannerClosed { plugin, id, why }
}
