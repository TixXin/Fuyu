use app_kit::{Live, Size, Tone, stack::Stack, timed_text::{Fill, TimedLine, TimedLines, TimedStyle, TimedText, TimedWord}};
use gpui::{App, AppContext, Entity, ParentElement, Window};

use super::{State, say, state};

fn words(from: u64, each: u64, text: &str) -> TimedLine {
    let mut at = from;
    TimedLine::of_words(text.split_inclusive(' ').map(|word| {
        let word = TimedWord::new(word.to_owned(), at, at + each);
        at += each;
        word
    }))
}

fn song() -> TimedLines {
    TimedLines::new([
        words(6_000, 400, "Morning light on the harbour wall"),
        words(9_000, 400, "Every boat is a paper sail").translation("每条船都是一张纸帆"),
        words(12_000, 300, "And the long road home goes over the hill and under the bridge and along the river to the sea").translation("回家的长路翻过山、穿过桥，沿着河一直到海边"),
        TimedLine::new(19_000, "慢慢走，天还亮着").until(22_000),
        words(34_000, 400, "Count the lamps until they fall").translation("数着灯，直到它们落下"),
        words(37_000, 400, "Then we count them all again"),
    ])
}

fn paused(millis: f64, cx: &mut App) -> Entity<Live> {
    cx.new(|_| Live::number(millis))
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let lines = song();
    let [early, first, second, long, gap, last] = [1_500.0, 6_900.0, 10_100.0, 15_900.0, 27_000.0, 38_000.0].map(|millis| paused(millis, cx));
    let (one, fills, quiet, rows, still) = (lines.clone(), lines.clone(), lines.clone(), lines.clone(), lines);
    let (page, break_) = (second.clone(), gap.clone());
    let long_two = long.clone();
    vec![
        state("one line", move |_, cx| {
            let name = say(cx, "歌词", "Lyrics");
            Stack::new("s").children([&first, &second, &long].into_iter().enumerate().map(|(at, live)| TimedText::new(("t", at), name.clone(), one.clone(), live.clone()).size(if at == 1 { Size::L } else { Size::M })))
        }),
        state("filling", move |_, cx| {
            let name = say(cx, "歌词", "Lyrics");
            Stack::new("s").children([Fill::Smooth, Fill::Words, Fill::Whole].into_iter().enumerate().map(|(at, fill)| TimedText::new(("t", at), name.clone(), fills.clone(), long_two.clone()).translated(false).fill(fill).paint(Tone::Accent).center(at == 2)))
        }),
        state("no words yet, a break", move |_, cx| {
            let name = say(cx, "歌词", "Lyrics");
            let lead = say(cx, "海边的歌 - 某人", "Song of the shore - Someone");
            Stack::new("s").child(TimedText::new("a", name.clone(), quiet.clone(), early.clone()).translated(false)).child(TimedText::new("b", name.clone(), quiet.clone(), early.clone()).translated(false).lead(lead)).child(TimedText::new("c", name, quiet.clone(), gap.clone()).translated(false).center(true))
        }),
        state("rows", move |_, cx| TimedText::new("t", say(cx, "歌词", "Lyrics"), rows.clone(), page.clone()).style(TimedStyle::Rows(5)).size(Size::L).on_pick(|_, _, _| {})),
        state("rows, a break and the end", move |_, cx| {
            let name = say(cx, "歌词", "Lyrics");
            Stack::new("s").gap(Size::Xl).children([&break_, &last].into_iter().enumerate().map(|(at, live)| TimedText::new(("t", at), name.clone(), still.clone(), live.clone()).style(TimedStyle::Rows(3)).translated(false).center(true).paint(Tone::Accent)))
        }),
    ]
}
