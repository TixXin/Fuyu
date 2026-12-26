mod aiming;
mod away;
mod banners;
mod beside;
mod dim;
mod events;
mod files;
mod gestures;
mod headers;
mod input;
mod layer;
mod lights;
mod lines;
mod look;
#[cfg(target_os = "macos")]
pub(crate) mod mac;
mod more;
mod notices;
mod peek;
mod reading;
mod said;

pub(crate) use aiming::Buttons;

use std::{cell::Cell, collections::VecDeque, rc::Rc};

use app_kit::{Motion, Theme};
use app_shell_core::{
    arbiter::desk::Desk,
    bar::{plan::Plan, room::max_expanded_width},
    motion::{
        preset::Direction,
        shape::{Frame, Morph, Shape},
    },
    open::{
        blank::Presses,
        collapse::{CollapseRules, Holds},
        focus::{Keyboard, Retry},
        linger::{Bounds, Linger},
        session::Session,
    },
    pages::{
        book::{Book, Page},
        layout::Sides,
        size::{PageSizes, PanelSize},
        swipe::Swipe,
    },
    place::{Edge, MonitorFollow},
    settings::IslandSettings,
};
use app_shell_native::{FrontApp, Fullscreen, Outline, Panel, Signals};
use gpui::{AnyWindowHandle, App, Context, ScrollHandle, SharedString, Task, Window};

use crate::{
    drag::Put,
    follow::Follow,
    host::{Deed, Host, Notice, PageEntry, TrailEntry},
    panel::Pulse,
    timing,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    Strip,
    Bar,
    Peek,
    Card,
    Panel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub width: f64,
    pub height: f64,
}

pub(crate) struct Seat {
    pub panel: Panel,
    pub signals: Signals,
}

pub struct Island {
    host: Rc<dyn Host>,
    settings: IslandSettings,
    room: Room,
    seat: Option<Seat>,
    window: Cell<Option<AnyWindowHandle>>,
    pages: Vec<PageEntry>,
    book: Vec<Page>,
    sides: Sides,
    trail: Vec<TrailEntry>,
    desk: Desk,
    reminders: notices::Reminders,
    lights: lights::Lights,
    notices: Vec<Notice>,
    banner_notes: VecDeque<((String, String), banners::BannerNote)>,
    leaving: Option<Notice>,
    session: Session,
    presses: Presses,
    swipe: Swipe,
    linger: Linger,
    spot: Option<(f64, f64)>,
    retry: Retry,
    holds: Holds,
    active: Option<SharedString>,
    last: Option<SharedString>,
    seen: Option<SharedString>,
    face: Face,
    big: Face,
    morph: Option<Morph>,
    plan: Plan,
    bare_width: f64,
    drawn: Option<Outline>,
    cut: Option<Outline>,
    pointer_was_in_window: bool,
    keyboard: Keyboard,
    pub(crate) fullscreen: Fullscreen,
    pub(crate) follow: Follow,
    pub(crate) put: Put,
    pub(crate) front_app: Option<FrontApp>,
    dwells_since: Option<f64>,
    wake: Option<Task<()>>,
    turned: bool,
    pulse: Option<Pulse>,
    away: away::Away,
    aiming: aiming::Aiming,
    listing: bool,
    follows_presses: bool,
    files: files::Files,
    gestures: gestures::Gestures,
    shown: reading::Shown,
    said: Option<said::Said>,
    headers: headers::Headers,
    lines: lines::Lines,
    dim: dim::Dim,
    layer: layer::Layer,
    #[cfg(target_os = "macos")]
    mac: mac::Mac,
    peek: peek::PeekState,
    pub(crate) scroll: ScrollHandle,
    #[cfg(test)]
    pub(crate) draws: std::cell::Cell<usize>,
}

pub(crate) fn now(cx: &App) -> f64 {
    let now = cx.background_executor().utc_now();
    let since = now
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    since.as_secs_f64() * 1000.0
}

