use app_kit::DragOut;
use app_shell_core::{
    arbiter::{attention::Refused, banner::Room},
    motion::shape::Shape,
    open::{
        collapse::CollapseMode,
        scenes::{Busy, Filled, Front, Move, When, Yield, Yielding},
        session::OpenedBy,
        tuck::{Idle, RETRACT_MS, RULE_RETRACT_MS, Reach, Tuck, TuckMove, TuckedBy},
    },
    place::TUCKED_HOT_ZONE_HEIGHT,
};
use app_shell_native::{Fullscreen, SceneSample};
use gpui::{App, Context, SharedString, Window};

use super::{Face, Island, now};
use crate::host::Deed;

const SETTLING_LOOKS: u32 = if cfg!(windows) { 15 } else { 0 };

#[derive(Clone, Debug, Default)]
pub(super) struct Away {
    pub tuck: Tuck,
    pub idle: Idle,
    pub yielding: Yielding,
    giving: Yield,
    pub paused: bool,
    pub hidden: bool,
    pub redraw_hidden: bool,
    pub toast_serial: u64,
    pub pressing: bool,
    pub carrying: bool,
    pub passed: bool,
    calm: Option<Calm>,
    settling: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct Calm {
    face: Face,
    fullscreen: Fullscreen,
    yielding: Yielding,
    low_power: bool,
    hidden: bool,
    behind: bool,
    draws_card: bool,
    hovering: bool,
    cards: Vec<SharedString>,
    quiet: bool,
    room: Room,
    faded: bool,
    banner: Option<(String, String, u64)>,
    line: Option<SharedString>,
    retired: bool,
    trail: Vec<SharedString>,
    page: Option<SharedString>,
    windows: usize,
}

impl Away {
    pub fn is_away(&self) -> bool {
        self.tuck.is_tucked() || self.tuck.is_peeking()
    }
}

impl Island {
    pub fn tuck_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tuck_by(TuckedBy::User, Some(RETRACT_MS), window, cx);
        self.changed(window, cx);
    }

