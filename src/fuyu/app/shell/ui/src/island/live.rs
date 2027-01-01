use std::{
    cell::{Ref, RefCell},
    rc::Rc,
};

use app_kit::unit;
use app_shell_core::motion::shape::Frame;
use gpui::{
    AnyElement, AnyWindowHandle, Bounds, IntoElement, Pixels, SharedString, Styled, Window,
    canvas, point, px,
};

use super::{
    Face, Island,
    lines::{DrawnLine, Opening},
};
use crate::{PageEntry, Standing};

pub(super) type Live = Rc<RefCell<Painted>>;

#[derive(Default)]
pub(super) struct Painted {
    window: Option<AnyWindowHandle>,
    pub bar: bool,
    pub line_mount: Option<gpui::EntityId>,
    pub line: Option<DrawnLine>,
    pub opening: Option<Rc<Opening>>,
    pub peeked: bool,
    drawer: Option<Bounds<Pixels>>,
    pub cards: Vec<Option<Card>>,
}

pub(super) struct Source {
    pub key: SharedString,
    pub plugin: SharedString,
    pub page: SharedString,
}

pub(super) struct Card {
    pub source: Source,
    pub revision: u64,
    pub urgent_until: Option<f64>,
}

impl Painted {
    pub(super) fn retain_pages(&mut self, previous: &[PageEntry], pages: &[PageEntry]) {
        let changed = |key: &SharedString| {
            let was = previous.iter().find(|page| page.key == *key);
            let now = pages.iter().find(|page| page.key == *key);
            was.zip(now).is_none_or(|(was, now)| was.plugin != now.plugin)
        };
        self.line.take_if(|line| changed(&line.page));
        let ready = |key: &SharedString| {
            pages.iter().any(|page| page.key == *key && page.standing == Standing::Ready)
        };
        if let Some(line) = &mut self.line && !ready(&line.page) {
            line.revision = None;
        }
        self.opening.take_if(|opening| changed(&opening.line.page) || !ready(&opening.line.page));
        for card in &mut self.cards {
            card.take_if(|card| changed(&card.source.page));
        }
    }
}

pub(super) struct Drawer {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub dual: bool,
    pub lines: usize,
    pub cards: Vec<Option<Card>>,
}

impl Drawer {
    fn hit_marker(&self, frame_width: f32, live: Live, native: bool) -> AnyElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let mut drawn = live.borrow_mut();
                if drawn.window != Some(window.window_handle())
                    || !app_kit::lively(cx)
                    || (native && !window.is_visible())
                {
                    return;
                }
                let clip = window.content_mask().bounds.intersect(&window.fully_visible_bounds());
                let area = bounds.intersect(&clip);
                if !area.to_device_pixels(window.scale_factor()).is_empty() {
                    drawn.drawer = Some(area);
                }
            },
        )
        .absolute()
        .left(px((frame_width - self.width) / 2.0))
        .top(px(self.top))
        .w(px(self.width))
        .h(px((self.height - self.top).max(0.0)))
        .into_any_element()
    }

    fn visible(
        mut self,
        bounds: Bounds<Pixels>,
        clip: Bounds<Pixels>,
        window: &Window,
    ) -> Vec<Option<Card>> {
        let side = 12.0;
        let between = if self.dual { 8.0 } else { 0.0 };
        let inset = unit(side).to_pixels(window.rem_size());
        let gap = unit(between).to_pixels(window.rem_size());
        let width = px((self.width - side * 2.0 - between) / if self.dual { 2.0 } else { 1.0 });
        let start = bounds.left() + (bounds.size.width - px(self.width)) / 2.0 + inset;
        for (index, card) in self.cards.iter_mut().enumerate() {
            let (row, column) = if self.dual { (index / 2, index % 2) } else { (index, 0) };
            let left = start + (width + gap) * column as f32;
            let tall = (self.height - self.top) / self.lines.max(1) as f32;
            let top = bounds.top() + px(self.top + tall * row as f32);
            let area = Bounds::from_corners(point(left, top), point(left + width, top + px(tall)));
            if width <= px(0.0) || area.intersect(&clip).is_empty() {
                *card = None;
            }
        }
        self.cards
    }
}

impl Island {
    pub(super) fn painted(&self, window: &Window) -> Option<Ref<'_, Painted>> {
        let frame = self.live.borrow();
        let here = Some(window.window_handle());
        (frame.window == here && self.window.get() == here).then_some(frame)
    }

    pub(super) fn painted_drawer(&self) -> Option<Bounds<Pixels>> {
        let owner = self.window.get()?;
        if self.picture.is_some() || self.relay == Some(owner) || self.is_hidden() || self.drawn.is_none() {
            return None;
        }
        let frame = self.live.borrow();
        frame.drawer.filter(|_| frame.window == Some(owner))
    }

    pub(super) fn live_frame(
        &self,
        frame: Frame,
        opacity: f32,
        drawer: Option<Drawer>,
    ) -> impl Iterator<Item = AnyElement> + use<> {
        if self.picture.is_some() {
            return [None, None].into_iter().flatten();
        }
        let live = Rc::clone(&self.live);
        let visible = !self.is_hidden() && self.face != Face::Strip && opacity > 0.0;
        let bar = frame.collapsed as f32 > 0.0 && !self.flashing();
        let panel = self.face == Face::Panel && frame.collapsed == 0.0;
        let opening = self.face == Face::Panel && self.is_open() && !self.turned;
        let marker = drawer
            .as_ref()
            .filter(|_| visible && self.face == Face::Peek && frame.expanded as f32 > 0.0)
            .map(|drawer| drawer.hit_marker(frame.shape.width as f32, Rc::clone(&live), self.has_panel()));
        let record = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let mut drawn = live.borrow_mut();
                let clip = bounds.intersect(&window.content_mask().bounds);
                let shown = visible && !clip.is_empty();
                let opening = drawn.opening.take().filter(|pending| {
                    shown && opening && pending.window == window.window_handle()
                });
                if let Some(pending) = &opening && frame.expanded as f32 > 0.0 {
                    pending.confirm_after_paint(frame.expanded < 1.0, window, cx);
                }
                let peeked = drawer.is_some() || (drawn.peeked && !panel);
                let cards = drawer
                    .filter(|_| shown && frame.expanded as f32 > 0.0)
                    .map(|drawer| drawer.visible(bounds, clip, window))
                    .unwrap_or_default();
                *drawn = Painted {
                    window: shown.then(|| window.window_handle()),
                    bar: shown && bar,
                    line_mount: None,
                    peeked,
                    drawer: None,
                    cards,
                    line: None,
                    opening,
                };
            },
        ).absolute().top_0().left_0().size_full().into_any_element();
        [Some(record), marker].into_iter().flatten()
    }
}
