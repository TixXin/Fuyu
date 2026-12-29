use std::collections::HashMap;

use gpui::{App, Context, ElementId, EventEmitter, FocusHandle, Rems, ScrollHandle, SharedString, Window, px};

use super::{APART, GAP, NavItem, NavSection, ROW, SIDE};
use crate::{control::by_keyboard, theme::{Theme, unit}, tween::Tween};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPicked(pub SharedString);

pub struct NavState {
    picked: SharedString,
    groups: HashMap<ElementId, Group>,
    at: Tween,
    inside: Tween,
    in_foot: Tween,
    settled: bool,
    wanted: Option<Target>,
    keyboard: Option<Target>,
    viewport: f32,
    pub(super) handle: FocusHandle,
    pub(super) scroll: ScrollHandle,
}

struct Group {
    handle: FocusHandle,
    open: Tween,
    measured: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum Target {
    Picked,
    Group(ElementId),
}

pub(super) struct Pill {
    pub(super) at: f32,
    pub(super) inside: f32,
    pub(super) in_foot: f32,
}

#[derive(Clone, Copy)]
struct Spot {
    at: f32,
    inside: bool,
    in_foot: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Metrics {
    row: f32,
    gap: f32,
    apart: f32,
    pub(super) side: f32,
}

impl Metrics {
    pub(super) fn new(theme: &Theme, window: &Window) -> Self {
        let snap = |size: Rems| f32::from(window.pixel_snap(size.to_pixels(window.rem_size())));
        Self { row: snap(theme.grown(ROW)), gap: snap(unit(GAP)), apart: snap(unit(APART)), side: snap(unit(SIDE)) }
    }

    fn step(self) -> f32 {
        self.row + self.gap
    }

    pub(super) fn height(self, rows: usize) -> f32 {
        (self.step() * rows as f32 - self.gap).max(0.0)
    }
}

pub(super) struct Body {
    pub(super) focus: Option<FocusHandle>,
    pub(super) expanded: bool,
    pub(super) open: f32,
    pub(super) height: f32,
    top: f32,
    full: f32,
}

#[derive(Default)]
pub(super) struct Keys {
    ids: Vec<SharedString>,
    up: usize,
    down: usize,
    pub(super) group: Option<ElementId>,
}

impl Keys {
    fn anchor(&mut self, at: usize, page: bool) {
        self.up = at.saturating_sub(1);
        self.down = at + usize::from(page);
    }

    pub(super) fn has_pages(&self) -> bool {
        !self.ids.is_empty()
    }

