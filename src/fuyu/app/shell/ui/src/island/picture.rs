use std::{cell::Cell, rc::Rc};

use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    bar::{items::{Offered, Placement, arrange}, peek::WhenEmpty},
    open::{collapse::Trigger, session::OpenedBy},
    settings::IslandSettings,
};
use gpui::{AnyElement, App, AppContext, Bounds, Context, Entity, IntoElement, Pixels, Point, SharedString, Size, Styled, Window, canvas, point, px, size};

pub use super::dim::{Backing, material_picture};
use super::{Face, Island, Room};
use crate::{
    bar::{BarLayout, offer, original},
    host::{Deed, HeaderEntry, Host, Notice, PageEntry, TrailEntry},
    outline::SHOULDER,
};

const MARGIN: f64 = 32.0;
const WHOLE: f32 = 1080.0;
const SMALLEST: f32 = 0.5;
const LEAST: f32 = 0.15;
const AIR: (f32, f32) = (56.0, 20.0);
const CLOSE_AT: (f32, f32) = (28.0, 22.0);
const CLOSE_REACH: f32 = 18.0;

#[derive(Default)]
pub(super) struct Picture {
    size: (f32, f32),
    saved_bar_items: Option<Vec<Placement>>,
    saved_corners: Option<Corners>,
    saved_size: Option<Box<IslandSettings>>,
    saved_trail: Option<Vec<TrailEntry>>,
    shown: Option<String>,
    saved_peek: Option<(Trigger, WhenEmpty)>,
    plays: u64,
    at: Rc<Cell<Point<Pixels>>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PictureSpots {
    pub items: Vec<(SharedString, Bounds<Pixels>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PictureSize {
    pub width: f64,
    pub height: f64,
    pub share: f32,
    pub own: Option<String>,
}

pub fn wear_size(settings: &mut IslandSettings, from: &IslandSettings) {
    settings.panel = from.panel;
    settings.page_sizes.clone_from(&from.page_sizes);
    settings.bar_mode = from.bar_mode;
    settings.bar_width_extra = from.bar_width_extra;
    settings.bar_fixed_width = from.bar_fixed_width;
    settings.bar_strip_percent = from.bar_strip_percent;
    settings.bar_height = from.bar_height;
}

struct Quiet(Rc<dyn Host>);

impl Host for Quiet {
    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.0.page_picture(page, size, window, cx)
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.0.banner(plugin, id, window, cx)
    }

    fn header(&self, entry: &HeaderEntry, window: &mut Window, cx: &mut App) -> AnyElement {
        self.0.header(entry, window, cx)
    }

    fn line(&self, key: &SharedString, centered: bool, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.0.line(key, centered, window, cx)
    }

    fn utc_offset_minutes(&self) -> i32 {
        self.0.utc_offset_minutes()
    }

    fn told(&self, _: Deed, _: &mut App) {}
}

type Corners = [f64; 3];

fn corners(settings: &IslandSettings) -> Corners {
    [settings.corner_radius, settings.bar_corner_radius, settings.corner_smoothing]
}

fn wear_corners(settings: &mut IslandSettings, [panel, bar, smoothing]: Corners) {
    (settings.corner_radius, settings.bar_corner_radius, settings.corner_smoothing) = (panel, bar, smoothing);
}

fn stays_put(settings: &IslandSettings) -> IslandSettings {
    let mut still = IslandSettings { hover_takes_keyboard: false, ..settings.clone() };
    still.tuck = IslandSettings::default().tuck;
    still
}

impl Island {
    pub fn picture_of(real: &Entity<Self>, cx: &mut App) -> Entity<Self> {
        let host = Rc::new(Quiet(Rc::clone(&real.read(cx).host)));
        let made = cx.new(|cx| {
            cx.observe(real, |island: &mut Self, real, cx| island.look_like(&real, cx)).detach();
            let room = Room { width: 0.0, height: 0.0 };
            let mut made = Self::new(host, IslandSettings::default(), Desk::new(Wishes::default(), []), room);
            made.picture = Some(Picture::default());
            made
        });
        made.update(cx, |island, cx| island.look_like(real, cx));
        made
    }

    fn look_like(&mut self, real: &Entity<Self>, cx: &mut Context<Self>) {
        let real = real.read(cx);
        let mut settings = stays_put(&real.settings);
        if let Some(saved) = self.picture.as_mut().and_then(|p| p.saved_bar_items.as_mut()) {
            *saved = std::mem::take(&mut settings.bar_items);
            settings.bar_items = std::mem::take(&mut self.settings.bar_items);
        }
        if let Some(saved) = self.picture.as_mut().and_then(|p| p.saved_corners.as_mut()) {
            *saved = corners(&settings);
            wear_corners(&mut settings, corners(&self.settings));
        }
        if let Some(saved) = self.picture.as_mut().and_then(|p| p.saved_size.as_mut()) {
            wear_size(saved, &settings);
            wear_size(&mut settings, &self.settings);
        }
        self.settings = settings;
        let notch = real.lines.notch();
        self.put.picture_of(real.put.stage());
        self.pages.clone_from(&real.pages);
        self.book.clone_from(&real.book);
        match self.picture.as_mut().and_then(|p| p.saved_trail.as_mut()) {
            Some(saved) => saved.clone_from(&real.trail),
            None => self.trail.clone_from(&real.trail),
        }
        self.sides = real.sides;
        self.last.clone_from(&real.last);
        self.copy_headers(real);
        if self.is_open() {
            let next = self.first_page();
            if self.active != next {
                self.active = next;
                self.scroll = gpui::ScrollHandle::new();
            }
        }
        if self.lines.notch() != notch {
            self.set_notch(notch, cx);
        } else {
            cx.notify();
        }
    }

    pub fn bar_originals(&self) -> Vec<Offered> {
        self.trail.iter().map(original).collect()
    }

    pub fn bar_offers_for(&self, placements: &[Placement]) -> Vec<Offered> {
        let group_words = self.settings.shows_text && self.lines.notch().is_none() && !self.shows_column();
        self.trail.iter().map(|entry| offer(entry, placements, group_words)).collect()
    }

    pub fn bar_layout(&self) -> BarLayout {
        let saved = self.picture.as_ref().and_then(|p| p.saved_bar_items.as_ref());
        let notch = self.lines.notch();
        let vertical = self.shows_column();
        let offered = self.bar_offers_for(&self.settings.bar_items);
        let items = arrange(&offered, &self.settings.bar_items);
        let visible = self.cut.is_some()
            && self.room.width > 0.0
            && self.room.height > 0.0
            && self.picture.as_ref().is_none_or(|p| p.size.1 > 0.0)
            && matches!(self.face, Face::Bar | Face::Peek)
            && self.wanted_face() == self.face
            && !self.is_hidden()
            && !self.flashing();
        let measured = if visible {
            self.peek.item_spots.borrow().measured(&self.trail, &self.settings, notch, vertical)
        } else {
            None
        };
        BarLayout {
            saved: saved.unwrap_or(&self.settings.bar_items).clone(),
            drafting: saved.is_some(),
            items,
            offered,
            measured,
        }
    }

    pub fn set_picture_bar_items(
        &mut self,
        items: Option<Vec<Placement>>,
        cx: &mut Context<Self>,
    ) {
        let Some(picture) = &mut self.picture else { return };
        let current = &mut self.settings.bar_items;
        match items {
            Some(items) => {
                if picture.saved_bar_items.is_some() && *current == items {
                    return;
                }
                picture.saved_bar_items.get_or_insert_with(|| std::mem::take(current));
                *current = items;
            }
            None => {
                let Some(saved) = picture.saved_bar_items.take() else { return };
                *current = saved;
            }
        }
        cx.notify();
    }

    pub fn try_picture_corner(&mut self, tried: Option<&IslandSettings>, cx: &mut Context<Self>) {
        let Some(picture) = &mut self.picture else { return };
        let before = corners(&self.settings);
        let next = match tried {
            Some(tried) => {
                picture.saved_corners.get_or_insert(before);
                corners(tried)
            }
            None => picture.saved_corners.take().unwrap_or(before),
        };
        if before != next {
            wear_corners(&mut self.settings, next);
            cx.notify();
        }
    }

    pub fn try_picture_size(&mut self, size: Option<&IslandSettings>, cx: &mut Context<Self>) {
        let Some(picture) = &mut self.picture else { return };
        if let Some(size) = size {
            picture.saved_size.get_or_insert_with(|| Box::new(self.settings.clone()));
            wear_size(&mut self.settings, size);
        } else {
            let Some(saved) = picture.saved_size.take() else { return };
            wear_size(&mut self.settings, &saved);
        }
        cx.notify();
    }

    pub fn try_picture_trail(&mut self, entry: Option<TrailEntry>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picture) = &mut self.picture else { return };
        if let Some(entry) = entry {
            picture.saved_trail.get_or_insert_with(|| std::mem::take(&mut self.trail));
            self.trail = vec![entry];
        } else {
            let Some(saved) = picture.saved_trail.take() else { return };
            self.trail = saved;
        }
        self.recheck_trail();
        self.changed(window, cx);
    }

    pub fn try_picture_notice(&mut self, notice: Option<Notice>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picture) = &mut self.picture else { return };
        let before = picture.shown.take();
        picture.plays += 1;
        let plays = picture.plays;
        if let Some(id) = before {
            self.withdraw("", &id, window, cx);
        }
        let Some(mut notice) = notice else { return };
        notice.banner.id = format!("{}-{plays}", notice.banner.id);
        notice.banner.plugin.clear();
        if let Some(picture) = &mut self.picture {
            picture.shown = Some(notice.banner.id.clone());
        }
        self.notify_user(notice, window, cx);
    }

