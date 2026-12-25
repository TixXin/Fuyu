use fuyu_plugin::Env;
use fuyu_plugin::view::{Align, Node, Size, Tone, icon, row, text, timed_text};

use crate::page::timed;
use crate::wishes;
use crate::{Act, Lyrics, Outcome};

pub const WIDGET: &str = "lines";

const ROWS: u8 = 3;

fn quiet(words: &str) -> Node {
    let parts = [Node::from(icon("audio-lines").tone(Tone::Dim)), text(words).dim().size(Size::S).lines(2).into()];
    row(parts).gap(Size::S).align(Align::Center).grow().on(Act::Page, words).into()
}

pub fn widget(lyrics: &Lyrics, env: &Env) -> Node {
    let Some(playing) = &lyrics.screen.playing else { return quiet(env.t("page.empty")) };
    let words = match &lyrics.screen.outcome {
        Outcome::Looking => return quiet(env.t("page.looking")),
        Outcome::Missing => return quiet(env.t("missing.title")),
        Outcome::Failed { .. } => return quiet(env.t("failed.title")),
        Outcome::Here(words) => words,
    };
    let look = wishes::look(env);
    let offset = wishes::offset_ms(env, playing, &lyrics.players, &lyrics.songs);
    let name = env.tf("page.name", &[("song", &playing.name())]);
    let shown = timed_text(name, timed(&words.lines, &look, playing.position_ms(env.now_ms()) - offset), playing.playhead(env.now_ms())).offset(offset).rows(ROWS);
    let shown = shown.fill(look.fill()).tone(look.tone()).look(look.sung(lyrics.screen.cover.blob())).untranslated().lead(playing.name());
    if look.even { shown.even() } else { shown }.into()
}
