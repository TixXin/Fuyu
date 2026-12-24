use app_kit::{Lang, Paint, Theme, Tone, calendar_month::{CalendarMonth, Day, DayMark, DayNote, WeekStart}};
use gpui::{App, SharedString, Window};

use super::{State, say, state};

const SMALL: [&str; 10] = ["初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十"];

fn today() -> Option<Day> {
    Day::new(2026, 12, 24)
}

fn notes(cx: &App) -> Vec<DayNote> {
    let zh = Theme::of(cx).lang == Lang::Zh;
    let first = Day::new(2026, 11, 30);
    let plain = (0..42).filter_map(|at| first?.plus(at)).map(|day| {
        let small: SharedString = if zh { SMALL[(day.day() as usize + 1) % 10].into() } else { SharedString::default() };
        let note = DayNote::new(day, small);
        match (day.month(), day.day()) {
            (12, 22) => note_of(note, if zh { "冬至" } else { "Solstice" }, Tone::Accent),
            (12, 25) => note_of(note, if zh { "圣诞节" } else { "Christmas" }, Tone::Danger).dots([Paint::Tone(Tone::Accent), Paint::Tone(Tone::Warn), Paint::Tone(Tone::Good)]),
            (1, 1..=3) => note_of(note, if zh { "元旦" } else { "New Year" }, Tone::Good).mark(DayMark::Rest),
            (1, 4) => note.mark(DayMark::Work),
            (12, 13) => note.mark(DayMark::Work).dots([Paint::Tone(Tone::Accent)]),
            (12, 19) => note.mark(DayMark::Rest),
            (12, day) if day % 6 == 0 => note.dots([Paint::Tone(Tone::Accent)]),
            _ => note,
        }
    });
    plain.collect()
}

fn note_of(note: DayNote, text: &'static str, tone: Tone) -> DayNote {
    DayNote { text: text.into(), ..note }.paint(tone)
}

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    let base = |cx: &App| {
        let made = CalendarMonth::new("calendar", say(cx, "日历", "Calendar"));
        match today() {
            Some(today) => made.today(today),
            None => made,
        }
    };
    vec![
        state("compact, picked", move |_, cx| base(cx).compact(true).selected(Day::new(2026, 12, 9))),
        state("with notes, week numbers", move |_, cx| base(cx).notes(notes(cx)).weeks(true).selected(Day::new(2026, 12, 25))),
        state("from Sunday, some days closed", move |_, cx| base(cx).compact(true).week_start(WeekStart::Sunday).notes(notes(cx)).between(Day::new(2026, 12, 8), Day::new(2027, 1, 5))),
    ]
}
