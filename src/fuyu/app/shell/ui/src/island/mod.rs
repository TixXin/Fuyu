mod aiming;
mod answer_flow;
mod away;
mod banners;
mod beside;
mod center;
mod column;
mod dim;
mod events;
mod face;
pub use face::{Face, Room};
mod files;
mod gestures;
mod guides;
mod headers;
mod home_motion;
mod input;
mod layer;
mod lights;
mod lines;
mod live;
mod lock;
mod look;
#[cfg(target_os = "macos")]
pub(crate) mod mac;
mod more;
mod mount_focus;
mod notices;
mod nearby;
mod pace;
mod page_return;
mod peek;
mod paging;
mod picture;
pub use picture::{Backing, PictureSize, PictureSpots, material_picture, wear_size};
mod reading;
mod resize;
mod said;
pub(crate) mod trail;
mod update;
pub use update::UpdateCue;
mod wake;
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
        session::{Session, Visit},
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

pub(crate) struct Seat {
    pub panel: Panel,
    pub signals: Option<Rc<Signals>>,
}

pub struct Island {
    host: Rc<dyn Host>,
    settings: IslandSettings,
    home_motion: Option<home_motion::Binding>,
    room: Room,
    picture: Option<picture::Picture>,
    seat: Option<Seat>,
    window: Cell<Option<AnyWindowHandle>>,
    pub(crate) relay: Option<AnyWindowHandle>,
    carrying: Option<gpui::Subscription>,
    visit: Visit,
    declared: Vec<PageEntry>,
    pages: Vec<PageEntry>,
    book: Vec<Page>,
    sides: Sides,
    trail: Vec<TrailEntry>,
    trail_bindings: Option<trail::Bindings>,
    desk: Desk,
    reminders: notices::Reminders,
    sent: answer_flow::Sent,
    lights: lights::Lights,
    notices: Vec<Notice>,
    banner_notes: VecDeque<((String, String), banners::BannerNote)>,
    leaving: Option<Notice>,
    session: Session,
    presses: Presses,
    header_press: Option<events::HeaderPress>,
    popups: app_kit::PopupStack,
    repaint: Option<Task<()>>,
    needs_repaint: bool,
    swipe: Swipe,
    paging: paging::Paging,
    resize: resize::Resize,
    linger: Linger,
    spot: Option<(f64, f64)>,
    retry: Retry,
    holds: Holds,
    locked: bool,
    update_cue: Option<UpdateCue>,
    active: Option<SharedString>,
    last: Option<SharedString>,
    seen: Option<SharedString>,
    face: Face,
    big: Face,
    morph: Option<Morph>,
    pace: pace::Pace,
    plan: Plan,
    column_height: f64,
    bare_width: f64,
    drawn: Option<Outline>,
    cut: Option<Outline>,
    cut_around: Option<Outline>,
    pointer_was_in_window: bool,
    keyboard: Keyboard,
    mount_focus: mount_focus::MountFocus,
    pub(crate) fullscreen: Fullscreen,
    pub(crate) low_power: bool,
    pub(crate) follow: Follow,
    pub(crate) put: Put,
    pub(crate) front_app: Option<FrontApp>,
    dwells_since: Option<f64>,
    wake: Option<Task<()>>,
    turned: bool,
    pulse: Option<Pulse>,
    nearby: nearby::Nearby,
    away: away::Away,
    aiming: aiming::Aiming,
    listing: bool,
    outside: events::OutsidePresses,
    files: files::Files,
    gestures: gestures::Gestures,
    shown: reading::Shown,
    said: Option<said::Said>,
    headers: headers::Headers,
    center: center::Center,
    lines: lines::Lines,
    live: live::Live,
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
    cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64() * 1000.0
}

impl crate::window::IslandRoute {
    pub fn update<R>(
        &self,
        cx: &mut gpui::AsyncApp,
        update: impl FnOnce(&mut Island, &mut Window, &mut Context<Island>) -> R,
    ) -> gpui::Result<R> {
        self.handle().update(cx, update)
    }
}