impl Island {
    pub fn new(host: Rc<dyn Host>, settings: IslandSettings, desk: Desk, room: Room) -> Self {
        Self {
            host,
            settings: settings.cleaned(),
            room,
            seat: None,
            window: Cell::new(None),
            pages: Vec::new(),
            book: Vec::new(),
            sides: Sides::default(),
            trail: Vec::new(),
            desk,
            reminders: notices::Reminders::default(),
            lights: lights::Lights::default(),
            notices: Vec::new(),
            banner_notes: VecDeque::new(),
            leaving: None,
            session: Session::default(),
            presses: Presses::default(),
            swipe: Swipe::default(),
            linger: Linger::default(),
            spot: None,
            retry: Retry::default(),
            holds: Holds::default(),
            active: None,
            last: None,
            seen: None,
            face: Face::Bar,
            big: Face::Panel,
            morph: None,
            plan: Plan::default(),
            bare_width: 0.0,
            drawn: None,
            cut: None,
            pointer_was_in_window: false,
            keyboard: Keyboard::default(),
            fullscreen: Fullscreen::default(),
            follow: Follow::default(),
            put: Put::default(),
            front_app: None,
            dwells_since: None,
            wake: None,
            turned: false,
            pulse: None,
            away: away::Away::default(),
            aiming: aiming::Aiming::default(),
            listing: false,
            follows_presses: false,
            files: files::Files::default(),
            gestures: gestures::Gestures::default(),
            shown: reading::Shown::default(),
            said: None,
            headers: headers::Headers::default(),
            lines: lines::Lines::default(),
            dim: dim::Dim::default(),
            layer: layer::Layer::default(),
            #[cfg(target_os = "macos")]
            mac: mac::Mac::default(),
            peek: peek::PeekState::default(),
            scroll: ScrollHandle::new(),
            #[cfg(test)]
            draws: std::cell::Cell::new(0),
        }
    }

    pub fn remember_last_page(&mut self, page: Option<SharedString>) {
        self.last = page;
    }

    pub fn set_settings(&mut self, settings: IslandSettings, cx: &mut Context<Self>) {
        self.settings = settings.cleaned();
        self.watch_idle(now(cx));
        self.peek_sync(now(cx));
        self.report_hovers(cx);
        self.sit(cx);
        if let Some(handle) = self.window.get() {
            let island = cx.weak_entity();
            cx.defer(move |cx| {
                drop(handle.update(cx, |_, window, cx| {
                    drop(island.update(cx, |island, cx| island.schedule(window, cx)));
                }));
            });
        }
        cx.notify();
    }

    pub fn set_pages(&mut self, pages: Vec<PageEntry>, cx: &mut Context<Self>) {
        self.book = pages
            .iter()
            .map(|page| Page::new(page.key.to_string(), page.rank))
            .collect();
        self.pages = pages;
        self.quiet_button(cx);
        if self.session.is_open() && self.active_entry().is_none() {
            self.active = self.first_page();
        }
        self.report_page(cx);
        cx.notify();
    }

    pub fn beside_wings(&self) -> (Option<Edge>, Vec<String>) {
        let edge = self.position().and_then(|position| position.edge);
        (edge, self.never_fullscreen())
    }

    pub fn set_trail(&mut self, trail: Vec<TrailEntry>, cx: &mut Context<Self>) {
        self.trail = trail;
        self.quiet_button(cx);
        cx.notify();
    }

    pub fn face(&self) -> Face {
        self.face
    }

    pub fn is_open(&self) -> bool {
        self.session.is_open()
    }

    pub fn active_page(&self) -> Option<&SharedString> {
        self.active.as_ref()
    }

    pub fn desk(&self) -> &Desk {
        &self.desk
    }

    #[cfg(test)]
    pub fn draws(&self) -> usize {
        self.draws.get()
    }

