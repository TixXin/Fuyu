mod colors;
mod heat;
mod plot;
mod read;
mod scale;

use std::{cell::RefCell, rc::Rc};

use gpui::{AnyElement, App, Bounds, Entity, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseMoveEvent, ParentElement, PathBuilder, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, prelude::FluentBuilder, px, relative, size};

use crate::{reach::Reached, calendar_month::{Day, WeekStart}, control::{Choose, Cut, Lettered, Ring, by_keyboard, even_digits, plain_key}, popup::{popup, watch_bounds}, theme::{lively, Paint, Radius, Size, Theme, unit}, words::Word};

pub use colors::MOST as MOST_SERIES;
use heat::Weeks;
use plot::{CELL, CELL_GAP, Drawing, Drawn, Mark, Values, nearest, parts, place, stack};
use read::Facts;

const CARD: f32 = 240.0;
const SHARE: f32 = 10.0;
const SPARSE: usize = 62;
const MAX_GROUPS: usize = 32;
const MAX_POINTS: usize = 16_384;
const MAX_CELLS: usize = 32_768;

fn too_large(groups: usize, longest: usize) -> bool {
    groups > MAX_GROUPS || longest > MAX_POINTS || groups.saturating_mul(longest) > MAX_CELLS
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChartKind {
    #[default]
    Line,
    Area,
    Bars,
    Spark,
    Heat,
    Share,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: SharedString,
    pub values: Rc<[Option<f64>]>,
    pub paint: Option<Paint>,
}

impl Series {
    pub fn new<V: Into<Option<f64>>>(name: impl Into<SharedString>, values: impl IntoIterator<Item = V>) -> Self {
        Self { name: name.into(), values: values.into_iter().map(|value| value.into().filter(|value| value.is_finite())).collect(), paint: None }
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = Some(paint.into());
        self
    }

    pub(crate) fn sum(&self) -> f64 {
        self.values.iter().flatten().filter(|value| **value > 0.0).sum()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RefLine {
    pub value: f64,
    pub label: SharedString,
    pub paint: Paint,
}

impl RefLine {
    pub fn new(value: f64, label: impl Into<SharedString>) -> Self {
        Self { value, label: label.into(), paint: crate::theme::Tone::Dim.into() }
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }
}

#[derive(IntoElement)]
pub struct Chart {
    id: gpui::ElementId,
    facts: Facts,
    refs: Vec<RefLine>,
    range: (Option<f64>, Option<f64>),
    height: Option<f32>,
    stacked: bool,
    axes: bool,
    legend: Option<bool>,
    start: WeekStart,
    on_pick: Option<Choose<usize>>,
}

#[derive(Default)]
struct Reading {
    at: Option<usize>,
    keyed: bool,
    plot: Bounds<Pixels>,
}

#[derive(Clone)]
struct Hand {
    state: Entity<Reading>,
    kind: ChartKind,
    count: usize,
    weeks: Weeks,
    sums: Rc<[f64]>,
    unit: f32,
}

impl Hand {
    fn read(&self, at: Option<usize>, keyed: bool, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            if state.at != at || state.keyed != keyed {
                state.at = at;
                state.keyed = keyed;
                cx.notify();
            }
        });
    }

    fn under(&self, spot: Point<Pixels>, cx: &App) -> Option<usize> {
        let plot = self.state.read(cx).plot;
        let share = f32::from(spot.x - plot.left()) / f32::from(plot.size.width).max(1.0);
        match self.kind {
            ChartKind::Heat => self.weeks.hit(spot, plot, self.unit),
            ChartKind::Share => {
                let along = f32::from(spot.x - plot.left());
                parts(&self.sums, f32::from(plot.size.width), 2.0 * self.unit).iter().position(|part| !part.is_empty() && along < part.end + self.unit)
            }
            kind => nearest(kind, share, self.count),
        }
    }

    fn target(&self, at: usize, plot: Bounds<Pixels>) -> Bounds<Pixels> {
        match self.kind {
            ChartKind::Heat => self.weeks.bounds(at, plot, self.unit).unwrap_or(plot),
            ChartKind::Share => {
                let part = parts(&self.sums, f32::from(plot.size.width), 2.0 * self.unit).get(at).cloned().unwrap_or(0.0..0.0);
                Bounds::new(point(plot.left() + px(part.start), plot.top()), size(px(part.end - part.start), plot.size.height))
            }
            kind => Bounds::new(point(plot.left() + plot.size.width * place(kind, at, self.count), plot.top()), size(px(1.0), plot.size.height)),
        }
    }

    fn step(&self, key: &str, cx: &App) -> Option<Option<usize>> {
        let last = self.count.checked_sub(1)?;
        let now = self.state.read(cx).at.filter(|at| *at < self.count);
        let (first, along, up) = match self.kind {
            ChartKind::Heat => (self.weeks.first(), 7, 1),
            _ => (0, 1, 0),
        };
        let back = |steps: usize| now.map_or(last, |at| if at >= first + steps { at - steps } else if up > 0 { at } else { first });
        let on = |steps: usize| now.map_or(if self.kind == ChartKind::Share { first } else { last }, |at| if at + steps <= last { at + steps } else if up > 0 { at } else { last });
        Some(match key {
            "left" => Some(back(along)),
            "right" => Some(on(along)),
            "up" if up > 0 => Some(back(up)),
            "down" if up > 0 => Some(on(up)),
            "pageup" => Some(back(along * 10)),
            "pagedown" => Some(on(along * 10)),
            "home" => Some(first),
            "end" => Some(last),
            "escape" if now.is_some() => None,
            _ => return None,
        })
    }
}

impl Chart {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, kind: ChartKind) -> Self {
        Self {
            id: id.into(),
            facts: Facts::new(name.into(), kind),
            refs: Vec::new(),
            range: (None, None),
            height: None,
            stacked: false,
            axes: true,
            legend: None,
            start: WeekStart::Monday,
            on_pick: None,
        }
    }

    pub fn series(mut self, series: impl IntoIterator<Item = Series>) -> Self {
        let series: Vec<_> = series.into_iter().take(MAX_GROUPS + 1).collect();
        let longest = series.iter().map(|one| one.values.len()).max().unwrap_or(0);
        self.facts.series = if too_large(series.len(), longest) { Vec::new() } else { series };
        self
    }

    pub fn labels<S: Into<SharedString>>(mut self, labels: impl IntoIterator<Item = S>) -> Self {
        self.facts.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    pub fn notes<S: Into<SharedString>>(mut self, notes: impl IntoIterator<Item = S>) -> Self {
        self.facts.notes = notes.into_iter().map(Into::into).collect();
        self
    }

    pub fn first_day(mut self, day: Day) -> Self {
        self.facts.first = Some(day);
        self
    }

    pub fn week_start(mut self, start: WeekStart) -> Self {
        self.start = start;
        self
    }

    pub fn refs(mut self, refs: impl IntoIterator<Item = RefLine>) -> Self {
        self.refs = refs.into_iter().filter(|line| line.value.is_finite()).collect();
        self
    }

    pub fn range(mut self, low: Option<f64>, high: Option<f64>) -> Self {
        self.range = (low.filter(|value| value.is_finite()), high.filter(|value| value.is_finite()));
        self
    }

    pub fn prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.facts.prefix = prefix.into();
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.facts.unit = unit.into();
        self
    }

    pub fn digits(mut self, digits: u8) -> Self {
        self.facts.digits = Some(digits.min(6));
        self
    }

    pub fn summary(mut self, summary: impl Into<SharedString>) -> Self {
        self.facts.summary = summary.into();
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.clamp(12.0, 600.0));
        self
    }

    pub fn stacked(mut self, stacked: bool) -> Self {
        self.stacked = stacked;
        self
    }

    pub fn axes(mut self, axes: bool) -> Self {
        self.axes = axes;
        self
    }

    pub fn legend(mut self, legend: bool) -> Self {
        self.legend = Some(legend);
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }

    fn colors(&self, theme: &Theme) -> Vec<Hsla> {
        self.facts.series.iter().enumerate().map(|(at, one)| colors::series(theme, at, one.paint)).collect()
    }

    fn drawing(&self, theme: &Theme, count: usize, tall: f32, at: Option<usize>, unit: f32) -> Drawing {
        let kind = self.facts.kind;
        let stacked = self.stacked && matches!(kind, ChartKind::Area | ChartKind::Bars);
        let given: Vec<Values> = self.facts.series.iter().map(|one| Rc::clone(&one.values)).collect();
        let seen = if stacked { stack(&given, count) } else { given };
        let refs = self.refs.iter().map(|line| line.value).filter(|_| kind != ChartKind::Spark);
        let (mut low, mut high) = seen.iter().flat_map(|values| values.iter().flatten().copied()).chain(refs).fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| (low.min(value), high.max(value)));
        if low > high {
            (low, high) = (0.0, 1.0);
        }
        if matches!(kind, ChartKind::Area | ChartKind::Bars) || (kind == ChartKind::Line && low > 0.0 && low < high * 0.3) {
            (low, high) = (low.min(0.0), high.max(0.0));
        }
        let (span, ticks) = scale::axis(low, high, self.range, ((tall / 34.0) as usize).clamp(1, 5));
        let tight = scale::Span { low: self.range.0.unwrap_or(low), high: self.range.1.unwrap_or(high) };
        let span = if kind == ChartKind::Spark && high > low && tight.high > tight.low && (tight.high - tight.low).is_finite() { tight } else { span };
        let marks = seen.into_iter().zip(self.colors(theme)).enumerate().map(|(at, (values, color))| Mark { values, color, dash: colors::dash(at) }).collect();
        let quiet = kind == ChartKind::Spark || !self.axes;
        Drawing {
            kind,
            marks,
            stacked,
            count,
            span,
            ticks: if quiet { Vec::new() } else { ticks },
            refs: if kind == ChartKind::Spark { Vec::new() } else { self.refs.iter().map(|line| (line.value, theme.paint(line.paint))).collect() },
            grid: theme.colors.line,
            cross: theme.colors.line_strong,
            at,
            unit,
        }
    }

    fn legend_row(&self, theme: &Theme) -> impl IntoElement + use<> {
        let share = self.facts.kind == ChartKind::Share;
        let total: f64 = self.facts.series.iter().map(Series::sum).sum();
        let lined = matches!(self.facts.kind, ChartKind::Line | ChartKind::Area | ChartKind::Spark);
        let items: Vec<_> = self.facts.series.iter().zip(self.colors(theme)).enumerate().map(|(at, (one, color))| {
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(unit(5.0))
                .child(swatch(color, if lined { Some(colors::dash(at)) } else { None }))
                .child(div().min_w_0().cut().child(one.name.clone()))
                .when(share && total > 0.0, |made| made.child(div().flex_none().text_color(theme.colors.text).font_features(even_digits()).child(scale::part(one.sum() / total))))
        }).collect();
        div().flex().flex_wrap().gap_x(theme.space(Size::L)).gap_y(unit(2.0)).pt(theme.space(Size::S)).sized(theme, Size::Xs).text_color(theme.colors.dim).children(items)
    }

    fn card(&self, at: usize, theme: &Theme) -> impl IntoElement + use<> {
        let said = self.facts.reading(at, theme.lang);
        let lined = matches!(self.facts.kind, ChartKind::Line | ChartKind::Area);
        let named = self.facts.series.len() > 1 || self.facts.kind == ChartKind::Share;
        let colors = self.colors(theme);
        let rows: Vec<_> = self.facts.rows(at, theme.lang).into_iter().map(|row| {
            div()
                .flex()
                .items_center()
                .gap(unit(6.0))
                .when(named, |made| made.child(swatch(colors[row.series], if lined { Some(colors::dash(row.series)) } else { None })).child(div().flex_1().min_w_0().cut().text_color(theme.colors.dim).child(row.name)))
                .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).font_features(even_digits()).child(row.value))
        }).collect();
        let note = self.facts.notes.get(at).filter(|note| !note.is_empty()).cloned();
        div()
            .id("reading")
            .role(Role::Status)
            .aria_label(said)
            .px(theme.space(Size::M))
            .py(theme.space(Size::S))
            .sized(theme, Size::S)
            .child(div().text_color(theme.colors.dim).sized(theme, Size::Xs).child(self.facts.title(at, theme.lang)))
            .children(rows)
            .children(note.map(|note| div().text_color(theme.colors.dim).child(note)))
    }
}

