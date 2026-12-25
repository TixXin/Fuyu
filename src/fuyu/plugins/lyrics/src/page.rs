use fuyu_contracts_media::lyrics::{Line, Lyrics as Words};
use fuyu_plugin::view::{
    Align, Control, Empty, EmptyKind, Field, Opt, Section, Size, Span, Text, TimedLine, Tone, button, choice, column, empty, form, row,
    text, timed_line, timed_text, timed_word,
};
use fuyu_plugin::{Env, Node};

use crate::matching::{fold, is_han};
use crate::playing::{Playing, Reach};
use crate::sources::lock;
use crate::wishes::{self, Intro, Look};
use crate::{Act, Lyrics, Notice, Outcome, Scope};

pub const TOKEN_ROW: &str = "token";
pub const FORGET_ROW: &str = "forget";

const ROWS: u8 = 7;
const ROWS_TRANSLATED: u8 = 5;
const MAX_TREE_BYTES: usize = 180 * 1024;
const WORD_BYTES: usize = 48;
const LINE_BYTES: usize = 72;
const INFLINK: &str = "https://github.com/apoint123/InfLink-rs";
const BETTER_NCM: &str = "https://github.com/std-microblock/BetterNCM-Installer/releases/latest";
const NETEASE_APPS: [&str; 2] = ["cloudmusic", "netease"];

fn weight(lines: &[Line], words: bool) -> usize {
    let line = |line: &Line| {
        let timed: usize = line.words.iter().map(|word| word.text.len() + WORD_BYTES).sum();
        LINE_BYTES + line.text.len() + line.translation.len() + if words { timed } else { 0 }
    };
    lines.iter().map(line).sum()
}

pub fn timed_row(line: &Line, words: bool) -> TimedLine {
    let mut shown = if words && !line.words.is_empty() {
        let parts = line.words.iter().map(|word| timed_word(word.text.as_str(), word.from_ms, word.until_ms));
        TimedLine { from: line.from_ms, ..TimedLine::of_words(parts) }
    } else {
        timed_line(line.from_ms, line.text.as_str())
    };
    shown.until = line.until_ms;
    shown
}

pub fn timed(lines: &[Line], look: &Look) -> Vec<TimedLine> {
    let words = look.words && weight(lines, true) <= MAX_TREE_BYTES;
    let translated = weight(lines, words) <= MAX_TREE_BYTES;
    let line = |line: &Line| {
        let shown = timed_row(line, words);
        if translated && !line.translation.is_empty() { shown.translation(line.translation.as_str()) } else { shown }
    };
    lines.iter().map(line).collect()
}

fn lines(lyrics: &Lyrics, playing: &Playing, words: &Words, env: &Env) -> Node {
    let look = wishes::look(env);
    let offset = wishes::offset_ms(env, playing, &lyrics.players, &lyrics.songs);
    let name = env.tf("page.name", &[("song", &playing.name())]);
    let translated = words.lines.iter().any(|line| !line.translation.is_empty());
    let mut shown = timed_text(name, timed(&words.lines, &look), playing.playhead(env.now_ms()))
        .offset(offset)
        .rows(if translated { ROWS_TRANSLATED } else { ROWS })
        .fill(look.fill())
        .tone(look.tone());
    if look.even {
        shown = shown.even();
    }
    if look.intro == Intro::Song {
        shown = shown.lead(playing.name());
    }
    if playing.reach() != Reach::Nothing {
        shown = shown.on_pick(Act::Pick);
    }
    shown.into()
}

fn is_unasked(playing: &Playing, env: &Env) -> bool {
    wants_chinese(playing, env) || !wishes::wishes(env).online
}

fn wants_chinese(playing: &Playing, env: &Env) -> bool {
    let wishes = wishes::wishes(env);
    wishes.online && !wishes.chinese && [&playing.song.title, &playing.song.artist].into_iter().any(|name| name.chars().any(is_han))
}

fn missing(playing: &Playing, env: &Env) -> Empty {
    let wishes = wishes::wishes(env);
    let shown = empty(env.t("missing.title")).kind(EmptyKind::NoMatch);
    if wants_chinese(playing, env) {
        return shown.hint(env.t("missing.chinese")).action(button(env.t("action.settings")).on(Act::Settings));
    }
    if !wishes.online {
        let hint = if wishes.folder.trim().is_empty() { "missing.nowhere" } else { "missing.offline" };
        return shown.hint(env.t(hint)).action(button(env.t("action.settings")).on(Act::Settings));
    }
    let hint = if wishes.folder.trim().is_empty() { "missing.folder" } else { "missing.hint" };
    shown.hint(env.t(hint)).action(button(env.t("action.again")).icon("refresh-cw").on(Act::Again))
}

fn failed(again: bool, env: &Env) -> Empty {
    let hint = env.t(if again { "failed.soon" } else { "failed.hint" });
    empty(env.t("failed.title")).kind(EmptyKind::Failed).hint(hint).action(button(env.t("action.again")).icon("refresh-cw").on(Act::Again))
}

fn source_name(lyrics: &Lyrics, id: &str) -> String {
    let book = lock(&lyrics.book);
    let added = || book.added.iter().find(|source| source.full_id() == id).map(|source| source.name.clone());
    book.name_of(id).cloned().or_else(added).unwrap_or_else(|| id.to_owned())
}

