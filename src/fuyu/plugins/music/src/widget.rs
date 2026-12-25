use fuyu_contracts_media::media::Clock;
use fuyu_plugin::view::{Align, Button, Node, Radius, Size, Tone, column, icon, image, progress, row, text};
use fuyu_plugin::{Env, Point, Surface};

use crate::notice::buttons;
use crate::page::amount;
use crate::{Act, Music, PAGE};

pub const WIDGET: &str = "now";

const COVER: u32 = 64;
const BIG_COVER: u32 = 104;
const TALL: u32 = 160;

pub fn is_seen(env: &Env) -> bool {
    env.is_visible(&Surface::page(PAGE)) || env.is_visible(&Surface::new(Point::Widget, WIDGET))
}

fn cover(music: &Music, title: &str, width: u32, env: &Env) -> Node {
    match music.covers.shown() {
        Some(blob) => {
            let name = env.tf("page.cover", &[("title", &title)]);
            image(format!("blob:{blob}"), name).width(width).ratio(1.0).radius(Radius::Small).into()
        }
        None => icon("music").size(Size::Xl).tone(Tone::Dim).into(),
    }
}

pub fn widget(music: &Music, height: u32, env: &Env) -> Node {
    let player = music.now.player.as_ref().filter(|_| Music::enabled(env));
    let Some(player) = player else {
        let words = env.t(if Music::enabled(env) { "page.empty" } else { "page.off" });
        let parts = [Node::from(icon("music").tone(Tone::Dim)), text(words).dim().size(Size::S).lines(2).into()];
        return row(parts).gap(Size::S).align(Align::Center).grow().on(Act::Page, words).into();
    };
    let song = music.now.song.as_ref();
    let title = song.map_or(player.name.as_str(), |song| song.title.as_str());
    let under = song.map_or("", |song| song.artist.as_str());
    let mut words = vec![Node::from(text(title).bold().lines(1))];
    if !under.is_empty() {
        words.push(text(under).dim().size(Size::S).lines(1).into());
    }
    let [previous, play, next] = buttons(music.now.can, player.playing, env);
    let skipping = music.skipping(env.now_ms());
    let open = Button::icon_only("arrow-up-right", env.t("widget.open")).ghost().on(Act::Page);
    let keys = row([previous.disabled(skipping || !music.now.can.previous), play, next.busy(skipping), open]).gap(Size::Xs);
    if height >= TALL {
        let mut blocks = vec![cover(music, title, BIG_COVER, env), column(words).align(Align::Center).into()];
        let told = song.filter(|song| song.duration_ms > 0 && music.now.place.clock == Clock::Player);
        blocks.extend(told.map(|song| progress(env.t("place.name"), amount(&music.now, song, player.playing, env)).into()));
        blocks.push(keys.into());
        return column(blocks).gap(Size::S).align(Align::Center).grow().into();
    }
    let side = column([Node::from(column(words)), keys.into()]).gap(Size::Xs).grow();
    row([cover(music, title, COVER, env), side.into()]).gap(Size::S).align(Align::Center).into()
}
