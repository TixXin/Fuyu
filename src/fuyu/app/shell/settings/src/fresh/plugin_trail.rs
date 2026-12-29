use std::{path::Path, rc::Rc};

use app_kernel::{Did, Trace};
use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    stack::{Fill, Stack},
    table::{Cell, Column, Key, Line, Side, Sort, TableSpec, Width},
    text::Text,
    time_text::{Clock, TimeText},
};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, SharedString, Styled, div};

use super::{FreshSettings, body::headed, pages};
use crate::{Act, Card, Word, card_state::did};

const TALLEST: f32 = 360.0;

fn short(what: &str, home: Option<&Path>) -> String {
    let plain = |path: &str| path.replace('\\', "/");
    let home = home.map(|home| plain(&home.to_string_lossy())).filter(|home| home.len() > 1);
    match home.and_then(|home| plain(what).strip_prefix(&home).map(str::to_owned)) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => what.to_owned(),
    }
}

pub(super) fn told(trace: &Trace, home: Option<&Path>, lang: Lang) -> SharedString {
    match (trace.did, trace.what.as_ref()) {
        (Did::Clipboard, "borrowed it") => Word::ClipBorrowed.shared(lang),
        (Did::Clipboard, "read content marked not to be recorded") => Word::ClipPrivate.shared(lang),
        (_, what) => short(what, home).into(),
    }
}

fn line(at: usize, trace: &Trace, home: Option<&Path>, lang: Lang) -> Line {
    let what = told(trace, home, lang);
    let shown = what.clone();
    let path = Cell::draw(what, Rc::new(move |_, _| {
        Text::plain(("what", at), shown.clone()).size(Size::S).lines(2).selectable(true).into_any_element()
    }));
    let last = trace.last;
    let ago = Cell::draw("", Rc::new(move |_, _| {
        TimeText::new(("last", at), Clock::Ago(last)).size(Size::S).paint(Tone::Dim).into_any_element()
    }))
    .by(Key::Number(last as f64));
    Line {
        id: format!("{:?} {}", trace.did, trace.what).into(),
        cells: vec![Cell::words(did(trace.did).shared(lang)).tone(Tone::Dim), path, Cell::number(trace.times.to_string(), trace.times as f64), ago],
        presses: false,
    }
}

pub(super) fn spec(traces: &[Trace], lang: Lang) -> TableSpec {
    let home = std::env::home_dir();
    let column = |id: &'static str, word: Word| Column::new(id, word.shared(lang)).sorts();
    TableSpec {
        name: Word::Trail.shared(lang),
        columns: vec![
            column("did", Word::TrailDid).width(Width::Fixed(120.0)),
            column("what", Word::TrailWhat).least(200.0),
            column("times", Word::TrailTimes).width(Width::Fixed(80.0)).side(Side::End),
            column("last", Word::TrailLast).width(Width::Fixed(110.0)).side(Side::End),
        ],
        lines: traces.iter().enumerate().map(|(at, trace)| line(at, trace, home.as_deref(), lang)).collect(),
        tallest: Some(TALLEST),
        ..TableSpec::default()
    }
}

pub(super) fn sorted_first() -> Option<Sort> {
    Some(Sort { column: "last".into(), down: true })
}

impl FreshSettings {
    pub(super) fn fill_trail(&mut self, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let Some(card) = pages::plugin_of(&self.at).and_then(|plugin| self.known.facts.card(plugin)) else {
            return;
        };
        let spec = spec(&card.traces, lang);
        self.touched.update(cx, |table, cx| table.respec(spec, cx));
    }

    fn clear_trail(&mut self, plugin: String, cx: &mut Context<Self>) {
        let source = std::sync::Arc::clone(&self.source);
        let title: SharedString = plugin.clone().into();
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { source.act(&plugin, Act::ClearTrail).await }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(why) = done {
                    this.say_problem_of(&title, Word::NotDone, &why, cx);
                }
                this.reload(cx);
            });
        })
        .detach();
    }

    pub(super) fn plugin_traces(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let trail = Stack::new("trail").fill(Fill::Card).padded(Size::L).gap(Size::S);
        let Some(first) = card.traces.iter().map(|trace| trace.first).min() else {
            let nothing = Text::plain("nothing", Word::TrailNothing.shared(lang)).size(Size::S).paint(Tone::Dim);
            return headed(Word::Trail.shared(lang), trail.child(nothing), theme);
        };
        let (this, plugin) = (cx.weak_entity(), card.plugin.clone());
        let clear = Button::new(SharedString::from(format!("clear-{plugin}")), Word::TrailClear.shared(lang))
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .confirm(Word::TrailClearAsk.shared(lang))
            .on_press(move |_, cx| {
                let plugin = plugin.clone();
                let _ = this.update(cx, |this, cx| this.clear_trail(plugin, cx));
            });
        let since = div().flex_1().min_w_0().flex().items_baseline().gap(theme.space(Size::Xs))
            .child(Text::plain("since", Word::TrailSince.shared(lang)).size(Size::S).paint(Tone::Dim))
            .child(TimeText::new("since-time", Clock::Ago(first)).size(Size::S).paint(Tone::Dim));
        let top = div().w_full().flex().items_center().gap(theme.space(Size::M)).child(since).child(clear);
        headed(Word::Trail.shared(lang), trail.child(top).child(self.touched.clone()), theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_in_the_home_folder_is_shown_without_it() {
        let shown = |what: &str| short(what, Some(Path::new("/Users/me")));
        assert_eq!(shown("/Users/me/Library/Notes"), "~/Library/Notes");
        assert_eq!(shown("/Users/me"), "~");
        assert_eq!(shown("/Users/meg/Notes"), "/Users/meg/Notes");
        assert_eq!(shown("api.github.com"), "api.github.com");
        assert_eq!(short("/Users/me/x", None), "/Users/me/x");
        assert_eq!(short("C:/Users/me/Notes", Some(Path::new("C:\\Users\\me"))), "~/Notes");
    }
}
