mod persist;

use std::rc::Rc;

use app_kit::{
    Lang, Tween,
    context_menu::{MenuGroup, MenuItem, MenuSpec},
};
use gpui::{App, Bounds, Context, DisplayId, Pixels, PlatformDisplay, SharedString, Size, Window, WindowBounds, point, px, size};
use serde::Deserialize;

use super::FreshSettings;
use crate::Word;

pub(super) const LEAST: (f32, f32) = (600.0, 420.0);
const USUAL: (f32, f32) = (1120.0, 760.0);
const BUILT_IN: [(Word, (f32, f32)); 4] = [
    (Word::SizeSmall, (840.0, 580.0)),
    (Word::SizeUsual, USUAL),
    (Word::SizeLarge, (1360.0, 900.0)),
    (Word::SizeHuge, (1600.0, 1000.0)),
];
const MOST: usize = 8;
const NEAR: f32 = 1.0;
const TO: &str = "to ";
const DROP: &str = "drop ";
const SAVE: &str = "save";
const STAY: &str = "stay";

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Spot {
    at: (f32, f32),
    screen: String,
}

type Dimensions = (f32, f32);

#[derive(Default)]
struct Geometry {
    last: Option<Dimensions>,
    spot: Option<Spot>,
}

pub(super) struct Sizes {
    last: Option<Dimensions>,
    saved: Vec<Dimensions>,
    stay: bool,
    spot: Option<Spot>,
    record: persist::Record,
    opened: Geometry,
    changed: Geometry,
    remember_here: bool,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            last: None, saved: Vec::new(), stay: true, spot: None,
            record: persist::Record::default(), opened: Geometry::default(), changed: Geometry::default(),
            remember_here: false,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Stretch {
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    along: Tween,
}

fn same(one: (f32, f32), other: (f32, f32)) -> bool {
    (one.0 - other.0).abs() <= NEAR && (one.1 - other.1).abs() <= NEAR
}

fn shown((wide, high): (f32, f32)) -> SharedString {
    format!("{wide:.0} × {high:.0}").into()
}

fn key(before: &str, (wide, high): (f32, f32)) -> SharedString {
    format!("{before}{wide:.0} {high:.0}").into()
}

fn read(sides: &str) -> Option<(f32, f32)> {
    let (wide, high) = sides.split_once(' ')?;
    Some((wide.parse().ok()?, high.parse().ok()?))
}

fn sides(size: Size<Pixels>) -> (f32, f32) {
    (f32::from(size.width).round(), f32::from(size.height).round())
}

fn kept_in(area: Bounds<Pixels>, mut bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let (at, size) = (&mut bounds.origin, bounds.size);
    at.x = at.x.min(area.right() - size.width).max(area.left());
    at.y = at.y.min(area.bottom() - size.height).max(area.top());
    bounds
}

fn moved(now: Bounds<Pixels>, to: (f32, f32), area: Option<Bounds<Pixels>>) -> Bounds<Pixels> {
    let size = size(px(to.0), px(to.1));
    let bounds = Bounds::new(now.center() - point(size.width / 2.0, size.height / 2.0), size);
    area.map_or(bounds, |area| kept_in(area, bounds))
}

fn hung(now: Bounds<Pixels>, to: (f32, f32), area: Option<Bounds<Pixels>>) -> Bounds<Pixels> {
    let size = size(px(to.0), px(to.1));
    let bounds = Bounds::new(point(now.right() - size.width, now.top()), size);
    area.map_or(bounds, |area| kept_in(area, bounds))
}

fn fits((wide, high): (f32, f32), room: Option<(f32, f32)>) -> bool {
    room.is_none_or(|room| wide <= room.0 && high <= room.1)
}

fn name(display: &Rc<dyn PlatformDisplay>) -> Option<String> {
    display.uuid().ok().map(|id| id.to_string())
}

fn valid((wide, high): Dimensions) -> bool {
    wide.is_finite() && high.is_finite() && wide > 0.0 && high > 0.0
}

fn origin(bounds: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(bounds.origin.x).round(), f32::from(bounds.origin.y).round())
}