    pub fn bring_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.away.tuck.show();
        self.changed(window, cx);
    }

    pub fn is_tucked(&self) -> bool {
        self.away.tuck.is_tucked()
    }

    pub fn is_hidden(&self) -> bool {
        self.away.hidden
    }

    pub(crate) fn set_hidden(&mut self, hidden: bool) {
        if self.away.hidden == hidden {
            return;
        }
        self.away.hidden = hidden;
        self.away.redraw_hidden = hidden;
        self.said = None;
        self.morph = None;
        if hidden {
            self.live = Default::default();
            self.gestures = Default::default();
            if self.files.stands_aside() {
                self.stops_standing_aside();
            }
            self.files = Default::default();
            self.presses.reset();
            self.cancel_trail();
            self.cancel_line();
            self.peek.item_spots.borrow_mut().input.mouse = false;
            self.close_peek(false);
            self.listing = false;
            self.away.pressing = false;
            self.away.carrying = false;
            self.spot = None;
            self.linger.reset();
            self.pointer_was_in_window = false;
            self.dwells_since = None;
            self.session.stand_down();
        }
    }

    pub fn watches_front(&self) -> bool {
        self.settings.scenes.watches_front()
    }

    pub(crate) fn never_fullscreen(&self) -> Vec<String> {
        let apps = self.settings.scenes.never_fullscreen.iter();
        apps.map(|app| app.process.clone()).collect()
    }

    pub fn look_around(
        &mut self,
        front: Option<&Front>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entered = self.update_scene(front, None);
        self.finish_look(entered, window, cx);
    }

    pub(crate) fn look_around_with(
        &mut self,
        sample: SceneSample,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entered = self.update_sample(sample);
        self.finish_look(entered, window, cx);
    }

    fn finish_look(&mut self, entered: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.look_where(cx);
        if entered && self.session.close() {
            self.closed(window, cx);
        }
        self.catch_up(window, cx);
        let calm = self.calm(cx);
        let same = calm.is_some() && calm == self.away.calm;
        self.away.settling = if same { self.away.settling.saturating_sub(1) } else { SETTLING_LOOKS + 1 };
        if self.away.settling > 0 {
            cx.notify();
        }
        self.away.calm = calm;
    }

    fn calm(&self, cx: &App) -> Option<Calm> {
        let face = self.wanted_face();
        let still = matches!(face, Face::Bar | Face::Strip | Face::Peek | Face::Panel) && self.face == face
            && !self.put.waits_for_a_draw()
            && self.lights.due_at().is_none() && !self.moving(now(cx), cx);
        still.then(|| {
            let (line, retired) = self.lines.showing();
            Calm {
                face,
                fullscreen: self.fullscreen,
                yielding: self.away.yielding,
                low_power: self.low_power,
                hidden: self.away.hidden,
                behind: self.is_behind(),
                draws_card: self.draws_a_card(),
                hovering: self.session.is_hovering(),
                cards: self.peek.seen.clone(),
                quiet: self.desk.is_quiet(),
                room: self.desk.room(),
                faded: self.is_long_quiet(now(cx)),
                banner: self.desk.banners().shown().map(|banner| (banner.plugin.clone(), banner.id.clone(), banner.revision)),
                line: line.cloned(),
                retired,
                trail: self.trail.iter().map(|entry| entry.key.clone()).collect(),
                page: self.seen.clone(),
                windows: cx.windows().len(),
            }
        })
    }

    pub(crate) fn scene_on_show(
        &mut self,
        sample: SceneSample,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entered = self.update_sample(sample);
        let asked = matches!(self.session.opened_by(), Some(OpenedBy::Click | OpenedBy::Shortcut));
        if self.is_open() && (asked || self.keyboard.holds()) {
            if self.away.yielding.tuck {
                let _ = self.next_yield();
            }
        } else if entered && self.session.close() {
            self.closed(window, cx);
        }
    }

    fn update_sample(&mut self, sample: SceneSample) -> bool {
        self.fullscreen = sample.fullscreen;
        self.front_app = sample.front;
        let front = self.front_app.as_ref().map(|app| Front {
            process: app.process.clone(),
            here: app.here,
            maximized: app.maximized,
            browser: app.browser,
        });
        self.update_scene(front.as_ref(), sample.front_full)
    }

    fn update_scene(&mut self, front: Option<&Front>, front_full: Option<bool>) -> bool {
        let filled = Filled {
            somewhere: self.fullscreen.somewhere,
            here: self.fullscreen.here,
        };
        let scenes = &self.settings.scenes;
        let mut seen = match front_full {
            Some(full) => scenes.yielding_on_front(filled, front, full, Busy::default()),
            None => scenes.yielding(filled, front, Busy::default()),
        };
        let before = std::mem::take(&mut self.away.yielding);
        seen.lets_through |= seen.quiet && before.lets_through;
        if before != seen {
            log::info!(target: "app_island_visibility", "full={} tuck={} quiet={} pass={}", filled.here, seen.tuck, seen.quiet, seen.lets_through);
        }
        self.away.yielding = seen;
        seen.lets_through && !before.lets_through
    }

    pub fn stay_out(
        &mut self,
        plugin: &str,
        asked_ms: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<f64, Refused> {
        let until = self.desk.stay(plugin, asked_ms, now(cx));
        self.changed(window, cx);
        until
    }

    pub fn let_go(&mut self, plugin: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.desk.let_go(plugin, now(cx));
        self.changed(window, cx);
    }

    pub fn set_busy(
        &mut self,
        plugin: &str,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.desk.set_busy(plugin, on);
        self.changed(window, cx);
    }

    fn where_it_is(&self) -> Room {
        if self.away.hidden {
            Room::Gone
        } else if !self.is_open() && self.fullscreen.here && self.away.yielding.tuck {
            Room::Covered
        } else {
            Room::Open
        }
    }

    pub(super) fn look_where(&mut self, cx: &mut Context<Self>) {
        self.sync_quiet_button(cx);
        let (at, room) = (now(cx), self.where_it_is());
        let quiet = self.away.paused || self.away.yielding.quiet;
        let mut told = Vec::new();
        if quiet && !self.desk.is_quiet() {
            told.extend(self.desk.set_quiet(true, at));
        }
        if room != self.desk.room() {
            told.extend(self.desk.set_room(room, at));
        }
        if !quiet && self.desk.is_quiet() {
            told.extend(self.desk.set_quiet(false, at));
        }
        self.hear(told, cx);
    }

    pub(super) fn send_toasts(&mut self, cx: &mut Context<Self>) {
        for errand in self.desk.errands(now(cx)) {
            self.tell(Deed::Toast(errand), cx);
        }
    }

    pub(super) fn tuck_by(
        &mut self,
        by: TuckedBy,
        back_after: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.session.close() {
            self.closed(window, cx);
        }
        log::info!(target: "app_island_visibility", "tuck {by:?}");
        self.live = Default::default();
        self.away.tuck.tuck(by, back_after);
    }

    pub(super) fn reach(&self) -> Reach {
        self.settings
            .tuck
            .reach(self.settings.open_delay_ms, self.away.yielding.quiet)
    }

    pub(super) fn tuck_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        let busy = self.away.pressing
            || self.keyboard.holds()
            || (self.locked && self.is_open())
            || self.said.is_some()
            || self.desk.banners().shown().is_some();
        let step = self.away.tuck.tick(self.reach(), busy, at);
        if step == Some(TuckMove::Open) {
            if !self.locked_shut() && self.session.open(OpenedBy::Hover) {
                self.presses.hover_opened(at);
                self.opened(None, window, cx);
            }
            self.away.tuck.opened_by_hover();
        }
        if self.away.idle.tick(false, at) {
            let back_after = self.settings.tuck.back_after_idle();
            self.tuck_by(TuckedBy::Idle, back_after, window, cx);
            self.desk.idle_tucked(at);
        }
    }

    fn next_yield(&mut self) -> Option<Move> {
        let (open, tucked) = (self.is_open(), self.is_tucked());
        let (tuck, by) = (self.away.yielding.tuck, self.away.tuck.by());
        self.away.giving.next(tuck, open, tucked, by)
    }

    pub(super) fn give_way(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.next_yield() {
            Some(Move::Tuck) => self.tuck_by(TuckedBy::Rule, Some(RULE_RETRACT_MS), window, cx),
            Some(Move::Show) => {
                self.away.tuck.show();
            }
            None => {}
        }
        self.watch_idle(now(cx));
    }

    pub(super) fn watch_idle(&mut self, at: f64) {
        let scenes = &self.settings.scenes;
        let after = (scenes.when() == When::Idle).then_some(self.settings.tuck.idle_seconds * 1e3);
        self.desk.set_idle_tuck(after);
        let rules = self.collapse_rules();
        let kept_open = self.is_open() && (rules.held || rules.mode() == CollapseMode::Manual);
        let held_by_plugin = self
            .settings
            .tuck
            .waits_for(self.desk.is_busy() || self.desk.stays_out(at));
        let stays = self.is_tucked()
            || kept_open
            || self.away.pressing
            || self.desk.banners().shown().is_some()
            || held_by_plugin;
        let view = if self.is_open() {
            self.active.clone().unwrap_or_default()
        } else {
            "".into()
        };
        self.away.idle.watch(after.filter(|_| !stays), &view, at);
    }

    pub(super) fn pressing(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.away.pressing = on;
        self.away.idle.touched(now(cx));
        if on {
            self.session.stand_down();
        } else {
            if !DragOut::is_on(cx) {
                self.put_out(window, cx);
                if self.is_open() {
                    self.pointer_moved(self.spot, window, cx);
                }
            }
            self.pressed_panel(window, cx);
            self.changed(window, cx);
        }
    }

    pub(super) fn touched(&mut self, cx: &mut Context<Self>) {
        self.away.idle.touched(now(cx));
    }

    pub(super) fn lets_through(&self) -> bool {
        self.face == Face::Strip && self.away.yielding.lets_through
    }

    pub(super) fn wakes_at(&self) -> f32 {
        if self.face == Face::Strip && !self.away.yielding.leaves_no_strip {
            TUCKED_HOT_ZONE_HEIGHT as f32
        } else {
            0.0
        }
    }

    pub(super) fn strip(&self, radii: [f64; 4]) -> Shape {
        let tuck = &self.settings.tuck;
        let (width, height, radii) = match self.lines.notch() {
            _ if self.put.stage().side().is_some() => (
                app_shell_core::place::SIDE_HANDLE_WIDTH,
                app_shell_core::place::SIDE_HANDLE_HEIGHT,
                [app_shell_core::place::SIDE_HANDLE_RADIUS; 4],
            ),
            Some(notch) if notch.simulated => (notch.width.max(self.plan.width), 6.0, [notch.bottom_radius(true); 4]),
            Some(notch) => {
                let (width, height) = notch.tucked_size();
                (width, height, [notch.bottom_radius(true); 4])
            }
            None => (
                tuck.strip_width(self.bare_width),
                tuck.strip_height(),
                radii,
            ),
        };
        let gone = self.away.yielding.leaves_no_strip;
        Shape {
            width,
            height: if gone { 0.0 } else { height },
            radii,
        }
    }

    pub(super) fn shows_card(&self) -> bool {
        self.desk.banners().shown().is_some_and(|banner| {
            !self.flashing() && !self.previews(banner) && !self.flips(banner) && !self.sends_jelly(banner) && (!self.is_tucked() || banner.stays() || self.settings.tuck.shows_messages)
        })
    }

    pub(super) fn panel_in_sight(&self) -> bool {
        self.is_open() && !self.is_hidden() && !self.is_behind() && !self.fullscreen.here
    }

    pub(super) fn draws_a_card(&self) -> bool {
        if self.is_open() { !self.page_says_it() } else { self.shows_card() }
    }

    fn page_says_it(&self) -> bool {
        if !self.panel_in_sight() {
            return false;
        }
        let banners = self.desk.banners();
        let Some(banner) = banners.shown().filter(|banner| {
            !banner.sealed
                && !banner.stays()
                && !super::banners::waits_for_answer(banner)
                && banners.more() == 0
        }) else {
            return false;
        };
        let head = self
            .notices
            .iter()
            .find(|notice| {
                notice.banner.is(&banner.plugin, &banner.id)
                    && notice.banner.revision == banner.revision
            })
            .and_then(|notice| notice.head.as_ref());
        head.is_some_and(|head| {
            self.active_entry().is_some_and(|page| {
                page.plugin == *head
                    && page.standing == crate::Standing::Ready
                    && self.seen.as_ref() == Some(&page.key)
                    && self.host.page_has_body(page)
            })
        })
    }
}
