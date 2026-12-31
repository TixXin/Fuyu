use app_kit::{Size, Tone, jellyfish::{ARRIVES_MS, Jellyfish, pose}, stack::Stack};
use gpui::{App, ParentElement, Window};

use super::{State, say, state};

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("tones", |_, cx| {
            let tones = [Tone::Info, Tone::Good, Tone::Warn, Tone::Danger];
            Stack::new("s").across().gap(Size::L).children(tones.into_iter().enumerate().map(|(at, tone)| {
                Jellyfish::new(("jelly", at), say(cx, "水母", "Jellyfish")).tone(tone)
            }))
        }),
        state("with a letter, swaying", |_, cx| {
            let beats = [0.0, 300.0, 600.0, 900.0];
            Stack::new("s").across().gap(Size::L).children(beats.into_iter().enumerate().map(|(at, beat)| {
                Jellyfish::new(("jelly", at), say(cx, "有一封信", "A letter")).letter("mail").lift(pose(ARRIVES_MS + beat, None).lift)
            }))
        }),
        state("sizes", |_, cx| {
            Stack::new("s").across().gap(Size::L).children([24.0, 40.0, 56.0, 96.0].into_iter().enumerate().map(|(at, width)| {
                Jellyfish::new(("jelly", at), say(cx, "水母", "Jellyfish")).width(width)
            }))
        }),
    ]
}
