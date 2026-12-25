use fuyu_contracts_media::media::{Clock as From, Now, Song};
use fuyu_plugin::view::{
    Align, Amount, Button, Clock, List, Radius, Row, Size, Stack, Tone, button, column, empty, icon, image, input, progress, row, row_item,
    slider, text, time_text,
};
use fuyu_plugin::{Env, Node};

use crate::notice::buttons;
use crate::pick::key;
use crate::players::name;
use crate::source::Source;
use crate::{ADD, Act, Music, PLAYERS};

const COVER: u32 = 96;
const MOST_ROWS: usize = 40;
const NOTCH_MS: f64 = 5_000.0;

pub fn page(music: &Music, env: &Env) -> Node {
    if !Music::enabled(env) {
        return empty(env.t("page.off")).hint(env.t("page.off-hint")).icon("music").into();
    }
    if music.choosing {
        return choosing(music, env).into();
    }
    let Some(player) = &music.now.player else { return nothing(music, env) };
    let mut blocks: Vec<Node> = vec![head(music, &player.name, env).into()];
    if let Some(song) = &music.now.song {
        blocks.extend(place(music, song, player.playing, env));
    }
    let [previous, play, next] = buttons(music.now.can, player.playing, env);
    let skipping = music.skipping(env.now_ms());
    let keys = [previous.disabled(skipping || !music.now.can.previous), play.primary(), next.busy(skipping)];
    let keys = row(keys).gap(Size::L).align(Align::Center);
    blocks.push(column([keys]).align(Align::Center).into());
    if let Some(problem) = &music.problem {
        blocks.push(text(problem.as_str()).tone(Tone::Warn).size(Size::S).lines(2).into());
    } else if !(music.now.can.play_pause || music.now.can.next || music.now.can.previous) {
        blocks.push(text(env.t("page.no-control")).dim().size(Size::S).lines(2).into());
    }
    column(blocks).gap(Size::M).into()
}

fn nothing(music: &Music, env: &Env) -> Node {
    let (title, hint) = if music.sounds.unclear { ("page.unclear", "page.unclear-hint") } else { ("page.empty", "page.empty-hint") };
    let players = button(env.t("players.title")).icon("list-music").on(Act::Choosing(true));
    empty(env.t(title)).hint(env.t(hint)).icon("music").action(players).into()
}

fn cover(music: &Music, now: &Now, env: &Env) -> Node {
    match music.covers.shown() {
        Some(blob) => {
            let song = now.song.as_ref().map(|song| song.title.as_str()).unwrap_or_default();
            let named = env.tf("page.cover", &[("title", &song)]);
            image(format!("blob:{blob}"), named).width(COVER).ratio(1.0).radius(Radius::Medium).into()
        }
        None => column([icon("music").size(Size::Xl).tone(Tone::Dim)]).card().into(),
    }
}

fn head(music: &Music, player: &str, env: &Env) -> Stack {
    let mut words: Vec<Node> = Vec::new();
    match &music.now.song {
        Some(song) => {
            words.push(text(song.title.as_str()).bold().size(Size::L).lines(2).into());
            let artist = if song.artist.is_empty() { env.t("page.no-artist") } else { song.artist.as_str() };
            words.push(text(artist).dim().lines(1).into());
            if !song.album.is_empty() {
                words.push(text(song.album.as_str()).dim().size(Size::S).lines(1).into());
            }
        }
        None => words.push(text(player).bold().size(Size::L).lines(2).into()),
    }
    let switch = Button::icon_only("list-music", env.t("players.title")).ghost().on(Act::Choosing(true));
    words.push(row([Node::from(text(player).dim().size(Size::S).lines(1).grow()), switch.into()]).into());
    row([cover(music, &music.now, env), column(words).gap(Size::Xs).grow().into()]).gap(Size::M).align(Align::Start)
}

fn since(now: &Now) -> u64 {
    let walked = now.place.position_ms as f64 / now.place.rate;
    u64::try_from(now.place.at_ms).unwrap_or_default().saturating_sub(walked as u64)
}

pub fn amount(now: &Now, song: &Song, playing: bool, env: &Env) -> Amount {
    if playing {
        let from = since(now);
        return Amount::Span { from, until: from + (song.duration_ms as f64 / now.place.rate) as u64 };
    }
    let position = now.place.at(i64::try_from(env.now_ms()).unwrap_or(i64::MAX), playing, song.duration_ms);
    Amount::Value(position as f64 / song.duration_ms as f64)
}