fn heading(lyrics: &Lyrics, playing: &Playing, env: &Env) -> Node {
    let artist = playing.song.artist.trim();
    let mut about: Vec<String> = Vec::new();
    if !artist.is_empty() {
        about.push(artist.to_owned());
    }
    if let Outcome::Here(words) = &lyrics.screen.outcome {
        about.push(env.tf("page.source", &[("name", &source_name(lyrics, &words.source))]));
    }
    let mut named = column([Node::from(text(playing.song.title.trim()).bold().lines(1))]).gap(Size::S).grow();
    if !about.is_empty() {
        named = named.push(text(about.join(" · ")).dim().size(Size::S).lines(1));
    }
    let mut whole = row([Node::from(named)]).align(Align::Center);
    let again = match lyrics.screen.outcome {
        Outcome::Here(_) => true,
        Outcome::Missing => is_unasked(playing, env),
        Outcome::Looking | Outcome::Failed { .. } => false,
    };
    if again {
        whole = whole.push(fuyu_plugin::view::Button::icon_only("refresh-cw", env.t("action.again")).ghost().on(Act::Again));
    }
    whole.into()
}

fn seconds(ms: i64, env: &Env) -> String {
    let amount = ms.abs() as f64 / 1_000.0;
    match ms {
        0 => env.t("offset.none").to_owned(),
        1.. => env.tf("offset.later", &[("n", &amount)]),
        _ => env.tf("offset.earlier", &[("n", &amount)]),
    }
}

fn offset(lyrics: &Lyrics, env: &Env) -> Node {
    let own = lyrics.own_offset_ms();
    let id = if lyrics.scope == Scope::Song { "Song" } else { "Player" };
    let scopes = [Opt::new("Song", env.t("offset.song")), Opt::new("Player", env.t("offset.player"))];
    let icon = |icon: &str, name: &str| fuyu_plugin::view::Button::icon_only(icon, env.t(name)).ghost();
    let mut steps = row([
        Node::from(icon("minus", "offset.sooner").on(Act::Shift(false))),
        text(seconds(own, env)).size(Size::S).into(),
        icon("plus", "offset.behind").on(Act::Shift(true)).into(),
    ]);
    if own != 0 {
        steps = steps.push(icon("rotate-ccw", "offset.reset").on(Act::Reset));
    }
    let scope = column([choice(env.t("offset.scope"), scopes).pick(id).on(Act::Scope)]);
    row([scope, steps.gap(Size::Xs)]).align(Align::Center).wrap().into()
}

fn inflink(playing: &Playing, env: &Env) -> Option<Node> {
    let app = fold(&playing.player.app);
    let wanted = playing.is_counted() && env.system() == "windows" && NETEASE_APPS.iter().any(|name| app.contains(name));
    wanted.then(|| {
        let spans = [
            Span::new(env.t("inflink.text")),
            Span::new(" "),
            Span::new(env.t("inflink.first")).link(BETTER_NCM),
            Span::new(" → "),
            Span::new(env.t("inflink.then")).link(INFLINK),
        ];
        Text::rich(spans).dim().size(Size::S).into()
    })
}

fn note(content: &str) -> Node {
    text(content).dim().size(Size::S).into()
}

fn apple(lyrics: &Lyrics, env: &Env) -> Node {
    let kept = lyrics.screen.token_kept;
    let placeholder = env.t(if kept { "apple.replace" } else { "apple.enter" }).to_owned();
    let mut rows = vec![Field::new(TOKEN_ROW, env.t("apple.token"), Control::Secret { kept, placeholder })];
    if kept {
        rows.push(Field::new(FORGET_ROW, env.t("apple.kept"), Control::Button { label: env.t("apple.forget").to_owned() }));
    }
    let section = Section { title: String::new(), hint: env.t("apple.how").to_owned(), rows };
    column([Node::from(form([section]).on(Act::Token))]).title(env.t("apple.title")).foldable("apple", !kept).into()
}

pub fn page(lyrics: &Lyrics, env: &Env) -> Node {
    let mut whole = column(Vec::<Node>::new()).padded();
    if let Some(playing) = &lyrics.screen.playing {
        whole = whole.push(heading(lyrics, playing, env));
        let here = matches!(lyrics.screen.outcome, Outcome::Here(_));
        if here && playing.is_counted() {
            whole = whole.push(note(env.t(if playing.is_lost() { "align.lost" } else { "align.counted" })));
        }
        if lyrics.screen.notice == Some(Notice::NotMoved) {
            whole = whole.push(text(env.t("notice.notMoved")).size(Size::S).tone(Tone::Danger));
        }
        whole = whole.push(match &lyrics.screen.outcome {
            Outcome::Looking => Node::from(empty(env.t("page.looking")).kind(EmptyKind::Loading)),
            Outcome::Here(words) => lines(lyrics, playing, words, env),
            Outcome::Missing => missing(playing, env).into(),
            Outcome::Failed { again } => failed(*again, env).into(),
        });
        if here {
            whole = whole.push(offset(lyrics, env));
        }
        if let Some(note) = inflink(playing, env) {
            whole = whole.push(note);
        }
    } else {
        whole = whole.push(empty(env.t("page.empty")).hint(env.t("page.emptyHint")));
    }
    let token = match lyrics.screen.notice {
        Some(Notice::TokenKept) => Some(("notice.tokenKept", Tone::Plain)),
        Some(Notice::TokenGone) => Some(("notice.tokenGone", Tone::Plain)),
        Some(Notice::TokenRefused) => Some(("notice.tokenRefused", Tone::Danger)),
        Some(Notice::NotMoved) | None => None,
    };
    if let Some((key, tone)) = token {
        whole = whole.push(text(env.t(key)).size(Size::S).tone(tone));
    }
    if wishes::wishes(env).apple {
        whole = whole.push(apple(lyrics, env));
    }
    whole.into()
}
