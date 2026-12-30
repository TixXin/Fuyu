mod glide;
mod matching;
mod persist;
mod slots;

use std::rc::Rc;

use app_kit::{
    Lang, Theme,
    context_menu::{MenuGroup, MenuItem, MenuSpec},
};
use gpui::{App, Bounds, Context, DisplayId, Pixels, PlatformDisplay, SharedString, Size, Window, WindowBounds, point, px, size};
use serde::Deserialize;

use super::FreshSettings;
use crate::Word;

pub(super) use glide::Heading;

pub(super) const LEAST: (f32, f32) = (600.0, 420.0);
const USUAL: (f32, f32) = (1120.0, 760.0);
const BUILT_IN: [(Word, (f32, f32)); 4] = [
    (Word::SizeSmall, (840.0, 580.0)),
    (Word::SizeUsual, USUAL),
    (Word::SizeLarge, (1360.0, 900.0)),
    (Word::SizeHuge, (1600.0, 1000.0)),
];
const MOST: usize = 8;
const SHARE: Dimensions = (0.8, 0.9);
const NEAR: f32 = 1.0;
const TO: &str = "to ";
const STAY: &str = "stay";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(super) struct Spot {
    at: (f32, f32),
    screen: String,
    #[serde(default)]
    offset: Option<(f32, f32)>,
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
    slots: slots::Slots,
    opened: Geometry,
    changed: Geometry,
    remember_here: bool,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            last: None, saved: Vec::new(), stay: true, spot: None,
            record: persist::Record::default(), opened: Geometry::default(), changed: Geometry::default(),
            slots: slots::Slots::default(),
            remember_here: false,
        }
    }
}

fn same(one: (f32, f32), other: (f32, f32)) -> bool {
    (one.0 - other.0).abs() <= NEAR && (one.1 - other.1).abs() <= NEAR
}

fn shown((wide, high): (f32, f32)) -> SharedString {
    format!("{wide} × {high}").into()
}

fn key(before: &str, (wide, high): (f32, f32)) -> SharedString {
    format!("{before}{wide} {high}").into()
}

fn read(sides: &str) -> Option<(f32, f32)> {
    let (wide, high) = sides.split_once(' ')?;
    Some((wide.parse().ok()?, high.parse().ok()?))
}

fn sides(size: Size<Pixels>) -> (f32, f32) {
    (f32::from(size.width).round(), f32::from(size.height).round())
}