fn swatch(color: Hsla, dash: Option<&'static [f32]>) -> AnyElement {
    let Some(dash) = dash else {
        return div().flex_none().size(unit(8.0)).rounded(unit(2.0)).bg(color).into_any_element();
    };
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let middle = bounds.center().y;
            let mut path = PathBuilder::stroke(px(2.0));
            if !dash.is_empty() {
                path = path.dash_array(&dash.iter().map(|part| px(part * 0.7)).collect::<Vec<_>>());
            }
            path.move_to(point(bounds.left(), middle));
            path.line_to(point(bounds.right(), middle));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .w(unit(16.0))
    .h(unit(8.0))
    .into_any_element()
}

fn wide(text: &str, scale: f32) -> f32 {
    text.chars().map(|letter| if letter.is_ascii() { 6.6 } else { 11.6 }).sum::<f32>() * scale + 2.0
}

pub(crate) fn shown_labels(widest: f32, room: f32, count: usize) -> Vec<usize> {
    if count == 0 || room <= 0.0 {
        return Vec::new();
    }
    let fit = ((room / (widest + 14.0)).floor() as usize).clamp(1, 7).min(count);
    if fit == 1 {
        return vec![count - 1];
    }
    if count <= SPARSE {
        let least = (count - 1).div_ceil(fit - 1).max(1);
        let even = (least..=least * 2).find(|step| (count - 1).is_multiple_of(*step)).unwrap_or(least);
        return (0..count).step_by(even).collect();
    }
    let mut made: Vec<_> = (0..fit).map(|at| (at * (count - 1) + (fit - 1) / 2) / (fit - 1)).collect();
    made.dedup();
    made
}