    pub fn turn_picture_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picture.is_none() || !self.is_open() {
            return;
        }
        let next = {
            let book = self.book();
            let order = book.order();
            let now = self.active.as_ref().and_then(|active| order.iter().position(|key| *key == active.as_ref()));
            now.and_then(|at| order.get((at + 1) % order.len())).map(|key| SharedString::from((*key).to_owned()))
        };
        if let Some(next) = next {
            self.open_at(Some(&next), OpenedBy::Hover, window, cx);
        }
    }

    pub fn picture_size(&self) -> PictureSize {
        let wanted = self.panel_wanted();
        let key = self.size_key();
        PictureSize {
            width: wanted.width,
            height: wanted.height,
            share: self.panel_scale() as f32,
            own: self.settings.page_sizes.contains_key(&key).then_some(key),
        }
    }

    pub(super) fn picture_share(&self) -> f32 {
        let Some(picture) = &self.picture else { return 1.0 };
        let share = (picture.size.0 / WHOLE).clamp(SMALLEST, 1.0);
        let wanted = self.panel_wanted();
        let scale = self.settings.expanded_scale as f32;
        let fit = |room: f32, air: f32, whole: f64| (room - air) / (whole as f32 * scale).max(1.0);
        share.min(fit(picture.size.0, AIR.0, wanted.width)).min(fit(picture.size.1, AIR.1, wanted.height)).max(LEAST)
    }

    pub fn draw_picture_in(&mut self, (width, height): (f32, f32), cx: &mut Context<Self>) {
        let Some(picture) = &mut self.picture else { return };
        if picture.size == (width, height) {
            return;
        }
        picture.size = (width, height);
        self.put.picture_room(width, height);
        let room = Room {
            width: (f64::from(width) - 2.0 * f64::from(SHOULDER)).max(0.0),
            height: f64::from(height) + MARGIN,
        };
        self.set_room(room, cx);
    }

    pub fn show_picture_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.picture.is_none() || self.is_open() == open {
            return;
        }
        if open {
            let page = self.first_page();
            self.open_at(page.as_deref(), OpenedBy::Hover, window, cx);
        } else {
            self.fold(window, cx);
        }
    }

    pub fn show_picture_peek(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.picture.is_none() {
            return;
        }
        if on {
            self.show_picture_open(false, window, cx);
            let own = (self.settings.trigger, self.settings.peek.empty);
            if let Some(picture) = &mut self.picture {
                picture.saved_peek.get_or_insert(own);
            }
            self.settings.trigger = Trigger::Preview;
            if self.settings.peek.empty == WhenEmpty::Hide {
                self.settings.peek.empty = WhenEmpty::Summary;
            }
            self.peek(window, cx);
            return;
        }
        if let Some((trigger, empty)) = self.picture.as_mut().and_then(|picture| picture.saved_peek.take()) {
            (self.settings.trigger, self.settings.peek.empty) = (trigger, empty);
        }
        if self.shows_peek() {
            self.dismiss_peek(window, cx);
        }
    }

    pub(super) fn in_window(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let origin = self.picture.as_ref().map(|picture| picture.at.get()).unwrap_or_default();
        (x + f64::from(f32::from(origin.x)), y + f64::from(f32::from(origin.y)))
    }

    pub fn point_picture(&mut self, at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picture) = &self.picture else { return };
        let origin = picture.at.get();
        let spot = at.map(|at| (f64::from(f32::from(at.x - origin.x)), f64::from(f32::from(at.y - origin.y))));
        if spot != self.spot {
            self.pointer_moved(spot, window, cx);
        }
    }

    pub fn press_picture(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picture) = &self.picture else { return };
        let (origin, high) = (picture.at.get(), picture.size.1);
        let at = at - origin;
        let Some(drawn) = self.outline_drawn() else { return };
        if f32::from(at.y) >= high {
            return;
        }
        if !self.is_open() {
            if drawn.contains(&at) {
                self.unfold(OpenedBy::Click, window, cx);
            }
            return;
        }
        let one = f32::from(drawn.size.width) / self.picture_size().width.max(1.0) as f32;
        let close = point(drawn.right() - px(one * CLOSE_AT.0), drawn.top() + px(one * CLOSE_AT.1));
        let reach = px(one * CLOSE_REACH);
        let on_close = (at.x - close.x).abs() <= reach && (at.y - close.y).abs() <= reach;
        if on_close || (!drawn.contains(&at) && self.collapse_rules().on_blur()) {
            self.fold(window, cx);
        }
    }

    pub(super) fn picture_anchor(&self) -> Option<impl IntoElement + use<>> {
        let at = Rc::clone(&self.picture.as_ref()?.at);
        Some(canvas(move |bounds, _, _| at.set(bounds.origin), |_, (), _, _| {}).absolute().size_full())
    }

    pub fn picture_spots(&self) -> PictureSpots {
        let Some(picture) = &self.picture else { return PictureSpots::default() };
        if self.is_open() || self.drawn.is_none() || !matches!(self.face, Face::Bar | Face::Peek) {
            return PictureSpots::default();
        }
        let at = picture.at.get();
        let local = |spot: &app_shell_core::open::linger::Bounds| {
            let corner = point(px(spot.left as f32), px(spot.top as f32)) - at;
            Bounds::new(corner, size(px((spot.right - spot.left) as f32), px((spot.bottom - spot.top) as f32)))
        };
        let spots = self.peek.item_spots.borrow();
        PictureSpots {
            items: spots.iter().map(|(key, spot)| (key.clone(), local(spot))).collect(),
        }
    }

    pub fn outline_drawn(&self) -> Option<Bounds<Pixels>> {
        let drawn = self.drawn?;
        let (at, size) = (point(px(drawn.left), px(drawn.top)), size(px(drawn.width), px(drawn.height)));
        Some(Bounds::new(at, size))
    }
}
