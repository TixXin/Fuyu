use std::{cell::Cell, rc::Rc};

use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    bar::items::{Offered, Placement, arrange},
    open::{collapse::CollapseMode, session::OpenedBy},
    settings::IslandSettings,
};
use gpui::{AnyElement, App, AppContext, Bounds, Context, Entity, IntoElement, Pixels, Point, SharedString, Size, Styled, Window, canvas, point, px, size};

use super::{Face, Island, Room};
use crate::{
    bar::{BarLayout, offer, original},
    host::{Deed, HeaderEntry, Host, PageEntry},
    outline::SHOULDER,
};

const MARGIN: f64 = 32.0;
const WHOLE: f32 = 1080.0;
const SMALLEST: f32 = 0.5;

#[derive(Default)]
pub(super) struct Picture {
    size: (f32, f32),
    zoom: f32,
    page: Option<SharedString>,
    saved_bar_items: Option<Vec<Placement>>,
    saved_corner: Option<f64>,
    at: Rc<Cell<Point<Pixels>>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PictureSpots {
    pub items: Vec<(SharedString, Bounds<Pixels>)>,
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

fn stays_put(settings: &IslandSettings) -> IslandSettings {
    let mut still = IslandSettings { collapse: CollapseMode::Manual, hover_takes_keyboard: false, ..settings.clone() };
    still.collapse_by_page.clear();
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
            made.picture = Some(Picture { zoom: 1.0, ..Picture::default() });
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
        if let Some(saved) = self.picture.as_mut().and_then(|p| p.saved_corner.as_mut()) {
            *saved = std::mem::replace(&mut settings.corner_radius, self.settings.corner_radius);
        }
        self.settings = settings;
        let notch = real.lines.notch();
        self.put.picture_of(real.put.stage());
        self.pages.clone_from(&real.pages);
        self.book.clone_from(&real.book);
        self.trail.clone_from(&real.trail);
        self.sides = real.sides;
        self.last.clone_from(&real.last);
        self.copy_headers(real);
        let page = real.active.as_ref().filter(|key| real.is_open() && self.book().is_shown(key)).cloned();
        if let Some(picture) = &mut self.picture {
            picture.page.clone_from(&page);
        }
        if self.is_open() {
            let current = self.active.as_ref().filter(|key| self.book().is_shown(key)).cloned();
            let next = page.or(current).or_else(|| self.first_page());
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

    pub fn try_picture_corner(&mut self, corner: Option<f64>, cx: &mut Context<Self>) {
        let Some(picture) = &mut self.picture else { return };
        let current = &mut self.settings.corner_radius;
        let next = match corner {
            Some(corner) => {
                picture.saved_corner.get_or_insert(*current);
                corner
            }
            None => picture.saved_corner.take().unwrap_or(*current),
        };
        if (std::mem::replace(current, next) - next).abs() > f64::EPSILON {
            cx.notify();
        }
    }

    pub fn zoom_picture(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let Some(picture) = &mut self.picture else { return };
        if (std::mem::replace(&mut picture.zoom, zoom) - zoom).abs() > f32::EPSILON {
            cx.notify();
        }
    }

    pub(super) fn picture_share(&self) -> f32 {
        self.picture.as_ref().map_or(1.0, |picture| (picture.size.0 / WHOLE).clamp(SMALLEST, 1.0) * picture.zoom)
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
        let Some(picture) = &self.picture else { return };
        if self.is_open() == open {
            return;
        }
        if open {
            let page = picture.page.clone();
            self.open_at(page.as_deref(), OpenedBy::Hover, window, cx);
        } else {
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