impl RenderOnce for Chart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let kind = self.facts.kind;
        let scale = window.rem_size() / px(16.0);
        let count = self.facts.count();
        let state = window.use_keyed_state((self.id.clone(), "reading"), cx, |_, _| Reading::default());
        let drawn = window.use_keyed_state((self.id.clone(), "drawn"), cx, |_, _| Rc::new(RefCell::new(Drawn::default()))).read(cx).clone();
        let focus = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let (at, plot) = {
            let state = state.read(cx);
            (state.at.filter(|at| *at < count && (!state.keyed || focus.is_focused(window))), state.plot)
        };
        let room = f32::from(plot.size.width);
        let weeks = Weeks::new(count, self.facts.first, self.start, room, scale);
        let live = kind != ChartKind::Spark && count > 0;
        let hand = Hand { state: state.clone(), kind, count, weeks, sums: self.facts.series.iter().map(Series::sum).collect(), unit: scale };
        let tall = self.height.unwrap_or(match kind {
            ChartKind::Spark => 24.0,
            ChartKind::Share => SHARE,
            ChartKind::Heat => 7.0 * (CELL + CELL_GAP) - CELL_GAP,
            _ => 140.0,
        });
        let tall = if kind == ChartKind::Heat { 7.0 * (CELL + CELL_GAP) - CELL_GAP } else { tall };
        let drawing = self.drawing(&theme, count, tall, at, scale);
        let small = |made: gpui::Div| made.sized(&theme, Size::Xs).text_color(theme.colors.faint).whitespace_nowrap().font_features(even_digits());
        let scaled = theme.font_scale * scale;

        let gutter = match kind {
            ChartKind::Line | ChartKind::Area | ChartKind::Bars if self.axes && count > 0 => {
                let ticks: Vec<_> = drawing.ticks.iter().map(|tick| (1.0 - drawing.span.share(*tick), self.facts.short(*tick, theme.lang))).collect();
                let longest = ticks.iter().map(|(_, text)| text.clone()).max_by_key(|text| wide(text, 1.0) as u32).unwrap_or_default();
                let half = theme.line_height(Size::Xs) * -0.5;
                Some(small(div()).relative().flex_none().h(unit(tall)).child(div().opacity(0.0).child(longest)).children(ticks.into_iter().map(|(share, text)| div().absolute().right_0().top(relative(share)).mt(half).child(text))))
            }
            ChartKind::Heat if self.axes && let Some(first) = self.facts.first => {
                let monday = first.plus(-first.since_start(self.start));
                let names = (0..7).step_by(2).filter_map(|row| Some((row, monday?.plus(row)?.weekday(theme.lang))));
                let pitch = CELL + CELL_GAP;
                let top = CELL / 2.0;
                let longest = if theme.lang == crate::words::Lang::Zh { "三" } else { "Wed" };
                let half = theme.line_height(Size::Xs) * -0.5;
                Some(small(div()).relative().flex_none().h(unit(tall)).child(div().opacity(0.0).child(longest)).children(names.map(|(row, name)| div().absolute().left_0().top(unit(row as f32 * pitch + top)).mt(half).child(name))))
            }
            _ => None,
        };

        let under = match kind {
            ChartKind::Line | ChartKind::Area | ChartKind::Bars if self.axes && !self.facts.labels.is_empty() && count > 0 => {
                let widest = self.facts.labels.iter().map(|label| wide(label, scaled)).fold(0.0, f32::max).min(room / 2.0);
                let labels = shown_labels(widest, room, count).into_iter().filter_map(|at| {
                    let label = self.facts.labels.get(at)?.clone();
                    let mine = wide(&label, scaled).min(widest);
                    let left = (place(kind, at, count) * room - mine / 2.0).clamp(0.0, (room - mine).max(0.0));
                    Some(div().absolute().top_0().left(px(left)).w(px(mine)).text_center().child(label))
                });
                Some(small(div()).relative().h(theme.line_height(Size::Xs)).mt(unit(4.0)).children(labels.collect::<Vec<_>>()))
            }
            _ => None,
        };
        let over = self.facts.first.filter(|_| kind == ChartKind::Heat && self.axes).map(|first| {
            let pitch = CELL + CELL_GAP;
            small(div()).relative().h(theme.line_height(Size::Xs)).mb(unit(3.0)).children(weeks.months(first, theme.lang).into_iter().map(|(column, name)| div().absolute().top_0().left(unit(column as f32 * pitch)).child(name)))
        });
        let named = (kind != ChartKind::Spark).then(|| {
            let words: Vec<_> = self.refs.iter().filter(|line| !line.label.is_empty()).map(|line| div().child(format!("{} {}", line.label, self.facts.figure(line.value)))).collect();
            (!words.is_empty()).then(|| small(div()).flex().flex_wrap().justify_end().gap(theme.space(Size::M)).text_color(theme.colors.dim).children(words))
        }).flatten();

        let picture = match kind {
            ChartKind::Heat => {
                let values: Vec<f64> = self.facts.days().collect();
                let steps = scale::steps_of(&values);
                let levels: [Hsla; 5] = std::array::from_fn(|level| colors::level(&theme, level));
                let cells: Vec<Hsla> = values.iter().map(|value| levels[scale::level_of(*value, steps)]).collect();
                let ring = theme.colors.text;
                canvas(|_, _, _| {}, move |bounds, (), window, _| heat::paint(&weeks, &cells, at, ring, scale, bounds, window)).absolute().size_full()
            }
            ChartKind::Share => {
                let (sums, colors, track) = (Rc::clone(&hand.sums), self.colors(&theme), theme.colors.track);
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        let round = px(3.0 * scale);
                        if sums.iter().sum::<f64>() <= 0.0 {
                            return window.paint_quad(fill(bounds, track).corner_radii(round));
                        }
                        for (one, (part, color)) in parts(&sums, f32::from(bounds.size.width), 2.0 * scale).into_iter().zip(&colors).enumerate() {
                            if part.is_empty() {
                                continue;
                            }
                            let wide = (part.end - part.start).max(1.0);
                            let faded = at.is_some_and(|at| at != one);
                            let place = Bounds::new(point(bounds.left() + px(part.start), bounds.top()), size(px(wide), bounds.size.height));
                            window.paint_quad(fill(place, if faded { color.opacity(0.45) } else { *color }).corner_radii(round.min(px(wide / 2.0))));
                        }
                    },
                )
                .absolute()
                .size_full()
            }
            _ => canvas(|_, _, _| {}, move |bounds, (), window, _| drawing.paint(bounds, &mut drawn.borrow_mut(), window)).absolute().size_full(),
        };

        let half = theme.line_height(Size::Xs) * 0.5;
        let watched = state.clone();
        let (mover, leaver) = (hand.clone(), hand.clone());
        let chosen = self.on_pick.clone().filter(|_| live);
        let clicker = (hand.clone(), chosen.clone());
        let plot_area = div()
            .id("plot")
            .relative()
            .w_full()
            .h(unit(tall))
            .child(watch_bounds(move |bounds, cx| {
                let before = watched.update(cx, |state, _| std::mem::replace(&mut state.plot, bounds));
                if before.size != bounds.size {
                    cx.defer(move |cx| watched.update(cx, |_, cx| cx.notify()));
                }
            }))
            .when(count == 0, |made| made.child(small(div()).absolute().size_full().flex().items_center().justify_center().when(tall >= 16.0, |made| made.child(Word::Nothing.shared(theme.lang)))))
            .when(count > 0, |made| made.child(picture))
            .when(live, |made| {
                made.on_mouse_move(move |event: &MouseMoveEvent, _, cx| mover.read(mover.under(event.position, cx), false, cx)).on_hover(move |inside, _, cx| {
                    if !inside {
                        leaver.read(None, false, cx);
                    }
                })
            })
            .when(clicker.1.is_some(), |made| {
                let (hand, pick) = clicker;
                made.cursor_pointer().on_activate(move |event, window, cx| {
                    if let (Some(at), Some(pick)) = (hand.under(event.position(), cx), &pick) {
                        cx.stop_propagation();
                        pick(at, window, cx);
                    }
                })
            });
        let legend = self.legend.unwrap_or(kind == ChartKind::Share || (self.facts.series.len() > 1 && !matches!(kind, ChartKind::Heat | ChartKind::Spark)));
        let legend = (legend && kind != ChartKind::Heat).then(|| self.legend_row(&theme).into_any_element()).or_else(|| (kind == ChartKind::Heat && self.legend != Some(false)).then(|| {
            let cells = (0..5).map(|level| div().size(unit(CELL)).rounded(unit(2.5)).bg(colors::level(&theme, level)));
            small(div()).pt(theme.space(Size::S)).flex().items_center().gap(unit(CELL_GAP)).child(div().pr(unit(3.0)).child(Word::Fewer.shared(theme.lang))).children(cells).child(div().pl(unit(3.0)).child(Word::Greater.shared(theme.lang))).into_any_element()
        }));
        let card = at.filter(|_| live && room > 0.0).map(|at| popup(&theme, hand.target(at, plot), CARD, self.card(at, &theme), window, cx));
        let ringed = by_keyboard(&focus, window);
        let held = focus.clone();
        let said = at.filter(|_| live).map(|at| self.facts.reading(at, theme.lang));
        let mut name = self.facts.name.to_string();
        let summary = self.facts.summed(theme.lang);
        if !summary.is_empty() {
            name.push_str(if theme.lang == crate::words::Lang::Zh { "：" } else { ": " });
            name.push_str(&summary);
        }
        div()
            .id(self.id)
            .role(Role::Image)
            .aria_label(name)
            .when_some(said, |made, said| made.aria_value(said))
            .w_full()
            .min_w_0()
            .when(live, |made| {
                made.track_focus(&focus.tab_stop(lively(cx))).rounded(theme.radius(Radius::Small)).ring_when(ringed, &theme).p(unit(2.0)).on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let Some(key) = plain_key(event).filter(|_| held.is_focused(window)) else { return };
                    if let ("enter" | "space", Some(at), Some(pick)) = (key, hand.state.read(cx).at.filter(|at| *at < count), &chosen) {
                        cx.stop_propagation();
                        pick(at, window, cx);
                    } else if let Some(at) = hand.step(key, cx) {
                        cx.stop_propagation();
                        hand.read(at, true, cx);
                    }
                })
            })
            .child(div().flex().gap(unit(6.0)).when(gutter.is_some() && over.is_none(), |made| made.pt(half).when(under.is_none(), |made| made.pb(half))).children(gutter.map(|gutter| if over.is_some() { gutter.mt(theme.line_height(Size::Xs) + unit(3.0)) } else { gutter })).child(div().flex_1().min_w_0().children(over).child(plot_area).children(under)))
            .children(named)
            .children(legend)
            .children(card)
    }
}

#[cfg(test)]
mod tests;