    pub(super) fn page(&self, key: &str) -> Option<&SharedString> {
        let last = self.ids.len().checked_sub(1)?;
        let to = match key {
            "home" => 0,
            "end" => last,
            "up" => self.up,
            "down" => self.down.min(last),
            _ => return None,
        };
        self.ids.get(to)
    }
}

impl EventEmitter<NavPicked> for NavState {}

const FEWEST: f32 = 3.0;

const fn flag(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

impl NavState {
    pub fn new(picked: impl Into<SharedString>, cx: &App) -> Self {
        Self {
            picked: picked.into(),
            groups: HashMap::new(),
            at: Tween::new(0.0),
            inside: Tween::new(0.0),
            in_foot: Tween::new(0.0),
            settled: false,
            wanted: Some(Target::Picked),
            keyboard: None,
            viewport: 0.0,
            handle: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    pub const fn picked(&self) -> &SharedString {
        &self.picked
    }

    pub fn pick(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.point(id, cx);
        cx.emit(NavPicked(id.clone()));
    }

    pub fn point(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if self.picked != *id {
            self.picked = id.clone();
            self.wanted = Some(Target::Picked);
            cx.notify();
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.picked.is_empty() {
            self.picked = SharedString::default();
            cx.notify();
        }
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.handle.is_focused(window)
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.handle, cx);
    }

    pub(super) fn press_title(&mut self, key: &ElementId, id: Option<&SharedString>, cx: &mut Context<Self>) {
        match id {
            Some(id) if self.picked != *id => {
                self.pick(id, cx);
                self.expand(key, Some(true), cx);
            }
            _ => self.expand(key, None, cx),
        }
    }

    pub(super) fn expand(&mut self, key: &ElementId, expanded: Option<bool>, cx: &mut Context<Self>) {
        let Some(group) = self.groups.get_mut(key) else { return };
        group.measured = true;
        let open = expanded.unwrap_or(group.open.target() == 0.0);
        group.open.aim(flag(open), cx);
        self.wanted = Some(Target::Group(key.clone()));
        cx.notify();
    }

    pub(super) fn show(&mut self, cx: &mut Context<Self>) {
        self.wanted = Some(Target::Picked);
        cx.notify();
    }

    fn body(&mut self, key: &ElementId, section: &NavSection, room: Option<f32>, metrics: Metrics, window: &Window, cx: &App) -> Body {
        let empty = section.items.is_empty() && !section.empty.is_empty();
        let height = metrics.height(section.items.len() + usize::from(empty));
        if section.title.is_empty() {
            return Body { focus: None, expanded: true, open: 1.0, height, top: 0.0, full: height };
        }
        let hinted = section.id.is_none() && empty;
        let folds = section.folds && !empty && section.items.iter().all(|item| item.id != self.picked);
        let group = self.groups.entry(key.clone()).or_insert_with(|| Group {
            handle: cx.focus_handle(),
            open: Tween::new(flag(!hinted)),
            measured: !hinted && !folds,
        });
        if !group.measured && let Some(room) = room {
            group.measured = true;
            let rows = if hinted { 1.0 } else { FEWEST.min(section.items.len() as f32) };
            group.open = Tween::new(flag(room >= metrics.step() * rows + metrics.row));
        }
        let open = group.open.now(window, cx);
        Body {
            focus: section.id.is_none().then(|| group.handle.clone()),
            expanded: group.open.target() == 1.0,
            open,
            height: f32::from(window.pixel_snap(px(height * open))),
            top: 0.0,
            full: height,
        }
    }

    pub(super) fn settle(
        &mut self, sections: &[(ElementId, NavSection)], foot: &[NavItem], metrics: Metrics, window: &Window, cx: &App,
    ) -> (Vec<Body>, Keys) {
        let seen = f32::from(self.scroll.bounds().size.height);
        let mut keys = Keys::default();
        let mut bodies = Vec::with_capacity(sections.len());
        let mut spot = None;
        let mut focused = None;
        let mut moving = false;
        let (mut y, mut end) = (0.0, 0.0);
        for (at, (key, section)) in sections.iter().enumerate() {
            if at > 0 {
                y += metrics.apart;
                end += metrics.apart;
            }
            let mut body = self.body(key, section, (seen > 0.0).then_some(seen - end), metrics, window, cx);
            body.top = y;
            let titled = !section.title.is_empty();
            let row = section.items.iter().position(|item| item.id == self.picked);
            if section.id.as_ref() == Some(&self.picked) || !body.expanded && row.is_some() {
                spot = Some(Spot { at: end, inside: false, in_foot: false });
                keys.group = Some(key.clone());
                keys.anchor(keys.ids.len(), section.id.is_some());
            }
            if body.focus.as_ref().is_some_and(|handle| handle.is_focused(window)) {
                focused = Some((key.clone(), keys.ids.len()));
            }
            keys.ids.extend(section.id.iter().cloned());
            if titled {
                y += metrics.step();
                end += metrics.step();
            }
            if body.expanded {
                if let Some(row) = row {
                    spot = Some(Spot { at: end + metrics.step() * row as f32, inside: titled, in_foot: false });
                    keys.anchor(keys.ids.len() + row, true);
                }
                keys.ids.extend(section.items.iter().map(|item| item.id.clone()));
                end += body.full;
            }
            moving |= body.open != flag(body.expanded);
            y += body.height;
            bodies.push(body);
        }
        if let Some(row) = foot.iter().position(|item| item.id == self.picked) {
            spot = Some(Spot { at: metrics.side + metrics.step() * row as f32, inside: false, in_foot: true });
            keys.anchor(keys.ids.len() + row, true);
        }
        keys.ids.extend(foot.iter().map(|item| item.id.clone()));
        let keyboard = if let Some((key, at)) = focused {
            keys.group = Some(key.clone());
            keys.anchor(at, false);
            window.last_input_was_keyboard().then_some(Target::Group(key))
        } else {
            by_keyboard(&self.handle, window).then_some(Target::Picked)
        };
        if keyboard != self.keyboard || self.viewport != seen {
            if keyboard.is_some() && (self.wanted.is_none() || self.keyboard.is_some()) {
                self.wanted = keyboard.clone();
            }
            self.keyboard = keyboard;
            self.viewport = seen;
        }
        let reveal = match &self.wanted {
            Some(Target::Picked) => spot.filter(|spot| !spot.in_foot).map(|spot| (spot.at, metrics.row)),
            Some(Target::Group(key)) => sections.iter().zip(&bodies).find_map(|((id, _), body)| {
                if id != key {
                    return None;
                }
                let tall = if body.expanded && body.full > 0.0 { metrics.step() + metrics.row } else { metrics.row };
                Some((body.top, tall))
            }),
            None => None,
        };
        if seen > 0.0 {
            self.reveal(reveal, y + metrics.side, seen);
            if !moving {
                self.wanted = None;
            }
        }
        self.place(spot, cx);
        (bodies, keys)
    }

    fn place(&mut self, spot: Option<Spot>, cx: &App) {
        let Some(spot) = spot else {
            self.settled = false;
            return;
        };
        let targets = [(&mut self.at, spot.at), (&mut self.inside, flag(spot.inside)), (&mut self.in_foot, flag(spot.in_foot))];
        for (tween, to) in targets {
            if self.settled {
                tween.aim(to, cx);
            } else {
                *tween = Tween::new(to);
            }
        }
        self.settled = true;
    }

    pub(super) fn pill(&self, window: &Window, cx: &App) -> Option<Pill> {
        self.settled.then(|| Pill { at: self.at.now(window, cx), inside: self.inside.now(window, cx), in_foot: self.in_foot.now(window, cx) })
    }

    fn reveal(&self, target: Option<(f32, f32)>, height: f32, seen: f32) {
        let mut offset = self.scroll.offset();
        let mut above = -f32::from(offset.y);
        if let Some((top, tall)) = target {
            above = above.max(top + tall - seen).min(top);
        }
        let next = px(-above.clamp(0.0, (height - seen).max(0.0)));
        if next != offset.y {
            offset.y = next;
            self.scroll.set_offset(offset);
        }
    }
}