fn place(music: &Music, song: &Song, playing: bool, env: &Env) -> Vec<Node> {
    let now = &music.now;
    let position = now.place.at(i64::try_from(env.now_ms()).unwrap_or(i64::MAX), playing, song.duration_ms);
    let normal = now.place.rate == 1.0;
    let clock = if playing { Clock::Elapsed(since(now)) } else { Clock::Held(position) };
    let walked = (normal || !playing).then(|| Node::from(time_text(clock).size(Size::S).tone(Tone::Dim)));
    if now.place.clock == From::Counted {
        let note = if now.place.from_start { "place.counted" } else { "place.guessed" };
        let note = text(env.t(note)).dim().size(Size::S).lines(2).grow();
        return vec![row(walked.into_iter().chain([note.into()])).gap(Size::S).into()];
    }
    if song.duration_ms == 0 {
        return walked.into_iter().collect();
    }
    let total = time_text(Clock::Held(song.duration_ms)).size(Size::S).tone(Tone::Dim);
    if !now.can.seek {
        let ends = row([walked.unwrap_or_else(|| text("").into()), total.into()]).align(Align::Between);
        return vec![column([Node::from(progress(env.t("place.name"), amount(now, song, playing, env))), ends.into()]).gap(Size::Xs).into()];
    }
    let notch = if env.setting::<bool>("musicWheelReverse") { -NOTCH_MS } else { NOTCH_MS };
    let (from, at) = if playing { (now.place.position_ms, u64::try_from(now.place.at_ms).unwrap_or_default()) } else { (position, 0) };
    let mut bar = slider(env.t("place.seek"), 0.0, song.duration_ms as f64, from as f64).step(1_000.0).clock().wheel(notch).on(Act::Seek);
    if playing {
        bar = bar.runs(at, now.place.rate);
    }
    let of = text("/").dim().size(Size::S);
    vec![row([Node::from(bar), of.into(), total.into()]).gap(Size::Xs).into()]
}

const SMALL: u32 = 32;

fn choosing(music: &Music, env: &Env) -> Stack {
    let back = Button::icon_only("arrow-left", env.t("players.back")).ghost().on(Act::Choosing(false));
    let title = text(env.t("players.title")).bold().grow();
    let rows = music.book.iter().take(MOST_ROWS).map(|entry| player_row(music, &entry.app, &entry.file, env));
    let list = List::of(PLAYERS, rows).name(env.t("players.title")).sorts(Act::Sort).empty(empty(env.t("players.empty")).hint(env.t("players.empty-hint")));
    let mut blocks: Vec<Node> = vec![row([Node::from(back), title.into()]).into()];
    if !music.book.is_empty() {
        blocks.push(text(env.t("players.hint")).dim().size(Size::S).into());
    }
    blocks.push(list.into());
    let example = if env.system() == "macos" { "players.add-hint-mac" } else { "players.add-hint" };
    blocks.push(input(ADD, env.t("players.add")).placeholder(env.t(example)).submit(Act::Add).into());
    if !music.sounds.unknown.is_empty() {
        blocks.push(text(env.t("players.sounding")).dim().size(Size::S).into());
        let add = |program: &String| {
            let named = name(program, &music.custom, env.locale());
            button(env.tf("players.add-this", &[("name", &named)])).icon("plus").on(Act::AddThis(program.clone()))
        };
        blocks.push(row(music.sounds.unknown.iter().map(add)).wrap().into());
    }
    column(blocks).gap(Size::S)
}

fn player_row(music: &Music, app: &str, file: &str, env: &Env) -> Row {
    let there: Vec<&Source> = music.sources.iter().filter(|source| key(&source.app, &source.id) == app).collect();
    let shown = music.now.player.as_ref().is_some_and(|player| there.iter().any(|source| source.id == player.id));
    let state = match there.iter().any(|source| source.playing) {
        true => "players.playing",
        false if there.is_empty() => "players.away",
        false => "players.paused",
    };
    let named = name(file, &music.custom, env.locale());
    let first = there.iter().find(|source| source.playing).or(there.first());
    let cover = first.and_then(|source| Some((source, music.gallery.shown(&source.cover_key()?)?)));
    let lead: Node = match cover {
        Some((source, blob)) => {
            let words = env.tf("page.cover", &[("title", &source.title)]);
            image(format!("blob:{blob}"), words).width(SMALL).ratio(1.0).radius(Radius::Small).into()
        }
        None => icon("music").tone(if shown { Tone::Accent } else { Tone::Dim }).into(),
    };
    let remove = Button::icon_only("x", env.tf("players.remove", &[("name", &named)])).ghost().on(Act::Remove(app.to_owned()));
    let made = row_item(app, named).lead(lead);
    let made = if shown { made.meta(icon("check").size(Size::S).tone(Tone::Accent)) } else { made };
    let made = made.meta(text(env.t(state)).dim().size(Size::S)).trail(remove);
    if there.is_empty() { made } else { made.on(Act::Pick(app.to_owned())) }
}