impl Island {
    pub fn new(host: Rc<dyn Host>, settings: IslandSettings, desk: Desk, room: Room) -> Self {
        Self {
            host,
            settings: settings.cleaned(),
            home_motion: None,
            room,
            picture: None,
            seat: None,
            window: Cell::new(None),
            relay: None,
            carrying: None,
            visit: Visit::Off,
            declared: Vec::new(),
            pages: Vec::new(),
            book: Vec::new(),
            sides: Sides::default(),
            trail: Vec::new(),
            trail_bindings: None,
            desk,
            reminders: notices::Reminders::default(),
            sent: Default::default(),
            lights: lights::Lights::default(),
            notices: Vec::new(),
            banner_notes: VecDeque::new(),
            leaving: None,
            session: Session::default(),
            presses: Presses::default(),
            header_press: None,
            popups: Default::default(),
            repaint: None,
            needs_repaint: false,
            swipe: Swipe::default(),
            paging: Default::default(),
            resize: Default::default(),
            linger: Linger::default(),
            spot: None,
            retry: Retry::default(),
            holds: Holds::default(),
            locked: false,
            update_cue: None,
            active: None,
            last: None,
            seen: None,
            face: Face::Bar,
            big: Face::Panel,
            morph: None,
            pace: Default::default(),
            plan: Plan::default(),
            column_height: 0.0,
            bare_width: 0.0,
            drawn: None,
            cut: None,
            cut_around: None,
            pointer_was_in_window: false,
            keyboard: Keyboard::default(),
            mount_focus: Default::default(),
            fullscreen: Fullscreen::default(),
            low_power: false,
            follow: Follow::default(),
            put: Put::default(),
            front_app: None,
            dwells_since: None,
            wake: None,
            turned: false,
            pulse: None,
            nearby: nearby::Nearby::default(),
            away: away::Away::default(),
            aiming: aiming::Aiming::default(),
            listing: false,
            outside: Default::default(),
            files: files::Files::default(),
            gestures: gestures::Gestures::default(),
            shown: reading::Shown::default(),
            said: None,
            headers: headers::Headers::default(),
            center: center::Center::default(),
            lines: lines::Lines::default(),
            live: live::Live::default(),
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
        let home = settings.form != self.settings.form
            || settings.margin_y != self.settings.margin_y
            || settings.menu_bar_placement != self.settings.menu_bar_placement;
        if self.settings.wishes != settings.wishes {
            self.set_wishes(settings.wishes.clone());
        }
        self.settings = settings.cleaned();
        self.sync_home_motion(cx);
        self.reset_page_layout(now(cx));
        self.label_pages();
        if self.is_open() && self.active.as_deref().is_none_or(|key| !self.book().is_shown(key)) {
            self.active = self.first_page();
        }
        self.check_size_menu();
        self.peek_sync(now(cx));
        self.report_hovers(cx);
        if home {
            self.send_home(cx);
        } else {
            self.sit(cx);
        }
        self.report_page(cx);
        self.refresh_waits(cx);
        cx.notify();
    }

    fn refresh_waits(&mut self, cx: &mut Context<Self>) {
        self.watch_idle(now(cx));
        if let Some(handle) = self.window.get() {
            let island = cx.weak_entity();
            cx.defer(move |cx| {
                drop(handle.update(cx, |_, window, cx| {
                    drop(island.update(cx, |island, cx| island.schedule(window, cx)));
                }));
            });
        }
    }

    fn label_pages(&mut self) {
        self.pages.clone_from(&self.declared);
        let layout = &self.settings.layout;
        for page in &mut self.pages {
            if let Some(name) = layout.name(&page.key) {
                page.title = name.to_owned().into();
            }
            if let Some(icon) = layout.icon(&page.key).filter(|icon| app_kit::has_icon(icon)) {
                page.icon = app_kit::icon::IconSource::Name(icon.to_owned().into());
            }
        }
    }

    pub fn set_pages(&mut self, pages: Vec<PageEntry>, cx: &mut Context<Self>) {
        self.live.borrow_mut().retain_pages(&self.pages, &pages);
        self.holds.retain(|key| pages.iter().any(|page| page.key == key));
        self.book = pages
            .iter()
            .map(|page| Page::new(page.key.to_string(), page.rank))
            .collect();
        self.reset_page_layout(now(cx));
        self.declared = pages;
        self.label_pages();
        self.quiet_button(cx);
        if self.session.is_open() && self.active_entry().is_none() {
            self.active = self.first_page();
            self.refresh_waits(cx);
        }
        self.check_size_menu();
        self.report_page(cx);
        cx.notify();
    }

    pub fn beside_wings(&self) -> (Option<Edge>, Vec<String>) {
        let edge = self.put.stage().attached_edge.filter(|_| !self.is_hidden());
        (edge, self.never_fullscreen())
    }

    pub fn face(&self) -> Face {
        self.face
    }

    pub fn poll_interval(&self) -> std::time::Duration {
        let active = self.is_open() || self.session.is_hovering() || self.shows_card() || self.fullscreen.here;
        self.power().interval(active)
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
        if self.sides == sides {
            return;
        }
        let previous = std::mem::replace(&mut self.sides, sides);
        if self.is_open() {
            self.refresh_side_pages(previous, cx);
        }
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
            held: self.locked || self.holds.holds(self.active.as_deref()),
        }
    }