fn room(area: Bounds<Pixels>) -> Dimensions {
    (area.size.width.into(), area.size.height.into())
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

fn suited(room: Dimensions) -> Dimensions {
    let within = (room.0 * SHARE.0, room.1 * SHARE.1);
    let largest = BUILT_IN.iter().rev().find(|(_, one)| fits(*one, Some(within)));
    largest.unwrap_or(&BUILT_IN[0]).1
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
    fn on(display: &Rc<dyn PlatformDisplay>, bounds: Bounds<Pixels>) -> Option<Self> {
        Some(Self::within(display.bounds(), bounds, name(display)?)).filter(Self::valid)
    }

    fn within(screen: Bounds<Pixels>, bounds: Bounds<Pixels>, name: String) -> Self {
        let (at, ground) = (origin(bounds), origin(screen));
        Self { at, screen: name, offset: Some((at.0 - ground.0, at.1 - ground.1)) }
    }

    fn place(&self, screen: Bounds<Pixels>) -> (f32, f32) {
        let ground = origin(screen);
        self.offset.map_or(self.at, |(x, y)| (ground.0 + x, ground.1 + y))
    }

    fn valid(&self) -> bool {
        let offset = self.offset.unwrap_or_default();
        [self.at.0, self.at.1, offset.0, offset.1].into_iter().all(f32::is_finite) && !self.screen.is_empty()
    }
}

impl Geometry {
    fn sample(window: &Window, cx: &App, stay: bool) -> Self {
        let WindowBounds::Windowed(bounds) = window.window_bounds() else { return Self::default() };
        let last = sides(bounds.size);
        if !valid(last) {
            return Self::default();
        }
        let spot = window.display(cx).filter(|_| stay).and_then(|display| Spot::on(&display, bounds));
        Self { last: Some(last), spot }
    }
}

impl Sizes {
    pub(super) fn opened(&mut self, window: &Window, cx: &App) {
        self.opened = Geometry::sample(window, cx, self.stay);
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

    pub(super) fn finish_heading(&mut self, to: Bounds<Pixels>, spot: Option<Spot>) {
        let last = sides(to.size);
        if !valid(last) {
            return;
        }
        self.observed(Geometry { last: Some(last), spot: spot.filter(|_| self.stay) });
    }

    pub(super) fn first(&self, cx: &App) -> (Bounds<Pixels>, Option<DisplayId>) {
        let spot = self.spot.as_ref().filter(|spot| self.stay && spot.valid());
        let there = spot.and_then(|spot| {
            let screen = cx.displays().into_iter().find(|display| name(display).as_ref() == Some(&spot.screen))?;
            Some((spot.place(screen.bounds()), screen))
        });
        let screen = there.as_ref().map(|(_, screen)| screen.clone()).or_else(|| cx.primary_display());
        let room = screen.map(|screen| sides(screen.visible_bounds().size));
        let (mut wide, mut high) = self.last.filter(|size| valid(*size)).unwrap_or_else(|| room.map_or(USUAL, suited));
        if let Some(room) = room {
            (wide, high) = (wide.min(room.0), high.min(room.1));
        }
        let size = size(px(wide.max(LEAST.0)), px(high.max(LEAST.1)));
        match there {
            Some(((x, y), screen)) => (kept_in(screen.visible_bounds(), Bounds::new(point(px(x), px(y)), size)), Some(screen.id())),
            None => (Bounds::centered(None, size, cx), None),
        }
    }

    fn targets(&self, new: Option<Dimensions>, lang: Lang) -> Vec<MenuGroup> {
        let verified = self.verified_slots();
        let items = self.saved.iter().enumerate().map(|(at, &old)| {
            let action = if new.is_some() { "replace-slot" } else { "drop-slot" };
            let id = self.slots.target(action, at, old);
            let item = MenuItem::new(id, slots::label(at, old, new, lang));
            if !verified {
                item.disabled(true).hint(Word::SizeChanged.shared(lang))
            } else if new.is_some() {
                item.danger()
            } else {
                item.icon("trash-2").danger()
            }
        });
        vec![MenuGroup::new(items.collect())]
    }

    fn save_item(&self, now: Dimensions, listed: Option<Dimensions>, full: bool, lang: Lang) -> MenuItem {
        let save = MenuItem::new(self.slots.id("save"), Word::SizeSave.shared(lang)).note(shown(listed.unwrap_or(now)));
        let reason = if full {
            Word::SizeFull
        } else if !self.record.readable() || !valid(now) {
            Word::ReadFailed
        } else if self.slots.saving {
            Word::BarSaving
        } else if listed.is_some() {
            Word::SizeListed
        } else if self.saved.len() > MOST {
            Word::SizeOverLimit
        } else if self.saved.len() == MOST {
            return MenuItem::new("replace", Word::SizeReplace.shared(lang))
                .hint(Word::SizeLimit.text(lang).replace("{}", &shown(now)))
                .inside(self.targets(Some(now), lang));
        } else {
            return save;
        };
        save.disabled(true).hint(reason.shared(lang))
    }

    fn menu(&self, now: Dimensions, room: Option<Dimensions>, is_full: bool, lang: Lang) -> MenuSpec {
        let current = self.current(now, is_full);
        let checked = |index| current.is_some_and(|item| item.index == index);
        let to = |index, label: SharedString, sides: Dimensions| {
            let made = MenuItem::new(key(TO, sides), label).checked(checked(index));
            if is_full {
                made.disabled(true)
            } else if !fits(sides, room) {
                made.disabled(true).hint(Word::SizeTooBig.shared(lang))
            } else {
                made
            }
        };
        let built_in = BUILT_IN.into_iter().enumerate().map(|(index, (word, sides))| {
            to(index, word.shared(lang), sides).note(shown(sides))
        });
        let mut groups = vec![MenuGroup::new(built_in.collect())];
        if !self.saved.is_empty() {
            let saved = self.saved.iter().enumerate().map(|(at, &sides)| {
                let index = BUILT_IN.len() + at;
                if self.duplicate(sides) {
                    let label = format!("{} · {}", slots::label(at, sides, None, lang), Word::SizeCopy.text(lang));
                    return MenuItem::new(self.slots.target("duplicate", at, sides), label)
                        .checked(checked(index)).disabled(true);
                }
                to(index, shown(sides), sides)
            });
            groups.push(MenuGroup::titled(Word::SizeMine.shared(lang), saved.collect()));
        }
        let mut last = vec![self.save_item(now, current.map(|item| item.size), is_full, lang)];
        if !self.saved.is_empty() {
            last.push(MenuItem::new("drop", Word::SizeDrop.shared(lang))
                .disabled(self.slots.saving).inside(self.targets(None, lang)));
        }
        if !self.slots.saving && let Some(undo) = &self.slots.undo {
            let (word, object) = undo.description(lang);
            last.push(MenuItem::new(self.slots.id("undo"), word.shared(lang)).hint(object));
        }
        groups.push(MenuGroup::new(last));
        groups.push(MenuGroup::new(vec![MenuItem::new(STAY, Word::SizeStay.shared(lang)).checked(self.stay).stays()]));
        MenuSpec::new(Word::SizeName.shared(lang), groups)
    }
}

impl FreshSettings {
    pub(super) fn size_menu(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> MenuSpec {
        if !self.sizes.slots.focus.as_ref().is_some_and(|focus| focus.is_focused(window)) {
            let now = sides(self.stands(window).size);
            self.sizes.slots.open(&self.sizes.saved, now, &self.sizes.record);
            cx.defer_in(window, |this, window, cx| {
                this.sizes.slots.focus = window.focused(cx);
            });
        }
        let room = window.display(cx).map(|display| room(display.visible_bounds()));
        self.sizes.menu(self.sizes.slots.now, room, window.is_fullscreen(), lang)
    }

    pub(super) fn size_tip(&self, lang: Lang, window: &Window) -> SharedString {
        let now = sides(self.stands(window).size);
        let full = window.is_fullscreen();
        let actual = format!("{} · {}", Word::SizeName.text(lang), shown(now));
        let title = match self.sizes.current(now, full) {
            Some(item) => {
                let word = BUILT_IN.get(item.index).map_or(Word::SizeMine, |(word, _)| *word);
                let title = format!("{} · {}", word.text(lang), shown(item.size));
                if item.size == now { title } else { format!("{actual}\n{title}") }
            }
            None => actual,
        };
        let help = if full { Word::SizeFull } else { Word::SizeMore };
        format!("{title}\n{}", help.text(lang)).into()
    }

    pub(super) fn next_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_fullscreen() {
            return;
        }
        let area = window.display(cx).map(|display| display.visible_bounds());
        let now = self.stands(window);
        if let Some(next) = self.sizes.after(sides(now.size), area.map(room)) {
            self.glide_to(hung(now, next, area), window, cx);
        }
    }

    pub(super) fn size_picked(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = id.strip_prefix(TO).and_then(read) {
            let area = window.display(cx).map(|display| display.visible_bounds());
            if !window.is_fullscreen() && self.sizes.can_pick(to) && fits(to, area.map(room)) {
                self.glide_to(moved(self.stands(window), to, area), window, cx);
            }
        } else if id == STAY {
            self.toggle_stay(window, cx);
            cx.notify();
        } else {
            let now = sides(self.stands(window).size);
            match self.sizes.change(id, now, window.is_fullscreen()) {
                Ok(change) => self.save_sizes(change, window, cx),
                Err(reason) => self.say_problem(Word::SizeNotSaved, reason.text(Theme::of(cx).lang), cx),
            }
        }
    }

    pub(super) fn sized(&mut self, window: &Window, cx: &App) {
        if window.is_fullscreen() {
            self.heading = None;
        }
        if self.heading.is_none() {
            self.sizes.observed(Geometry::sample(window, cx, self.sizes.stay));
        }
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
        let folder = tempfile::tempdir().unwrap();
        let kept = app_kernel::Preferences::open(folder.path().join("settings.json")).0;
        kept.set(crate::fresh::SIZES, &serde_json::json!({"saved":[[900,700]]})).unwrap();
        let mut sizes = Sizes::load(&kept);
        let now = (903.0, 640.0);
        sizes.slots.open(&sizes.saved, now, &sizes.record);
        let menu = sizes.menu(now, None, false, Lang::Zh);
        assert_eq!(labels(&menu, 1), [("to 900 700".to_owned(), false, false)]);
        assert!(!menu.groups[2].items[0].disabled);
        assert!(!menu.groups[2].items[1].inside[0].items[0].disabled);
        assert_eq!(menu.groups[2].items[1].inside[0].items[0].label, "第 1 档 · 900 × 700");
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
        let area = Bounds::new(point(px(0.), px(0.)), size(px(839.75), px(580.)));
        assert_eq!(sizes.after(USUAL, Some(room(area))), None);
    }

    #[test]
    fn going_round_keeps_the_corner_with_the_button_in_place() {
        let at = |x: f32, y: f32, wide: f32, high: f32| Bounds::new(point(px(x), px(y)), size(px(wide), px(high)));
        let screen = Some(at(0.0, 30.0, 1500.0, 900.0));
        assert_eq!(hung(at(500.0, 100.0, 900.0, 600.0), (1000.0, 700.0), screen), at(400.0, 100.0, 1000.0, 700.0));
        assert_eq!(hung(at(100.0, 400.0, 600.0, 400.0), (1000.0, 700.0), screen), at(0.0, 230.0, 1000.0, 700.0));
    }

    #[test]
    fn a_window_comes_back_to_the_same_place_on_a_screen_that_moved() {
        let at = |x: f32, y: f32, wide: f32, high: f32| Bounds::new(point(px(x), px(y)), size(px(wide), px(high)));
        let left = Spot::within(at(-1920.0, 0.0, 1920.0, 1080.0), at(-1800.0, 90.0, 900.0, 600.0), "two".into());
        assert_eq!((left.at, left.offset), ((-1800.0, 90.0), Some((120.0, 90.0))));
        assert_eq!(left.place(at(1500.0, 200.0, 1920.0, 1080.0)), (1620.0, 290.0));
        let old: Spot = serde_json::from_value(serde_json::json!({"at":[-1800,90],"screen":"two"})).unwrap();
        assert!(old.valid());
        assert_eq!(old.place(at(1500.0, 200.0, 1920.0, 1080.0)), (-1800.0, 90.0));
        assert!(!Spot { offset: Some((f32::NAN, 0.0)), ..old }.valid());
    }

    #[test]
    fn a_window_never_sized_takes_the_largest_size_with_room_around_it() {
        for (room, expected) in [
            ((1366.0, 728.0), (840.0, 580.0)),
            ((1440.0, 875.0), USUAL),
            ((1920.0, 1040.0), (1360.0, 900.0)),
            ((2560.0, 1400.0), (1600.0, 1000.0)),
            ((800.0, 560.0), (840.0, 580.0)),
        ] {
            assert_eq!(suited(room), expected);
        }
    }

    #[test]
    fn a_window_grows_around_its_middle_but_stays_on_the_screen() {
        let at = |x: f32, y: f32, wide: f32, high: f32| Bounds::new(point(px(x), px(y)), size(px(wide), px(high)));
        let screen = Some(at(0.0, 30.0, 1500.0, 900.0));
        assert_eq!(moved(at(400.0, 200.0, 600.0, 400.0), (800.0, 600.0), screen), at(300.0, 100.0, 800.0, 600.0));
        assert_eq!(moved(at(900.0, 40.0, 600.0, 400.0), (800.0, 600.0), screen), at(700.0, 30.0, 800.0, 600.0));
    }
}
