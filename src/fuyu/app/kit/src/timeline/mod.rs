mod keep;
mod lay;

use std::{collections::HashSet, rc::Rc};

use gpui::{AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, ListAlignment, ListOffset, ListState, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};
use jiff::tz::TimeZone;

use crate::{reach::Reached, button::Button, control::{Cut, Draw, Edged, Lettered, Outlined, Ring, even_digits}, fit::{Tall, fitted}, empty::{Empty, EmptyKind}, live::{now_ms, wake_in}, stack::bar, text::{Span, Text}, theme::{lively, Radius, Size, Theme, Tone, unit}, time_text::{clock::{day_name, hour_minute, named}, system, watch_zone}, words::Word};

use keep::Keep;
use lay::{Item, Stage, lay, stage, wait};

#[derive(Clone, Default)]
pub struct Moment {
    pub id: SharedString,
    pub at: u64,
    pub until: Option<u64>,
    pub all_day: bool,
    pub tone: Tone,
    pub title: Vec<Span>,
    pub meta: Vec<Draw>,
    pub buttons: Vec<Draw>,
    pub inside: Option<Draw>,
    pub presses: bool,
}

impl Moment {
    pub fn new(id: impl Into<SharedString>, at: u64, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), at, title: vec![Span::new(title)], ..Self::default() }
    }

    fn name(&self) -> SharedString {
        self.title.iter().map(|span| span.text.as_ref()).collect::<String>().into()
    }
}

#[derive(Clone)]
pub struct TimelineSpec {
    pub name: SharedString,
    pub moments: Vec<Moment>,
    pub days: bool,
    pub now: bool,
    pub tallest: Option<f32>,
    pub empty: Option<Draw>,
}