    pub(crate) fn tell(&self, deed: Deed, cx: &mut App) {
        self.host.told(deed, cx);
    }

    pub(crate) fn stop_showing(&mut self, cx: &mut Context<Self>) {
        self.leave_pause();
        self.set_hidden(true);
        self.report_page(cx);
        self.turn_lines(cx);
        self.report_keys(cx);
    }

    fn report_page(&mut self, cx: &mut App) {
        self.check_mount_focus();
        self.report_headers(cx);
        let showing = self.showing_page().map(|page| page.key.clone());
        if self.is_hidden() || showing != self.seen {
            self.cancel_page_waits();
        }
        let previous = std::mem::replace(&mut self.seen, showing);
        self.follow_presses();
        if self.seen == previous {
            return;
        }
        if let Some(key) = previous {
            self.tell(Deed::PageSeen { key, seen: false }, cx);
        }
        if let Some(key) = self.seen.clone() {
            self.tell(Deed::PageSeen { key, seen: true }, cx);
        }
    }

    fn panel_scale(&self) -> f64 {
        self.settings.expanded_scale * f64::from(self.picture_share())
    }

    fn panel_wanted(&self) -> PanelSize {
        let shared_with = self.settings.same_size_everywhere.then(|| self.size_key());
        let sizes = PageSizes {
            panel: self.settings.panel,
            own: &self.settings.page_sizes,
            shared_with: shared_with.as_deref(),
        };
        let declared = self.active_entry().and_then(|page| page.height);
        sizes.of(self.active.as_deref().unwrap_or_default(), declared)
    }

    pub(crate) fn panel_size(&self) -> PanelSize {
        let wanted = self.panel_wanted();
        let scale = self.panel_scale();
        PanelSize {
            width: (wanted.width * scale)
                .min(max_expanded_width(1.0, self.room.width))
                .min((self.room.width - 32.0).max(1.0)),
            height: (wanted.height * scale).min((self.room.height - 32.0).max(1.0)),
        }
    }

