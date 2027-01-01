use std::rc::Rc;

use app_kit::{
    Live,
    calendar_month::{CalendarMonth, Day, DayMark, DayNote, Month},
    chart::{Chart, ChartKind, RefLine, Series},
    preview::Preview,
    timed_text::{Fill, SungLook, TimedLine, TimedLines, TimedStyle, TimedText, TimedWord},
    waveform::{WaveStyle, Waveform},
};
use fuyu_view as view;
use gpui::{AnyElement, App, IntoElement, SharedString, Window};
use serde_json::Value;

use crate::{at::At, convert};

pub(super) fn calendar(made: &view::Calendar, id: SharedString, at: &At) -> AnyElement {
    let notes = made.notes.iter().filter_map(|one| {
        let mut note = DayNote::new(Day::parse(&one.day)?, one.text.clone()).hint(one.hint.clone()).dots(one.dots.iter().map(|tone| convert::tone(*tone).into()));
        if let Some(paint) = convert::paint(one.tone) {
            note = note.paint(paint);
        }
        if let Some(mark) = one.mark {
            let mark = match mark {
                view::DayMark::Rest => DayMark::Rest,
                view::DayMark::Work => DayMark::Work,
                _ => return Some(note),
            };
            note = note.mark(mark);
        }
        Some(note)
    });
    let mut calendar = CalendarMonth::new(id, made.name.clone())
        .selected(Day::parse(&made.selected))
        .notes(notes)
        .week_start(convert::week_start(made.week_start))
        .weeks(made.weeks)
        .compact(made.compact)
        .between(Day::parse(&made.from), Day::parse(&made.until));
    if let Some(month) = Day::parse(&format!("{}-01", made.month)) {
        calendar = calendar.month(Month::of(month));
    }
    if let Some(today) = Day::parse(&made.today) {
        calendar = calendar.today(today);
    }
    if !made.on_pick.is_empty() {
        let (at, on) = (at.clone(), made.on_pick.clone());
        calendar = calendar.on_pick(move |day, _, _| at.act(&on, Some(day.to_string().into())));
    }
    if !made.on_turn.is_empty() {
        let (at, on) = (at.clone(), made.on_turn.clone());
        calendar = calendar.on_turn(move |month, _, _| at.act(&on, Some(format!("{:04}-{:02}", month.year(), month.month()).into())));
    }
    calendar.into_any_element()
}

pub(super) fn chart(made: &view::Chart, id: SharedString, at: &At) -> AnyElement {
    let kind = match made.kind {
        view::ChartKind::Line => ChartKind::Line,
        view::ChartKind::Area => ChartKind::Area,
        view::ChartKind::Bars => ChartKind::Bars,
        view::ChartKind::Spark => ChartKind::Spark,
        view::ChartKind::Heat => ChartKind::Heat,
        view::ChartKind::Share => ChartKind::Share,
        _ => ChartKind::Line,
    };
    let series = made.series.iter().map(|one| {
        let series = Series::new(one.name.clone(), one.values.iter().copied());
        match convert::ink(one.tone, one.color) {
            Some(paint) => series.paint(paint),
            None => series,
        }
    });
    let refs = made.refs.iter().map(|one| {
        let line = RefLine::new(one.value, one.label.clone());
        match convert::paint(one.tone) {
            Some(paint) => line.paint(paint),
            None => line,
        }
    });
    let mut chart = Chart::new(id, made.name.clone(), kind)
        .series(series)
        .labels(made.labels.iter().cloned())
        .notes(made.notes.iter().cloned())
        .refs(refs)
        .range(made.low, made.high)
        .week_start(convert::week_start(made.week_start))
        .prefix(made.prefix.clone())
        .unit(made.unit.clone())
        .summary(made.summary.clone())
        .stacked(made.stacked)
        .axes(!made.no_axes);
    if made.height > 0 {
        chart = chart.height(made.height as f32);
    }
    if let Some(legend) = made.legend {
        chart = chart.legend(legend);
    }
    if let Some(digits) = made.digits {
        chart = chart.digits(digits);
    }
    if let Some(day) = Day::parse(&made.first_day) {
        chart = chart.first_day(day);
    }
    if !made.on_pick.is_empty() {
        let (at, on) = (at.clone(), made.on_pick.clone());
        chart = chart.on_pick(move |point, _, _| at.act(&on, Some(point.into())));
    }
    chart.into_any_element()
}