impl Spot {
    fn valid(&self) -> bool {
        self.at.0.is_finite() && self.at.1.is_finite() && !self.screen.is_empty()
    }
}

impl Geometry {
    fn sample(window: &Window, cx: &App, stay: bool, target: Option<Bounds<Pixels>>) -> Self {
        let WindowBounds::Windowed(bounds) = window.window_bounds() else { return Self::default() };
        let last = sides(bounds.size);
        if !valid(last) || target.is_some_and(|to| {
            last != sides(to.size) || stay && origin(bounds) != origin(to)
        }) {
            return Self::default();
        }
        let spot = if stay && let Some(screen) = window.display(cx).as_ref().and_then(name) {
            Some(Spot { at: origin(bounds), screen }).filter(Spot::valid)
        } else {
            None
        };
        Self { last: Some(last), spot }
    }
}

impl Sizes {
    pub(super) fn opened(&mut self, window: &Window, cx: &App) {
        self.opened = Geometry::sample(window, cx, self.stay, None);
    }

    fn observed(&mut self, now: Geometry) {
        if let Some(last) = now.last.filter(|size| valid(*size)) {
            let start = *self.opened.last.get_or_insert(last);
            self.changed.last = (!same(start, last)).then_some(last);
        }
        if self.stay && let Some(spot) = now.spot.filter(Spot::valid) {
            if self.remember_here {
                self.changed.spot = Some(spot);
            } else if let Some(start) = &self.opened.spot {
                let moved = start.screen != spot.screen || !same(start.at, spot.at);
                self.changed.spot = moved.then_some(spot);
            } else {
                self.opened.spot = Some(spot);
            }
        }
    }

    pub(super) fn first(&self, cx: &App) -> (Bounds<Pixels>, Option<DisplayId>) {
        let spot = self.spot.as_ref().filter(|spot| self.stay && spot.valid());
        let there = spot.and_then(|spot| {
            let screen = cx.displays().into_iter().find(|display| name(display).as_ref() == Some(&spot.screen))?;
            Some((spot.at, screen))
        });
        let (mut wide, mut high) = self.last.filter(|size| valid(*size)).unwrap_or(USUAL);
        let screen = there.as_ref().map(|(_, screen)| screen.clone()).or_else(|| cx.primary_display());
        if let Some(screen) = screen {
            let room = screen.visible_bounds().size;
            (wide, high) = (wide.min(room.width.into()), high.min(room.height.into()));
        }
        let size = size(px(wide.max(LEAST.0)), px(high.max(LEAST.1)));
        match there {
            Some(((x, y), screen)) => (kept_in(screen.visible_bounds(), Bounds::new(point(px(x), px(y)), size)), Some(screen.id())),
            None => (Bounds::centered(None, size, cx), None),
        }
    }

    fn all(&self) -> impl Iterator<Item = (f32, f32)> {
        BUILT_IN.iter().map(|(_, one)| *one).chain(self.saved.iter().copied())
    }

    fn listed(&self, sides: (f32, f32)) -> Option<(f32, f32)> {
        self.all().find(|one| same(*one, sides))
    }

    fn after(&self, now: (f32, f32), room: Option<(f32, f32)>) -> Option<(f32, f32)> {
        let all: Vec<_> = self.all().filter(|one| fits(*one, room)).collect();
        let next = match all.iter().position(|one| same(*one, now)) {
            Some(at) => at + 1,
            None => all.iter().position(|one| one.0 * one.1 > now.0 * now.1).unwrap_or_default(),
        };
        all.get(next).or_else(|| all.first()).copied().filter(|one| !same(*one, now))
    }

