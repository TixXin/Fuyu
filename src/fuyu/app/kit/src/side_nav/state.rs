use gpui::{App, Context, EventEmitter, FocusHandle, ScrollHandle, SharedString, Window, px};

use super::{APART, GAP, NavItem, NavSection, ROW, TITLE};
use crate::tween::Tween;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPicked(pub SharedString);

pub struct NavState {
    picked: SharedString,
    folded: Vec<SharedString>,
    folds: Vec<(SharedString, Tween)>,
    at: Tween,
    inside: Tween,
    shown: Tween,
    settled: bool,
    wanted: bool,
    pub(super) handle: FocusHandle,
    pub(super) scroll: ScrollHandle,
}

impl EventEmitter<NavPicked> for NavState {}

pub(super) fn order(sections: &[NavSection], foot: &[NavItem], state: &NavState) -> Vec<SharedString> {
    let open = sections.iter().filter(|section| !state.is_folded(&section.title));
    open.flat_map(|section| &section.items).chain(foot).map(|item| item.id.clone()).collect()
}

fn top(sections: &[NavSection], picked: &SharedString, state: &NavState) -> Option<(f32, f32)> {
    let mut y = 0.0;
    for (at, section) in sections.iter().enumerate() {
        y += if at > 0 { APART } else { 0.0 } + if section.title.is_empty() { 0.0 } else { TITLE };
        if state.is_folded(&section.title) {
            continue;
        }
        if let Some(row) = section.items.iter().position(|item| item.id == *picked) {
            return Some((y + (ROW + GAP) * row as f32, if section.title.is_empty() { 0.0 } else { 1.0 }));
        }
        y += section.height();
    }
    None
}

impl NavState {
    pub fn new(picked: impl Into<SharedString>, cx: &App) -> Self {
        Self {
            picked: picked.into(),
            folded: Vec::new(),
            folds: Vec::new(),
            at: Tween::new(0.0),
            inside: Tween::new(0.0),
            shown: Tween::new(0.0),
            settled: false,
            wanted: false,
            handle: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    pub const fn picked(&self) -> &SharedString {
        &self.picked
    }

    pub fn pick(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if self.picked == *id {
            return;
        }
        self.picked = id.clone();
        cx.emit(NavPicked(id.clone()));
        cx.notify();
    }

    pub(super) fn is_folded(&self, title: &SharedString) -> bool {
        self.folded.contains(title)
    }

    pub(super) fn fold(&mut self, title: &SharedString, cx: &mut Context<Self>) {
        let was_folded = self.is_folded(title);
        if was_folded {
            self.folded.retain(|one| one != title);
        } else {
            self.folded.push(title.clone());
        }
        let (from, to) = if was_folded { (0.0, 1.0) } else { (1.0, 0.0) };
        if !self.folds.iter().any(|(one, _)| one == title) {
            self.folds.push((title.clone(), Tween::new(from)));
        }
        for (one, open) in &mut self.folds {
            if one == title {
                open.aim(to, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn open(&self, title: &SharedString, window: &Window, cx: &App) -> f32 {
        self.folds.iter().find(|(one, _)| one == title).map_or(1.0, |(_, open)| open.now(window, cx))
    }

    pub(super) fn settle(&mut self, sections: &[NavSection], cx: &App) {
        let Some((top, inside)) = top(sections, &self.picked, self) else {
            self.shown.aim(0.0, cx);
            return;
        };
        if self.settled && self.shown.target() > 0.0 {
            self.at.aim(top, cx);
            self.inside.aim(inside, cx);
        } else {
            self.at = Tween::new(top);
            self.inside = Tween::new(inside);
        }
        if self.settled {
            self.shown.aim(1.0, cx);
        } else {
            self.shown = Tween::new(1.0);
        }
        self.settled = true;
        if std::mem::take(&mut self.wanted) {
            self.reveal(top);
        }
    }

    pub(super) fn pill(&self, window: &Window, cx: &App) -> (f32, f32, f32) {
        (self.at.now(window, cx), self.inside.now(window, cx), self.shown.now(window, cx))
    }

    pub(super) fn show(&mut self, _: &Window, cx: &mut Context<Self>) {
        self.wanted = true;
        cx.notify();
    }

    fn reveal(&self, top: f32) {
        let seen = f32::from(self.scroll.bounds().size.height);
        let mut offset = self.scroll.offset();
        let above = -f32::from(offset.y);
        let wanted = if top < above { top } else { above.max(top + ROW + APART - seen) };
        offset.y = px(-wanted.max(0.0));
        self.scroll.set_offset(offset);
    }
}
