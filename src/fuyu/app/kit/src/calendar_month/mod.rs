mod day;
mod reveal;

use std::{collections::HashMap, rc::Rc, time::Duration};

use gpui::{AnimationExt, AnyElement, App, Entity, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, relative, transparent_black};
use jiff::tz::TimeZone;

use crate::{reach::Reached, button::{Button, ButtonStyle}, control::{Choose, Cut, Edged, FADED, Lettered, Ring, Tip, by_keyboard, even_digits}, live::{now_ms, wake_in}, theme::{lively, Paint, Radius, Size, Theme, Tone, unit}, words::{Lang, Word}};

pub use day::{Day, Month, WeekStart};

const WEEK: f32 = 22.0;
const DOT: f32 = 4.0;
const DOTS: usize = 4;
const CORNER: f32 = 9.0;
const SPILL: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayMark {
    Rest,
    Work,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayNote {
    pub day: Day,
    pub text: SharedString,
    pub paint: Paint,
    pub mark: Option<DayMark>,
    pub dots: Vec<Paint>,
    pub hint: SharedString,
}

impl DayNote {
    pub fn new(day: Day, text: impl Into<SharedString>) -> Self {
        Self { day, text: text.into(), paint: Tone::Dim.into(), mark: None, dots: Vec::new(), hint: SharedString::default() }
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn mark(mut self, mark: DayMark) -> Self {
        self.mark = Some(mark);
        self
    }

    pub fn dots(mut self, dots: impl IntoIterator<Item = Paint>) -> Self {
        self.dots = dots.into_iter().collect();
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = hint.into();
        self
    }
}

#[derive(IntoElement)]
pub struct CalendarMonth {
    id: gpui::ElementId,
    name: SharedString,
    month: Option<Month>,
    selected: Option<Day>,
    today: Option<Day>,
    notes: Vec<DayNote>,
    start: WeekStart,
    weeks: bool,
    compact: bool,
    from: Option<Day>,
    until: Option<Day>,
    on_pick: Option<Choose<Day>>,
    on_turn: Option<Choose<Month>>,
}

struct Shown {
    given: Month,
    selected: Option<Day>,
    month: Month,
    cursor: Option<Day>,
    turns: usize,
    view: reveal::View,
}

#[derive(Clone)]
struct Hand {
    state: Entity<Shown>,
    from: Option<Day>,
    until: Option<Day>,
    on_pick: Option<Choose<Day>>,
    on_turn: Option<Choose<Month>>,
}

impl Hand {
    fn open(&self, day: Day) -> bool {
        self.from.is_none_or(|from| day >= from) && self.until.is_none_or(|until| day <= until)
    }

    fn within(&self, month: Month) -> bool {
        self.from.is_none_or(|from| month >= Month::of(from)) && self.until.is_none_or(|until| month <= Month::of(until))
    }

    fn go(&self, day: Day, window: &mut Window, cx: &mut App) -> bool {
        let month = Month::of(day);
        if !self.within(month) {
            return false;
        }
        let turned = self.state.update(cx, |state, cx| {
            let turned = state.month != month;
            state.cursor = Some(day);
            state.month = month;
            state.turns += usize::from(turned);
            if turned {
                state.view = reveal::View::default();
            }
            cx.notify();
            turned
        });
        if let (true, Some(on_turn)) = (turned, &self.on_turn) {
            on_turn(month, window, cx);
        }
        true
    }

    fn turn(&self, months: i32, cursor: Day, window: &mut Window, cx: &mut App) {
        if let Some(month) = self.state.read(cx).month.plus(months) {
            self.go(month.on(cursor.day()), window, cx);
        }
    }

    fn pick(&self, day: Day, window: &mut Window, cx: &mut App) {
        if self.open(day)
            && self.go(day, window, cx)
            && let Some(on_pick) = &self.on_pick
        {
            on_pick(day, window, cx);
        }
    }

    pub(super) fn cursor_now(&self, fallback: Day, cx: &App) -> Day {
        let state = self.state.read(cx);
        state.cursor.filter(|day| state.month.has(*day)).unwrap_or(fallback)
    }
}

pub(crate) fn moved(key: &str, day: Day, start: WeekStart) -> Option<Day> {
    let along = day.since_start(start);
    day.plus(match key {
        "left" => -1,
        "right" => 1,
        "up" => -7,
        "down" => 7,
        "home" => -along,
        "end" => 6 - along,
        _ => return None,
    })
}

struct Cell<'a> {
    day: Day,
    note: Option<&'a DayNote>,
    inside: bool,
    today: bool,
    selected: bool,
    open: bool,
    ringed: bool,
    cursor: bool,
    compact: bool,
}

impl Cell<'_> {
    fn said(&self, lang: Lang) -> SharedString {
        let mut words = vec![self.day.said(lang)];
        if self.today {
            words.push(Word::Today.text(lang).to_owned());
        }
        if let Some(note) = self.note {
            words.extend(note.mark.map(|mark| spoken(mark).text(lang).to_owned()));
            words.extend([&note.text, &note.hint].into_iter().filter(|text| !text.is_empty()).map(ToString::to_string));
        }
        words.join(if lang == Lang::Zh { "，" } else { ", " }).into()
    }

    fn hint(&self, lang: Lang) -> SharedString {
        let Some(note) = self.note.filter(|note| note.mark.is_some() || !note.hint.is_empty()) else {
            return SharedString::default();
        };
        let mark = note.mark.map(|mark| spoken(mark).shared(lang));
        let words: Vec<_> = mark.into_iter().chain([note.text.clone(), note.hint.clone()]).filter(|text| !text.is_empty()).collect();
        words.join(" · ").into()
    }

    fn draw(self, theme: &Rc<Theme>, hand: &Hand, active: bool) -> AnyElement {
        let colors = theme.colors;
        let on = |color: Hsla| if self.selected { colors.on_accent } else { color };
        let number = if self.today { colors.accent } else if theme.contrast && !self.inside { colors.faint } else if self.day.weekend() { colors.dim } else { colors.text };
        let hint = self.hint(theme.lang);
        let corner = self.note.and_then(|note| note.mark).map(|mark| {
            let (word, tone) = match mark {
                DayMark::Rest => (Word::RestShort, Tone::Good),
                DayMark::Work => (Word::WorkShort, Tone::Warn),
            };
            let size = unit(CORNER * theme.font_scale);
            div().absolute().top(unit(1.0)).left(relative(0.5)).ml(size).whitespace_nowrap().text_size(size).line_height(size).font_weight(FontWeight::SEMIBOLD).text_color(on(theme.tone(tone))).child(word.shared(theme.lang))
        });
        let dots = div().h(unit(DOT)).flex().justify_center().gap(unit(2.0)).children(self.note.into_iter().flat_map(|note| note.dots.iter().take(DOTS)).map(|paint| div().size(unit(DOT)).rounded_full().bg(on(theme.paint(*paint)))));
        let text = (!self.compact).then(|| {
            div().mx(unit(-SPILL)).h(theme.line_height(Size::Xs)).text_center().sized(theme, Size::Xs).children(self.note.map(|note| div().w_full().cut().text_color(on(theme.paint(note.paint))).child(note.text.clone())))
        });
        let face = div()
            .relative()
            .w_full()
            .py(unit(2.0))
            .rounded(theme.radius(Radius::Small))
            .border(unit(1.0))
            .border_color(if self.today && !self.selected { colors.accent } else { transparent_black() })
            .when(self.selected, |made| made.bg(colors.accent))
            .when(!self.selected && self.open, |made| made.group_hover("day", move |style| style.bg(colors.hover).edged(colors.edge_over)))
            .child(div().text_center().whitespace_nowrap().sized(theme, Size::M).text_color(on(number)).when(self.today || self.selected, |made| made.font_weight(FontWeight::SEMIBOLD)).child(self.day.day().to_string()))
            .children(text)
            .child(dots)
            .children(corner);
        let (day, hand) = (self.day, hand.clone());
        div()
            .id(SharedString::from(day.to_string()))
            .group("day")
            .role(Role::GridCell)
            .aria_label(self.said(theme.lang))
            .aria_selected(self.selected)
            .aria_disabled(!self.open)
            .when(self.cursor, |made| made.aria_active_descendant())
            .flex_1()
            .min_w_0()
            .p(unit(1.0))
            .rounded(theme.radius(Radius::Medium))
            .ring_when(self.ringed, theme)
            .when(!self.open || (!self.inside && !theme.contrast), |made| made.opacity(FADED))
            .child(face)
            .when(active && self.open, |made| {
                made.cursor_pointer().on_activate(move |_, window, cx| {
                    cx.stop_propagation();
                    hand.pick(day, window, cx);
                })
            })
            .tip(hint, theme)
            .into_any_element()
    }
}