pub(super) fn waveform(made: &view::Waveform, id: SharedString, at: &At) -> AnyElement {
    let name = made.name.clone();
    let mut wave = match &made.sound {
        view::Sound::Levels(levels) => Waveform::levels(id, name, levels.iter().copied()),
        view::Sound::Live(channel) => match at.live(channel) {
            Some(live) => Waveform::live(id, name, live),
            None => Waveform::levels(id, name, []),
        },
        _ => Waveform::levels(id, name, []),
    };
    if let Some(style) = made.style {
        wave = wave.style(match style {
            view::WaveStyle::Bars(count) => WaveStyle::Bars(count),
            view::WaveStyle::Wave => WaveStyle::Wave,
            view::WaveStyle::Trace => WaveStyle::Trace,
            _ => WaveStyle::Wave,
        });
    }
    if let Some(paint) = convert::paint(made.tone) {
        wave = wave.paint(paint);
    }
    if made.height > 0 {
        wave = wave.height(made.height as f32);
    }
    wave.into_any_element()
}

pub(super) fn timed_text(made: &view::TimedText, id: SharedString, at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let lines = TimedLines::new(made.lines.iter().map(|line| TimedLine {
        from: line.from,
        until: line.until,
        text: line.text.clone().into(),
        words: line.words.iter().map(|word| TimedWord::new(word.text.clone(), word.from, word.until)).collect(),
        translation: line.translation.clone().into(),
    }));
    let bound = match &made.playhead {
        view::Playhead::Live(channel) => at.live(channel),
        _ => None,
    };
    let live = bound.unwrap_or_else(|| {
        let wanted = match made.playhead {
            view::Playhead::At(millis) => Live::number(millis as f64),
            view::Playhead::Walking { millis, at, rate, .. } => Live::walking(millis as f64, at, rate),
            _ => Live::default(),
        };
        let held = window.use_keyed_state((gpui::ElementId::from(id.clone()), "playhead"), cx, |_, _| Live::default());
        if *held.read(cx) != wanted {
            held.update(cx, |held, _| *held = wanted);
        }
        held
    });
    let mut text = TimedText::new(id, made.name.clone(), lines, live)
        .offset(made.offset)
        .fill(match made.fill {
            view::TimedFill::Smooth => Fill::Smooth,
            view::TimedFill::Words => Fill::Words,
            view::TimedFill::Whole => Fill::Whole,
            _ => Fill::Whole,
        })
        .even(made.even)
        .size(convert::size(made.size))
        .center(made.center)
        .translated(!made.untranslated)
        .lead(made.lead.clone())
        .look(SungLook {
            color: made.look.color,
            cover: at.picture(&made.look.cover).filter(|_| !made.look.cover.is_empty()).unwrap_or_default(),
            dim: made.look.dim,
            glow: made.look.glow,
            no_follow: made.look.no_follow,
        });
    if made.rows > 0 {
        text = text.style(TimedStyle::Rows(made.rows));
    }
    if let Some(paint) = convert::paint(made.tone) {
        text = text.paint(paint);
    }
    if !made.on_now.is_empty() {
        let (at, on) = (at.clone(), made.on_now.clone());
        text = text.on_now(move |now, _, _| at.report(&on, serde_json::to_value(now_of(now)).ok()));
    }
    if !made.on_pick.is_empty() {
        let (at, on) = (at.clone(), made.on_pick.clone());
        text = text.on_pick(move |from, _, _| at.act(&on, Some(Value::from(from))));
    }
    text.into_any_element()
}

fn now_of(now: app_kit::timed_text::TimedNow) -> view::TimedNow {
    use app_kit::timed_text::TimedNow;
    match now {
        TimedNow::Before => view::TimedNow::Before,
        TimedNow::Line(at) => view::TimedNow::Line(at),
        TimedNow::Gap => view::TimedNow::Gap,
        TimedNow::Over => view::TimedNow::Over,
    }
}

pub(super) fn preview(made: &view::Preview, id: SharedString, at: &At) -> AnyElement {
    let content = Rc::new(made.content.as_ref().clone());
    let inner = At { still: true, ..at.clone() };
    let size = (made.width as f32, made.height as f32);
    let preview = Preview::new(id, made.name.clone(), size, move |window, cx| super::node(&content, "preview".into(), &inner, window, cx));
    match made.most {
        Some(share) => preview.most(share).into_any_element(),
        None => preview.into_any_element(),
    }
}