    fn wanted_face(&self) -> Face {
        if self.session.is_open() && (!self.is_hidden() || self.said.is_none()) {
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
        let radii = match face {
            Face::Panel => self.settings.panel_radii().map(|radius| radius * self.panel_scale()),
            Face::Peek => self.settings.peek_radii().map(|radius| radius * self.settings.collapsed_scale),
            _ => self.settings.bar_radii().map(|radius| radius * self.settings.collapsed_scale),
        };
        let bar_height = self.bar_height();
        let (width, height) = self.bar_size();
        let bar = Shape {
            width,
            height,
            radii: match self.lines.notch() {
                Some(notch) => [notch.bottom_radius(false); 4],
                None => self.settings.bar_radii().map(|radius| (radius * self.settings.collapsed_scale).min(bar_height / 2.0)),
            },
        };
        let target = match face {
            Face::Strip => Frame::bare(self.strip(radii)),
            Face::Bar => Frame::collapsed(bar),
            Face::Peek => {
                let (peek_width, peek_height) = self.peek_size();
                Frame::peek(Shape {
                    width: peek_width,
                    height: peek_height,
                    radii,
                })
            }
            Face::Card => Frame::expanded(Shape {
                width: crate::banner::WIDTH.max(self.bare_width),
                height: card_height.unwrap_or(bar_height),
                radii,
            }),
            Face::Panel => {
                let panel = self.panel_size();
                Frame::expanded(Shape {
                    width: panel.width,
                    height: panel.height,
                    radii,
                })
            }
        };
        let mut motion = self.settings.motion;
        motion.reduced |= reduced || self.power() == app_shell_core::settings::PowerMode::Saver;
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
        if self.resizing() {
            self.morph = None;
        }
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

    pub(crate) fn unseat(&mut self) {
        self.leave_pause();
        self.live = Default::default();
        self.outside = Default::default();
        self.disconnect_window();
        self.carrying = None;
        self.resize = Default::default();
        self.paging = Default::default();
        self.linger.reset();
        self.away.pressing = false;
        self.spot = None;
        self.said = None;
        self.morph = None;
        self.cut = None;
        self.drawn = None;
        self.pointer_was_in_window = false;
        self.fullscreen = Fullscreen::default();
        self.away.yielding = Default::default();
        self.away.passed = false;
    }

    pub fn temporary(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            let open = self.is_open();
            self.visit.begin(open, now(cx));
            if self.relay.is_some() && self.seat.is_none() {
                self.set_hidden(false);
                self.look_where(cx);
            }
        } else {
            self.visit = Visit::Off;
        }
        self.schedule(window, cx);
    }

    pub fn visit_ended(&self) -> bool {
        self.visit == Visit::Ended && !self.is_open()
    }

    pub(crate) fn sit_in(&mut self, seat: Seat) {
        self.live = Default::default();
        if self.seat.is_some() {
            self.unseat();
        }
        if let Some(signals) = &seat.signals {
            signals.follow_presses(false);
        }
        if self.relay.is_some() {
            self.set_hidden(true);
        }
        self.seat = Some(seat);
        self.outside = Default::default();
    }

    pub(crate) fn host(&self) -> &dyn Host {
        self.host.as_ref()
    }

    pub(crate) fn bar_size(&self) -> (f64, f64) {
        if self.shows_column() {
            (app_shell_core::place::SIDE_COLUMN_WIDTH * self.settings.collapsed_scale, self.column_height)
        } else {
            (self.plan.width + self.lock_room() + self.update_room(), self.bar_height() + self.row_height())
        }
    }

    pub(crate) fn column_height(&self) -> f64 {
        self.column_height.max(app_shell_core::place::SIDE_COLUMN_MIN_HEIGHT)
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
        if held && self.entry(page).is_none() {
            return;
        }
        if self.holds.set(page, held) && self.is_open() && self.active.as_deref() == Some(page) {
            if held {
                self.cancel_page_waits();
            }
            self.refresh_waits(cx);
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
            let (left, top) = self.put.spot_of(size);
            let reach = self.margins();
            return Some(Bounds {
                left: left - reach.left,
                top: top - reach.top,
                right: left + size.0 + reach.right,
                bottom: top + size.1 + reach.bottom,
            });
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
        let around = self.around(drawn);
        self.share_rim();
        if self.cut == Some(outline) && self.cut_around == around && self.away.passed == self.lets_through() {
            return;
        }
        self.cut = Some(outline);
        self.cut_around = around;
        let through = self.lets_through();
        if through != self.away.passed && !self.files.stands_aside() {
            self.pass_clicks(through);
        }
        if let Some(seat) = &self.seat {
            seat.panel.soon(move |panel| match around {
                Some(around) => panel.outline(&[outline, around]),
                None => panel.outline(&[outline]),
            });
        }
        self.away.passed = through;
    }
}