fn spoken(mark: DayMark) -> Word {
    match mark {
        DayMark::Rest => Word::DayRest,
        DayMark::Work => Word::DayWork,
    }
}

impl CalendarMonth {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            month: None,
            selected: None,
            today: None,
            notes: Vec::new(),
            start: WeekStart::Monday,
            weeks: false,
            compact: false,
            from: None,
            until: None,
            on_pick: None,
            on_turn: None,
        }
    }

    pub fn month(mut self, month: Month) -> Self {
        self.month = Some(month);
        self
    }

    pub fn selected(mut self, selected: Option<Day>) -> Self {
        self.selected = selected;
        self
    }

    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    pub fn notes(mut self, notes: impl IntoIterator<Item = DayNote>) -> Self {
        self.notes = notes.into_iter().collect();
        self
    }

    pub fn week_start(mut self, start: WeekStart) -> Self {
        self.start = start;
        self
    }

    pub fn weeks(mut self, weeks: bool) -> Self {
        self.weeks = weeks;
        self
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn between(mut self, from: Option<Day>, until: Option<Day>) -> Self {
        self.from = from;
        self.until = until;
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(Day, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }

    pub fn on_turn(mut self, turn: impl Fn(Month, &mut Window, &mut App) + 'static) -> Self {
        self.on_turn = Some(Rc::new(turn));
        self
    }
}

fn today(id: &gpui::ElementId, theme: &Theme, active: bool, window: &mut Window, cx: &mut App) -> Day {
    let local = window.use_keyed_state("zone", cx, |_, _| TimeZone::system()).read(cx).clone();
    let zone = theme.zone.as_deref().filter(|zone| !zone.is_empty()).and_then(|zone| TimeZone::get(zone).ok()).unwrap_or(local);
    let (today, left) = Day::now(now_ms(cx), &zone);
    wake_in((id.clone(), "midnight"), active.then(|| Duration::from_millis(left)), window, cx);
    today
}

fn header(month: Month, home: bool, now: Day, cursor: Day, hand: &Hand, theme: &Theme) -> impl IntoElement {
    let lang = theme.lang;
    let arrow = |id: &'static str, icon: &'static str, word: Word, months: i32| {
        let to = month.plus(months).filter(|to| hand.within(*to));
        let hand = hand.clone();
        Button::icon_only(id, icon, word.shared(lang)).style(ButtonStyle::Ghost).size(Size::S).repeats().disabled(to.is_none()).on_press(move |window, cx| hand.turn(months, cursor, window, cx))
    };
    let back = hand.clone();
    div()
        .flex()
        .items_center()
        .gap(unit(2.0))
        .pb(theme.space(Size::Xs))
        .child(div().id("title").role(Role::Heading).aria_label(month.title(lang)).flex_1().min_w_0().cut().pl(unit(6.0)).font_weight(FontWeight::SEMIBOLD).child(month.title(lang)))
        .when(!home && hand.within(Month::of(now)), |made| {
            made.child(Button::new("today", Word::Today.shared(lang)).style(ButtonStyle::Ghost).size(Size::S).on_press(move |window, cx| {
                back.go(now, window, cx);
            }))
        })
        .child(arrow("before", "chevron-left", Word::MonthBefore, -1))
        .child(arrow("after", "chevron-right", Word::MonthAfter, 1))
}

impl RenderOnce for CalendarMonth {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let active = lively(cx) && !crate::shortcut::is_measuring(window, cx);
        let now = self.today.unwrap_or_else(|| today(&self.id, &theme, active, window, cx));
        let given = self.month.unwrap_or_else(|| Month::of(self.selected.unwrap_or(now)));
        let state = window.use_keyed_state((self.id.clone(), "shown"), cx, |_, _| Shown {
            given,
            selected: self.selected,
            month: given,
            cursor: None,
            turns: 0,
            view: reveal::View::default(),
        });
        state.update(cx, |state, _| {
            if state.given != given {
                if state.month != given {
                    state.turns += 1;
                    state.month = given;
                    state.cursor = None;
                    state.view = reveal::View::default();
                }
                state.given = given;
            }
            if state.selected != self.selected {
                state.selected = self.selected;
                if self.selected.is_none() || self.selected != state.cursor {
                    state.cursor = None;
                    state.view = reveal::View::default();
                }
            }
        });
        let (month, cursor, turns) = {
            let state = state.read(cx);
            (state.month, state.cursor, state.turns)
        };
        let cursor = [cursor, self.selected, Some(now)].into_iter().flatten().find(|day| month.has(*day)).unwrap_or_else(|| month.first());
        let hand = Hand { state, from: self.from, until: self.until, on_pick: self.on_pick, on_turn: self.on_turn };
        let focus = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let focused = active && focus.is_focused(window);
        let ringed = active && by_keyboard(&focus, window);
        let target = reveal::Target::default();
        let notes: HashMap<Day, &DayNote> = self.notes.iter().map(|note| (note.day, note)).collect();
        let days = month.days(self.start);
        let side = |text: String| div().flex_none().w(unit(WEEK)).text_center().text_color(theme.colors.faint).child(text);
        let names = div()
            .id("names")
            .role(Role::Row)
            .flex()
            .py(unit(2.0))
            .sized(&theme, Size::Xs)
            .text_color(theme.colors.faint)
            .when(self.weeks, |made| made.child(side(Word::WeekShort.text(theme.lang).to_owned())))
            .children(days.iter().take(7).enumerate().map(|(at, day)| {
                let name = day.map(|day| day.weekday(theme.lang)).unwrap_or_default();
                div().id(("name", at)).role(Role::ColumnHeader).aria_label(name.clone()).flex_1().min_w_0().text_center().overflow_hidden().whitespace_nowrap().child(name)
            }));
        let rows = days.as_chunks::<7>().0.iter().enumerate().map(|(row, week)| {
            let number = week.iter().flatten().find(|day| day.since_start(WeekStart::Monday) == 3).map(|day| day.week());
            div()
                .id(("week", row))
                .role(Role::Row)
                .flex()
                .items_center()
                .when(self.weeks, |made| {
                    let said = number.map(|number| theme.lang.week_number(number)).unwrap_or_default();
                    made.child(side(number.map(|number| number.to_string()).unwrap_or_default()).id("number").role(Role::RowHeader).aria_label(said).sized(&theme, Size::Xs))
                })
                .children(week.iter().map(|day| match day {
                    None => div().flex_1().into_any_element(),
                    Some(day) => {
                        let on = *day == cursor;
                        let cell = Cell { day: *day, note: notes.get(day).copied(), inside: month.has(*day), today: *day == now, selected: Some(*day) == self.selected, open: hand.open(*day), ringed: ringed && on, cursor: focused && on, compact: self.compact }.draw(&theme, &hand, active);
                        if on && focused { target.measure(cell) } else { cell }
                    }
                }))
        });
        let body = div().flex().flex_col().children(rows);
        let body = if turns == 0 { body.into_any_element() } else { body.with_animation(("turned", turns), theme.motion.enter(), |body, at| body.opacity(0.3 + 0.7 * at)).into_any_element() };
        let body = target.rows(body);
        let (keys, start) = (hand.clone(), self.start);
        let held = focus.clone();
        let grid = div()
            .id("grid")
            .role(Role::Grid)
            .aria_label(self.name)
            .aria_row_count(6)
            .aria_column_count(7)
            .track_focus(&focus.tab_stop(active))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let mods = event.keystroke.modifiers;
                if !active || !held.is_focused(window) || event.prefer_character_input || mods.control || mods.alt || mods.platform {
                    return;
                }
                let current = keys.cursor_now(cursor, cx);
                let months = if mods.shift { 12 } else { 1 };
                match event.keystroke.key.as_str() {
                    "pageup" => keys.turn(-months, current, window, cx),
                    "pagedown" => keys.turn(months, current, window, cx),
                    "enter" | "space" => {
                        if !event.is_held {
                            keys.confirm(current, window, cx);
                        }
                    }
                    key => match moved(key, current, start) {
                        Some(day) => {
                            keys.go(day, window, cx);
                        }
                        None => return,
                    },
                }
                cx.stop_propagation();
            })
            .child(names)
            .child(body);
        let whole = div()
            .id(self.id)
            .w_full()
            .min_w_0()
            .when(self.compact, |made| made.max_w(unit(252.0 * theme.font_scale.max(1.0))))
            .font_features(even_digits())
            .child(header(month, month.has(now), now, cursor, &hand, &theme))
            .child(grid);
        if active { target.frame(whole.into_any_element(), hand.state, cursor, self.weeks).into_any_element() } else { whole.into_any_element() }
    }
}

#[cfg(test)]
mod tests;