    fn book(&self) -> Book<'_> {
        Book {
            pages: &self.book,
            layout: &self.settings.layout,
            sides: self.sides,
        }
    }

    pub fn set_sides(&mut self, sides: Sides, cx: &mut Context<Self>) {
        self.sides = sides;
        let active = self.active.as_deref();
        if active.is_some_and(|page| !self.book().order().contains(&page)) {
            self.active = self.first_page();
        }
        self.report_page(cx);
        cx.notify();
    }

    fn entry(&self, key: &str) -> Option<&PageEntry> {
        self.pages.iter().find(|page| page.key == key)
    }

    fn active_entry(&self) -> Option<&PageEntry> {
        self.entry(self.active.as_ref()?)
    }

    fn first_page(&self) -> Option<SharedString> {
        self.book()
            .order()
            .first()
            .map(|page| SharedString::from((*page).to_owned()))
    }

    fn collapse_rules(&self) -> CollapseRules<'_> {
        CollapseRules {
            mode: self.settings.collapse,
            by_page: &self.settings.collapse_by_page,
            page: self.active.as_deref(),
            held: self.holds.holds(self.active.as_deref()),
        }
    }

    pub(crate) fn tell(&self, deed: Deed, cx: &mut App) {
        self.host.told(deed, cx);
    }

    pub(crate) fn stop_showing(&mut self, cx: &mut Context<Self>) {
        self.set_hidden(true);
        self.report_page(cx);
        self.turn_lines(cx);
        self.report_keys(cx);
    }

    fn report_page(&mut self, cx: &mut App) {
        self.report_headers(cx);
        let showing = self
            .active
            .clone()
            .filter(|key| !self.is_hidden() && self.session.is_open() && self.entry(key).is_some());
        if showing == self.seen {
            return;
        }
        if let Some(key) = std::mem::replace(&mut self.seen, showing.clone()) {
            self.tell(Deed::PageSeen { key, seen: false }, cx);
        }
        if let Some(key) = showing {
            self.tell(Deed::PageSeen { key, seen: true }, cx);
        }
    }

    pub(crate) fn panel_size(&self) -> PanelSize {
        let shared_with = self.settings.same_size_everywhere.then(|| {
            self.book()
                .order()
                .first()
                .copied()
                .unwrap_or_default()
                .to_owned()
        });
        let sizes = PageSizes {
            panel: self.settings.panel,
            own: &self.settings.page_sizes,
            shared_with: shared_with.as_deref(),
        };
        let declared = self.active_entry().and_then(|page| page.height);
        let wanted = sizes.of(self.active.as_deref().unwrap_or_default(), declared);
        PanelSize {
            width: wanted
                .width
                .min(max_expanded_width(1.0, self.room.width))
                .min(self.room.width - 32.0),
            height: wanted.height.min(self.room.height - 32.0),
        }
    }

    fn wanted_face(&self) -> Face {
        if self.session.is_open() {
            Face::Panel
        } else if self.shows_card() || self.lists_more() || self.said.is_some() {
            Face::Card
        } else if self.is_tucked() {
            Face::Strip
        } else if self.shows_peek() {
            Face::Peek
        } else {
            Face::Bar
        }
    }

    fn aim(
        &mut self,
        card_height: Option<f64>,
        lengths: &Motion,
        reduced: bool,
        now: f64,
    ) -> Frame {
        let face = self.wanted_face();
        let radius = self.settings.corner_radius;
        let bar_height = self.bar_height();
        let (width, height) = self.bar_size();
        let bar = Shape {
            width,
            height,
            radius: match self.lines.notch() {
                Some(notch) => notch.bottom_radius(false),
                None => radius.min(bar_height / 2.0),
            },
        };
        let target = match face {
            Face::Strip => Frame::bare(self.strip(radius)),
            Face::Bar => Frame::collapsed(bar),
            Face::Peek => {
                let (peek_width, peek_height) = self.peek_size();
                Frame::peek(Shape {
                    width: peek_width,
                    height: peek_height,
                    radius,
                })
            }
            Face::Card => Frame::expanded(Shape {
                width: crate::banner::WIDTH.max(self.bare_width),
                height: card_height.unwrap_or(bar_height),
                radius,
            }),
            Face::Panel => {
                let panel = self.panel_size();
                Frame::expanded(Shape {
                    width: panel.width,
                    height: panel.height,
                    radius,
                })
            }
        };
        let mut motion = self.settings.motion;
        motion.reduced |= reduced;
        let slides = matches!(
            (self.face, face),
            (Face::Bar, Face::Strip) | (Face::Strip, Face::Bar)
        );
        let grows = self.lines.grew(self.row_height() > 0.0);
        let direction = match (self.face, face) {
            (Face::Bar, Face::Bar) if grows => Direction::Open,
            (Face::Bar, Face::Strip) => Direction::Open,
            (_, Face::Bar | Face::Strip)
            | (Face::Panel, Face::Card | Face::Peek)
            | (Face::Card, Face::Peek) => Direction::Close,
            _ => Direction::Open,
        };
        let settles = motion.reduced && (self.face, face) == (Face::Bar, Face::Bar);
        let timing = if settles {
            lines::at_once()
        } else if slides || (self.face == face && face == Face::Strip) {
            timing::slide(&motion, lengths)
        } else {
            timing::turn(&motion, lengths, direction)
        };
        let morph = self.morph.get_or_insert_with(|| Morph::still(target));
        let big = matches!(face, Face::Peek | Face::Card | Face::Panel);
        let full = matches!(face, Face::Card | Face::Panel);
        let shows_other = full && face != self.big && morph.at(now).expanded > 0.0;
        morph.turn(target, timing, direction, now);
        if shows_other {
            morph.swap_expanded(timing::turn(&motion, lengths, Direction::Open), now);
        }
        self.face = face;
        if big {
            self.big = face;
        }
        morph.at(now)
    }

    pub(crate) fn end_at_rest(&mut self) {
        if matches!(self.face, Face::Card | Face::Panel) {
            self.morph = None;
        }
    }

    fn moving(&self, now: f64, cx: &App) -> bool {
        #[cfg(target_os = "macos")]
        let mac_moves = self.mac_is_moving(cx);
        #[cfg(not(target_os = "macos"))]
        let mac_moves = {
            let _ = cx;
            false
        };
        mac_moves
            || self.lines.is_fading()
            || self.dim.is_fading()
            || self.morph.as_ref().is_some_and(|morph| !morph.done(now))
    }

    fn theme(cx: &App) -> Rc<Theme> {
        Theme::of(cx)
    }

    pub(crate) fn sit_in(&mut self, seat: Seat) {
        self.seat = Some(seat);
        self.follows_presses = false;
    }

    pub(crate) fn host(&self) -> &dyn Host {
        self.host.as_ref()
    }

    pub(crate) fn bar_size(&self) -> (f64, f64) {
        (self.plan.width, self.bar_height() + self.row_height())
    }

    pub(crate) fn settings(&self) -> &IslandSettings {
        &self.settings
    }

    pub(crate) fn follows(&self) -> MonitorFollow {
        self.settings.screen
    }

    pub(crate) fn seat(&self) -> Option<&Seat> {
        self.seat.as_ref()
    }

    pub(crate) fn set_room(&mut self, room: Room, cx: &mut Context<Self>) {
        self.room = room;
        self.cut = None;
        cx.notify();
    }

    pub(crate) fn covers(&self, (x, y): (f32, f32)) -> bool {
        self.drawn.is_some_and(|cut| {
            (cut.left..cut.left + cut.width).contains(&x)
                && (cut.top..cut.top + cut.height).contains(&y)
        })
    }

    pub fn hold_page(&mut self, page: &str, held: bool, cx: &mut Context<Self>) {
        if self.holds.set(page, held) {
            cx.notify();
        }
    }

    fn bounds(&self) -> Option<Bounds> {
        let drawn = self.drawn?;
        if self.lets_through() {
            return None;
        }
        let ((left, top), width, height) = if self.is_open() {
            let panel = self.panel_size();
            let size = (panel.width, panel.height);
            (self.put.spot_of(size), size.0, size.1)
        } else if self.shows_peek() {
            let size = self.peek_size();
            (self.put.spot_of(size), size.0, size.1)
        } else {
            (
                (f64::from(drawn.left), f64::from(drawn.top)),
                f64::from(drawn.width),
                f64::from(drawn.height.max(self.wakes_at())),
            )
        };
        Some(Bounds {
            left,
            top,
            right: left + width,
            bottom: top + height,
        })
    }

    fn pointer_is_inside(&mut self) -> bool {
        let open = self.is_open() || self.shows_peek() || self.away.tuck.is_peeking();
        let spot = self.spot;
        self.bounds()
            .is_some_and(|bounds| self.linger.inside(open, bounds, spot))
    }

    fn cut_window(&mut self, drawn: Outline) {
        self.drawn = Some(drawn);
        self.pointer_is_inside();
        let shown = Bounds {
            left: f64::from(drawn.left),
            top: f64::from(drawn.top),
            right: f64::from(drawn.left + drawn.width),
            bottom: f64::from(drawn.top + drawn.height.max(self.wakes_at())),
        };
        let kept = self.linger.held().unwrap_or(shown);
        let (left, top) = (shown.left.min(kept.left), shown.top.min(kept.top));
        let (right, bottom) = (shown.right.max(kept.right), shown.bottom.max(kept.bottom));
        let outline = Outline {
            left: left as f32,
            top: top as f32,
            width: (right - left) as f32,
            height: (bottom - top) as f32,
            ..drawn
        };
        if self.cut == Some(outline) && self.away.passed == self.lets_through() {
            return;
        }
        self.cut = Some(outline);
        let through = self.lets_through();
        if through != self.away.passed && !self.files.stands_aside() {
            self.pass_clicks(through);
        }
        if let Some(seat) = &self.seat {
            seat.panel.soon(move |panel| panel.outline(&[outline]));
        }
        self.away.passed = through;
    }

    fn schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dwell = self
            .dwells_since
            .map(|since| since + app_shell_core::open::focus::DWELL_MS);
        let now_ms = now(cx);
        let due = [
            self.session.due_at(),
            self.desk.due_at(),
            self.reminders.panel_due(),
            self.lights.due_at(),
            self.retry.due_at(),
            self.away.tuck.due_at(),
            self.away.idle.due_at(),
            self.dim.due_at(now(cx)),
            self.peek_due_at(now_ms),
            dwell,
        ]
        .into_iter()
        .flatten()
        .min_by(f64::total_cmp);
        self.wake = due.map(|due| {
            let wait = std::time::Duration::from_secs_f64((due - now_ms).max(0.0) / 1000.0);
            cx.spawn_in(window, async move |island, cx| {
                cx.background_executor().timer(wait).await;
                drop(island.update_in(cx, Self::tick));
            })
        });
    }
}