    fn menu(&self, now: (f32, f32), room: Option<(f32, f32)>, is_full: bool, lang: Lang) -> MenuSpec {
        let to = |label: SharedString, sides: (f32, f32)| {
            let made = MenuItem::new(key(TO, sides), label).checked(!is_full && same(now, sides));
            if is_full {
                made.disabled(true)
            } else if !fits(sides, room) {
                made.disabled(true).hint(Word::SizeTooBig.shared(lang))
            } else {
                made
            }
        };
        let built_in = BUILT_IN.map(|(word, sides)| to(word.shared(lang), sides).note(shown(sides)));
        let mut groups = vec![MenuGroup::new(built_in.into())];
        if !self.saved.is_empty() {
            let saved = self.saved.iter().map(|sides| to(shown(*sides), *sides));
            groups.push(MenuGroup::titled(Word::SizeMine.shared(lang), saved.collect()));
        }
        let listed = self.listed(now);
        let save = MenuItem::new(SAVE, Word::SizeSave.shared(lang)).note(shown(listed.unwrap_or(now)));
        let mut last = vec![if is_full {
            save.disabled(true).hint(Word::SizeFull.shared(lang))
        } else if listed.is_some() {
            save.disabled(true).hint(Word::SizeListed.shared(lang))
        } else {
            save
        }];
        if !self.saved.is_empty() {
            let drop = self.saved.iter().map(|sides| MenuItem::new(key(DROP, *sides), shown(*sides)).icon("trash-2").danger());
            let drop = vec![MenuGroup::new(drop.collect())];
            last.push(MenuItem::new("drop", Word::SizeDrop.shared(lang)).inside(drop));
        }
        groups.push(MenuGroup::new(last));
        groups.push(MenuGroup::new(vec![MenuItem::new(STAY, Word::SizeStay.shared(lang)).checked(self.stay).stays()]));
        MenuSpec::new(Word::SizeName.shared(lang), groups)
    }
}

impl FreshSettings {
    pub(super) fn size_menu(&self, lang: Lang, window: &Window, cx: &App) -> MenuSpec {
        let room = window.display(cx).map(|display| sides(display.visible_bounds().size));
        self.sizes.menu(sides(window.bounds().size), room, window.is_fullscreen(), lang)
    }

    pub(super) fn size_tip(&self, lang: Lang, window: &Window) -> SharedString {
        let now = sides(window.bounds().size);
        let word = BUILT_IN.iter().find(|(_, one)| same(*one, now)).map_or(Word::SizeName, |(word, _)| *word);
        format!("{} · {}\n{}", word.text(lang), shown(now), Word::SizeMore.text(lang)).into()
    }

    pub(super) fn next_size(&mut self, window: &Window, cx: &mut Context<Self>) {
        if window.is_fullscreen() {
            return;
        }
        let area = window.display(cx).map(|display| display.visible_bounds());
        let now = self.stretch.map_or_else(|| window.bounds(), |stretch| stretch.to);
        if let Some(next) = self.sizes.after(sides(now.size), area.map(|area| sides(area.size))) {
            self.stretch_to(hung(now, next, area), window, cx);
        }
    }

    fn stretch_to(&mut self, to: Bounds<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let mut along = Tween::new(0.0);
        along.aim(1.0, cx);
        self.stretch = Some(Stretch { from: window.bounds(), to, along });
        cx.notify();
    }

    pub(super) fn size_picked(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = id.strip_prefix(TO).and_then(read) {
            let area = window.display(cx).map(|display| display.visible_bounds());
            self.stretch_to(moved(window.bounds(), to, area), window, cx);
        } else if let Some(gone) = id.strip_prefix(DROP).and_then(read) {
            let original = self.sizes.saved.clone();
            let mut proposed = original.clone();
            proposed.retain(|one| !same(*one, gone));
            self.save_sizes(&original, proposed, window, cx);
        } else if id == SAVE {
            let now = sides(window.bounds().size);
            if self.sizes.listed(now).is_none() {
                let original = self.sizes.saved.clone();
                let mut proposed = original.clone();
                proposed.push(now);
                let extra = proposed.len().saturating_sub(MOST);
                proposed.drain(..extra);
                self.save_sizes(&original, proposed, window, cx);
            }
        } else if id == STAY {
            self.toggle_stay(window, cx);
            cx.notify();
        }
    }

    pub(super) fn stretch(&mut self, window: &mut Window, cx: &App) {
        let Some(Stretch { from, to, along }) = self.stretch else { return };
        let part = along.now(window, cx);
        let is_there = part >= 1.0;
        let between = |from: Pixels, to: Pixels| if is_there { to } else { (from + (to - from) * part).round() };
        let origin = point(between(from.origin.x, to.origin.x), between(from.origin.y, to.origin.y));
        let size = size(between(from.size.width, to.size.width), between(from.size.height, to.size.height));
        window.set_bounds(Bounds::new(origin, size), None);
        if is_there {
            self.stretch = None;
        }
    }

