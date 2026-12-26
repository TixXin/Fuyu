use gpui::{App, Context, EventEmitter, FocusHandle, ScrollHandle, SharedString, Window, px};

use super::{APART, GAP, NavItem, NavSection, ROW, SIDE, TITLE};
use crate::tween::Tween;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavPicked(pub SharedString);

pub struct NavState {
    picked: SharedString,
    folded: Vec<SharedString>,
    folds: Vec<(SharedString, Tween)>,
    at: Tween,
    inside: Tween,
    in_foot: Tween,
    settled: bool,
    wanted: bool,
    pub(super) handle: FocusHandle,
    pub(super) scroll: ScrollHandle,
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

impl EventEmitter<NavPicked> for NavState {}

const fn flag(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

pub(super) fn order(sections: &[NavSection], foot: &[NavItem], state: &NavState) -> Vec<SharedString> {
    let rows = sections.iter().flat_map(|section| {
        let items = if state.is_folded(&section.title) { &[][..] } else { &section.items[..] };
        section.id.iter().cloned().chain(items.iter().map(|item| item.id.clone()))
    });
    rows.chain(foot.iter().map(|item| item.id.clone())).collect()
}

fn spot(sections: &[NavSection], foot: &[NavItem], state: &NavState) -> Option<Spot> {
    let picked = &state.picked;
    if let Some(row) = foot.iter().position(|item| item.id == *picked) {
        return Some(Spot { at: SIDE + (ROW + GAP) * row as f32, inside: false, in_foot: true });
    }
    let mut y = 0.0;
    for (at, section) in sections.iter().enumerate() {
        y += if at > 0 { APART } else { 0.0 };
        let (is_group, is_folded) = (!section.title.is_empty(), state.is_folded(&section.title));
        let row = section.items.iter().position(|item| item.id == *picked);
        if section.id.as_ref() == Some(picked) || is_folded && row.is_some() {
            return Some(Spot { at: y, inside: false, in_foot: false });
        }
        y += if is_group { TITLE } else { 0.0 };
        if is_folded {
            continue;
        }
        if let Some(row) = row {
            return Some(Spot { at: y + (ROW + GAP) * row as f32, inside: is_group, in_foot: false });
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
            in_foot: Tween::new(0.0),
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
        self.point(id, cx);
        cx.emit(NavPicked(id.clone()));
    }

    pub fn point(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if self.picked != *id {
            self.picked = id.clone();
            cx.notify();
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.picked.is_empty() {
            self.picked = SharedString::default();
            cx.notify();
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.handle, cx);
    }

    pub(super) fn is_folded(&self, title: &SharedString) -> bool {
        self.folded.contains(title)
    }

    pub(super) fn press_title(&mut self, title: &SharedString, id: Option<&SharedString>, cx: &mut Context<Self>) {
        match id {
            Some(id) if self.picked != *id => {
                self.pick(id, cx);
                self.set_folded(title, false, cx);
            }
            _ => self.set_folded(title, !self.is_folded(title), cx),
        }
    }

    pub(super) fn set_folded(&mut self, title: &SharedString, folded: bool, cx: &mut Context<Self>) {
        if self.is_folded(title) == folded {
            return;
        }
        if folded {
            self.folded.push(title.clone());
        } else {
            self.folded.retain(|one| one != title);
        }
        if !self.folds.iter().any(|(one, _)| one == title) {
            self.folds.push((title.clone(), Tween::new(flag(folded))));
        }
        for (one, open) in &mut self.folds {
            if one == title {
                open.aim(flag(!folded), cx);
            }
        }
        cx.notify();
    }

    pub(super) fn open(&self, title: &SharedString, window: &Window, cx: &App) -> f32 {
        self.folds.iter().find(|(one, _)| one == title).map_or(1.0, |(_, open)| open.now(window, cx))
    }

    pub(super) fn settle(&mut self, sections: &[NavSection], foot: &[NavItem], cx: &App) {
        let Some(spot) = spot(sections, foot, self) else {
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
        if std::mem::take(&mut self.wanted) && !spot.in_foot {
            self.reveal(spot.at);
        }
    }

    pub(super) fn pill(&self, window: &Window, cx: &App) -> Option<Pill> {
        self.settled.then(|| Pill { at: self.at.now(window, cx), inside: self.inside.now(window, cx), in_foot: self.in_foot.now(window, cx) })
    }

    pub(super) fn show(&mut self, cx: &mut Context<Self>) {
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