impl Default for TimelineSpec {
    fn default() -> Self {
        Self { name: SharedString::default(), moments: Vec::new(), days: true, now: true, tallest: None, empty: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TimelineEvent {
    Press(SharedString),
    Open { id: SharedString, open: bool },
}

pub struct Timeline {
    spec: TimelineSpec,
    items: Vec<Item>,
    opened: HashSet<SharedString>,
    at: Option<SharedString>,
    state: ListState,
    tall: Tall,
    handle: FocusHandle,
    keyboard: bool,
    placed: bool,
    checks: bool,
    keep: Option<Keep>,
}

impl EventEmitter<TimelineEvent> for Timeline {}

impl Focusable for Timeline {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

const SPARE: f32 = 240.0;
const TIMES: f32 = 46.0;
const LONG_TIMES: f32 = 68.0;
const RAIL: f32 = 18.0;
const DOT: f32 = 9.0;
const DROP: f32 = 13.0;

fn times(hour12: bool) -> f32 {
    if hour12 { LONG_TIMES } else { TIMES }
}

impl Timeline {
    pub fn new(spec: TimelineSpec, cx: &mut Context<Self>) -> Self {
        Self { spec, items: Vec::new(), opened: HashSet::new(), at: None, state: ListState::new(0, ListAlignment::Top, px(SPARE)), tall: Tall::default(), handle: cx.focus_handle(), keyboard: false, placed: false, checks: false, keep: None }
    }

    pub fn respec(&mut self, spec: TimelineSpec, cx: &mut Context<Self>) {
        self.placed &= !self.spec.moments.is_empty();
        self.keep_place();
        self.spec = spec;
        self.items.clear();
        cx.notify();
    }

    pub fn show_now(&mut self, cx: &mut Context<Self>) {
        self.placed = false;
        cx.notify();
    }

    fn arrange(&mut self, now: u64, zone: &TimeZone) {
        let new = lay(&self.spec.moments, now, self.spec.days, self.spec.now, zone);
        if new != self.items {
            let (old, whole) = (self.state.item_count(), self.items.is_empty());
            let same = if whole { 0 } else { self.items.iter().zip(&new).take_while(|(old, new)| old == new).count() };
            self.state.splice(same..old, new.len() - same);
            self.items = new;
        }
        if self.placed {
            self.go_back();
        } else {
            self.keep = None;
        }
        if !self.placed && !self.items.is_empty() {
            self.placed = true;
            if let Some(at) = self.items.iter().position(|item| *item == Item::Now) {
                self.state.scroll_to(ListOffset { item_ix: at.saturating_sub(1), offset_in_item: px(0.0) });
                self.checks = self.spec.tallest.is_some();
            }
        }
    }

    fn unscroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seen = self.state.viewport_bounds().size.height;
        if !self.checks {
            return;
        }
        if seen <= px(0.0) {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
            return;
        }
        self.checks = false;
        let whole = seen + self.state.max_offset_for_scrollbar().y;
        if self.spec.tallest.is_some_and(|tallest| whole <= unit(tallest).to_pixels(window.rem_size())) {
            self.state.scroll_to(ListOffset::default());
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
    }

    fn place(&self) -> Option<usize> {
        let id = self.at.as_ref()?;
        self.items.iter().position(|item| matches!(item, Item::Moment(at) if self.spec.moments[*at].id == *id))
    }

    fn fold(&mut self, id: &SharedString, open: bool, cx: &mut Context<Self>) {
        let Some(moment) = self.spec.moments.iter().find(|moment| moment.id == *id && moment.inside.is_some()) else {
            return;
        };
        let changed = if open { self.opened.insert(moment.id.clone()) } else { self.opened.remove(id) };
        if changed {
            if let Some(at) = self.items.iter().position(|item| matches!(item, Item::Moment(at) if self.spec.moments[*at].id == *id)) {
                self.state.remeasure_items(at..at + 1);
            }
            cx.emit(TimelineEvent::Open { id: id.clone(), open });
            cx.notify();
        }
    }

    fn act(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.at = Some(id.clone());
        if self.spec.moments.iter().any(|moment| moment.id == *id && moment.presses) {
            cx.emit(TimelineEvent::Press(id.clone()));
        } else {
            self.fold(id, !self.opened.contains(id), cx);
        }
        cx.notify();
    }

    pub fn steer(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        if stroke.modifiers.modified() {
            return false;
        }
        let stops: Vec<usize> = self.items.iter().enumerate().filter(|(_, item)| matches!(item, Item::Moment(_))).map(|(at, _)| at).collect();
        let Some(last) = stops.len().checked_sub(1) else {
            return false;
        };
        let here = self.place().and_then(|place| stops.iter().position(|stop| *stop == place));
        let start = || {
            let now = self.items.iter().position(|item| *item == Item::Now).unwrap_or(0);
            stops.iter().position(|stop| *stop > now).unwrap_or(last)
        };
        let next = match stroke.key.as_str() {
            "down" => here.map_or_else(start, |here| (here + 1).min(last)),
            "up" => here.map_or_else(start, |here| here.saturating_sub(1)),
            "home" => 0,
            "end" => last,
            key @ ("enter" | "space" | "left" | "right") => {
                let Some(id) = self.at.clone().filter(|_| here.is_some()) else {
                    return false;
                };
                match key {
                    "left" => self.fold(&id, false, cx),
                    "right" => self.fold(&id, true, cx),
                    _ => self.act(&id, cx),
                }
                return true;
            }
            _ => return false,
        };
        if let Item::Moment(at) = self.items[stops[next]] {
            self.at = Some(self.spec.moments[at].id.clone());
        }
        self.state.scroll_to_reveal_item(stops[next]);
        cx.notify();
        true
    }

    fn rail(item: usize, last: usize, line: gpui::Hsla) -> gpui::Div {
        div().relative().flex_none().w(unit(RAIL)).self_stretch().child(
            div().absolute().left(unit(RAIL / 2.0 - 0.5)).w(unit(1.0)).bg(line).map(|made| if item == 0 { made.top(unit(DROP)) } else { made.top_0() }).map(|made| if item == last { made.h(unit(DROP)) } else { made.bottom_0() }),
        )
    }

    fn moment(&self, item: usize, at: usize, (now, zone, hour12): (u64, &TimeZone, bool), theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let moment = self.spec.moments[at].clone();
        let stage = if moment.all_day { if stage(&moment, now) == Stage::Over && moment.until.is_some() { Stage::Over } else { Stage::Ahead } } else { stage(&moment, now) };
        let name = moment.name();
        let from: SharedString = if moment.all_day { Word::AllDay.shared(theme.lang) } else { hour_minute(moment.at, theme.lang, zone, hour12).into() };
        let until = moment.until.filter(|_| !moment.all_day).map(|until| SharedString::from(hour_minute(until, theme.lang, zone, hour12)));
        let folds = moment.inside.is_some();
        let open = self.opened.contains(&moment.id);
        let here = self.at.as_ref() == Some(&moment.id);
        let mut draw = |one: &Draw| one(window, cx);
        let meta: Vec<_> = moment.meta.iter().map(&mut draw).collect();
        let buttons: Vec<_> = moment.buttons.iter().map(&mut draw).collect();
        let inside = moment.inside.as_ref().filter(|_| open).map(&mut draw);
        let said = {
            let mut said = format!("{from}");
            if let Some(until) = &until {
                said.push_str(&format!("–{until}"));
            }
            said.push_str(&format!(" {name}"));
            match stage {
                Stage::Over => said.push_str(&format!(" {}", Word::Over.text(theme.lang))),
                Stage::GoingOn => said.push_str(&format!(" {}", Word::GoingOn.text(theme.lang))),
                Stage::Ahead => {}
            }
            SharedString::from(said)
        };
        let tone = theme.tone(if moment.tone == Tone::Plain { Tone::Accent } else { moment.tone });
        let dot = div().absolute().left(unit((RAIL - DOT) / 2.0)).top(unit(DROP - DOT / 2.0)).size(unit(DOT)).rounded_full().map(|made| match stage {
            Stage::Over => made.bg(colors.faint),
            Stage::GoingOn => made.bg(tone),
            Stage::Ahead => made.bg(colors.surface).border(unit(2.0)).border_color(tone),
        });
        let (id, unfold) = (moment.id.clone(), moment.id.clone());
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(unit(2.0))
            .child(Text::new("title", moment.title.clone()).lines(2).expands(false).bold(stage == Stage::GoingOn))
            .when(!meta.is_empty(), |made| made.child(div().min_w_0().flex().flex_wrap().items_center().gap(theme.space(Size::S)).sized(theme, Size::S).text_color(colors.dim).children(meta)));
        let card = div()
            .id("card")
            .flex_1()
            .min_w_0()
            .mb(theme.space(Size::S))
            .px(theme.space(Size::S))
            .py(theme.space(Size::Xs))
            .rounded(theme.radius(Radius::Medium))
            .ring_when(here && self.keyboard, theme)
            .when(stage == Stage::GoingOn, |made| made.bg(theme.wash(if moment.tone == Tone::Plain { Tone::Accent } else { moment.tone })))
            .chosen(stage == Stage::GoingOn, theme)
            .when(moment.presses || folds, |made| {
                made.cursor_pointer().when(stage != Stage::GoingOn, |made| made.hover(move |style| style.bg(colors.hover).edged(colors.edge_over))).on_activate(cx.listener(move |this, _, _, cx| this.act(&id, cx)))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme.space(Size::S))
                    .child(words)
                    .children(buttons.into_iter().map(|button| div().flex_none().child(button)))
                    .when(folds, |made| {
                        let this = cx.entity().downgrade();
                        let word = if open { Word::Less } else { Word::More };
                        made.child(Button::icon_only("unfold", if open { "chevron-up" } else { "chevron-down" }, format!("{} {name}", word.text(theme.lang))).size(Size::Xs).expanded(open).on_press(move |_, cx| {
                            let _ = this.update(cx, |this, cx| this.fold(&unfold, !open, cx));
                        }))
                    }),
            )
            .children(inside.map(|inside| div().w_full().pt(theme.space(Size::S)).child(inside)));
        div()
            .id(SharedString::from(format!("moment-{}", moment.id)))
            .role(Role::ListItem)
            .aria_label(said)
            .when(folds, |made| made.aria_expanded(open))
            .when(here, |made| made.aria_active_descendant())
            .w_full()
            .flex()
            .when(stage == Stage::Over, |made| made.text_color(colors.dim))
            .child(
                div()
                    .flex_none()
                    .w(unit(times(hour12)))
                    .pt(unit(4.0))
                    .pb(theme.space(Size::S))
                    .flex()
                    .flex_col()
                    .items_end()
                    .whitespace_nowrap()
                    .font_features(even_digits())
                    .sized(theme, Size::S)
                    .child(from)
                    .children(until.map(|until| div().text_color(colors.dim).child(until))),
            )
            .child(Self::rail(item, self.items.len() - 1, colors.line_strong).child(dot))
            .child(card)
            .into_any_element()
    }

    fn draw(&self, item: usize, (now, zone, hour12): (u64, &TimeZone, bool), theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let last = self.items.len().saturating_sub(1);
        match self.items.get(item) {
            Some(Item::Moment(at)) => self.moment(item, *at, (now, zone, hour12), theme, window, cx),
            Some(Item::Day(at)) => {
                let name = SharedString::from(day_name(*at, now, theme.lang, zone));
                div()
                    .id(("day", item))
                    .role(Role::Heading)
                    .aria_level(3)
                    .aria_label(name.clone())
                    .w_full()
                    .pb(theme.space(Size::S))
                    .when(item > 0, |made| made.pt(theme.space(Size::S)))
                    .sized(theme, Size::S)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.dim)
                    .child(div().cut().child(name))
                    .into_any_element()
            }
            Some(Item::Now) => {
                let time = SharedString::from(hour_minute(now, theme.lang, zone, hour12));
                div()
                    .id("now")
                    .role(Role::Time)
                    .aria_label(format!("{} {time}", Word::Now.text(theme.lang)))
                    .w_full()
                    .flex()
                    .items_center()
                    .pb(theme.space(Size::S))
                    .text_color(colors.danger)
                    .child(div().flex_none().w(unit(times(hour12))).flex().justify_end().font_features(even_digits()).sized(theme, Size::S).font_weight(FontWeight::SEMIBOLD).child(time))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(unit(RAIL))
                            .h(unit(DOT))
                            .flex()
                            .justify_center()
                            .when(item > 0 && item < last, |made| made.child(div().absolute().left(unit(RAIL / 2.0 - 0.5)).w(unit(1.0)).top(unit(-8.0)).bottom(unit(-16.0)).bg(colors.line_strong)))
                            .child(div().relative().size(unit(DOT)).rounded_full().bg(colors.danger)),
                    )
                    .child(div().flex_1().h(unit(1.5)).rounded_full().bg(colors.danger))
                    .into_any_element()
            }
            None => div().into_any_element(),
        }
    }
}

impl Render for Timeline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let now = now_ms(cx);
        watch_zone(window, cx);
        let current = system::cached(cx);
        let zone = named(theme.zone.as_deref(), &current.zone);
        let hour12 = current.hour12;
        self.unscroll(window, cx);
        self.arrange(now, &zone);
        self.keyboard = self.handle.is_focused(window) && window.last_input_was_keyboard();
        wake_in(("timeline-wake", cx.entity_id()), (!self.items.is_empty()).then(|| wait(&self.spec.moments, now).min(system::RECHECK)), window, cx);
        let whole = div().id(("timeline", cx.entity_id())).role(Role::List).aria_label(self.spec.name.clone()).aria_size_of_set(self.spec.moments.len()).relative().w_full().min_w_0();
        if self.spec.moments.is_empty() {
            let empty = match &self.spec.empty {
                Some(empty) => empty(window, cx),
                None => Empty::new("empty", EmptyKind::Nothing, Word::Nothing.shared(theme.lang)).into_any_element(),
            };
            return whole.child(empty);
        }
        let this = cx.entity().downgrade();
        let given = Rc::clone(&theme);
        let rows = gpui::list(self.state.clone(), move |item, window, cx| this.update(cx, |this, cx| this.draw(item, (now, &zone, hour12), &given, window, cx)).unwrap_or_else(|_| div().into_any_element()));
        whole
            .map(|made| match self.spec.tallest {
                None => made.h_full().child(rows.size_full()),
                Some(tallest) => made.child(fitted(&self.state, rows, tallest, &self.tall)),
            })
            .child(bar(&theme, &self.state, cx))
            .track_focus(&self.handle.clone().tab_stop(lively(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle.is_focused(window) && this.steer(&event.keystroke, cx) {
                    cx.stop_propagation();
                }
            }))
    }
}

#[cfg(test)]
mod tests;