    pub(super) fn sized(&mut self, window: &Window, cx: &App) {
        let target = self.stretch.map(|stretch| stretch.to);
        self.sizes.observed(Geometry::sample(window, cx, self.sizes.stay, target));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(menu: &MenuSpec, group: usize) -> Vec<(String, bool, bool)> {
        let items = menu.groups[group].items.iter();
        items.map(|item| (item.id.to_string(), item.checked == Some(true), item.disabled)).collect()
    }

    #[test]
    fn the_size_now_is_ticked_and_one_that_does_not_fit_can_not_be_picked() {
        let menu = Sizes::default().menu(USUAL, Some((1500.0, 950.0)), false, Lang::Zh);
        let expected = [("to 840 580", false, false), ("to 1120 760", true, false), ("to 1360 900", false, false), ("to 1600 1000", false, true)];
        assert_eq!(labels(&menu, 0), expected.map(|(id, on, off)| (id.to_owned(), on, off)));
        assert!(menu.groups[1].items[0].disabled);
    }

    #[test]
    fn a_saved_size_is_listed_and_can_be_deleted() {
        let sizes = Sizes { saved: vec![(900.0, 700.0)], ..Sizes::default() };
        let menu = sizes.menu((903.0, 640.0), None, false, Lang::Zh);
        assert_eq!(labels(&menu, 1), [("to 900 700".to_owned(), false, false)]);
        assert!(!menu.groups[2].items[0].disabled);
        assert_eq!(menu.groups[2].items[1].inside[0].items[0].id, "drop 900 700");
        assert_eq!(read("900 700"), Some((900.0, 700.0)));
        let menu = sizes.menu((901.0, 700.0), None, false, Lang::Zh);
        assert_eq!(menu.groups[2].items[0].note, "900 × 700");
        assert_eq!(labels(&menu, 3), [("stay".to_owned(), true, false)]);
    }

    #[test]
    fn the_next_size_goes_round_and_leaves_out_what_does_not_fit() {
        let sizes = Sizes { saved: vec![(900.0, 700.0)], ..Sizes::default() };
        let mut now = USUAL;
        for expected in [(1360.0, 900.0), (900.0, 700.0), (840.0, 580.0), USUAL] {
            now = sizes.after(now, Some((1500.0, 950.0))).unwrap();
            assert_eq!(now, expected);
        }
        assert_eq!(sizes.after((1000.0, 700.0), None), Some(USUAL));
        assert_eq!(sizes.after((1700.0, 1000.0), None), Some((840.0, 580.0)));
        assert_eq!(sizes.after(USUAL, Some((500.0, 400.0))), None);
    }

    #[test]
    fn going_round_keeps_the_corner_with_the_button_in_place() {
        let at = |x: f32, y: f32, wide: f32, high: f32| Bounds::new(point(px(x), px(y)), size(px(wide), px(high)));
        let screen = Some(at(0.0, 30.0, 1500.0, 900.0));
        assert_eq!(hung(at(500.0, 100.0, 900.0, 600.0), (1000.0, 700.0), screen), at(400.0, 100.0, 1000.0, 700.0));
        assert_eq!(hung(at(100.0, 400.0, 600.0, 400.0), (1000.0, 700.0), screen), at(0.0, 230.0, 1000.0, 700.0));
    }

    #[test]
    fn a_window_grows_around_its_middle_but_stays_on_the_screen() {
        let at = |x: f32, y: f32, wide: f32, high: f32| Bounds::new(point(px(x), px(y)), size(px(wide), px(high)));
        let screen = Some(at(0.0, 30.0, 1500.0, 900.0));
        assert_eq!(moved(at(400.0, 200.0, 600.0, 400.0), (800.0, 600.0), screen), at(300.0, 100.0, 800.0, 600.0));
        assert_eq!(moved(at(900.0, 40.0, 600.0, 400.0), (800.0, 600.0), screen), at(700.0, 30.0, 800.0, 600.0));
    }
}
