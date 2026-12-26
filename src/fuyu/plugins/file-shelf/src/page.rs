use fuyu_contracts_clipboard::shelf::State;
use fuyu_plugin::view::{
    Align, Amount, Button, Clock, Columns, EmptyKind, Icon, IconSource, Look, Radius, Selection, SendWhen, Size, Stack, Tab, Tone, badge,
    button, column, empty, icon, image, input, list, progress, row, row_item, tabs, text, time_text, toast,
};
use fuyu_plugin::{Env, Node, Row};

use crate::item::{Item, Thumb, extension, name, native, size_text};
use crate::shelf::Shelf;
use crate::work::{Trouble, thumb};
use crate::{Act, FileShelf, LIST, Notice, SEARCH, UNDO_SECONDS, menu};

const ROW_THUMB: u32 = 28;
const TILE_THUMB: u32 = 72;
const TILE_WIDTH: f32 = 112.0;
const PEEK_WIDTH: u32 = 200;
const PEEK_TALLEST: u32 = 180;
const TIGHT: u32 = 400;

fn shown<'a>(state: &FileShelf, shelf: &'a Shelf) -> Vec<&'a Item> {
    let wanted = |item: &&Item| (!state.screen.pinned || item.pinned) && item.matches(&state.screen.query);
    shelf.items.iter().filter(wanted).collect()
}

pub fn picture(item: &Item, side: u32) -> Node {
    if item.thumb == Thumb::Made {
        return image(format!("data:{}", thumb(&item.id)), item.title()).width(side).ratio(1.0).radius(Radius::Small).into();
    }
    symbol(item).into()
}

fn symbol(item: &Item) -> Icon {
    let source = match extension(&item.path) {
        _ if item.folder => IconSource::Name("folder".to_owned()),
        Some(ending) => IconSource::FileType(ending),
        None => IconSource::Name("file".to_owned()),
    };
    let made = Icon::of(source).size(Size::Xl);
    if item.state == State::Present { made } else { made.tone(Tone::Dim) }
}

fn draw(item: &Item, grid: bool, busy: bool, env: &Env) -> Row {
    let there = item.state == State::Present;
    let mut made = row_item(item.id.clone(), item.title()).lead(picture(item, if grid { TILE_THUMB } else { ROW_THUMB }));
    if !there {
        made.title[0].tone = Tone::Dim;
    }
    match item.state {
        State::Missing => made = made.meta(badge(env.t("row.missing")).tone(Tone::Warn)),
        State::Unreachable => made = made.meta(badge(env.t("row.unreachable")).tone(Tone::Warn)),
        State::Present if item.folder => made = made.meta(text(env.t("row.folder")).tone(Tone::Dim)),
        State::Present => made = made.meta(text(size_text(item.size)).tone(Tone::Dim)),
    }
    if !grid {
        made = made.meta(time_text(Clock::Ago(u64::try_from(item.added_ms).unwrap_or_default())).tone(Tone::Dim));
        if !item.label.is_empty() {
            made = made.meta(text(name(&item.path)).tone(Tone::Dim));
        }
    }
    if item.pinned {
        let pin = icon("pin").size(Size::S).tone(Tone::Accent).name(env.t("row.pinned"));
        made = if grid { made.trail(pin) } else { made.meta(pin) };
    }
    if there {
        made = made.files([item.path.clone()]).button(Button::icon_only("external-link", env.t("action.open")).on(Act::Open));
    }
    made.button(Button::icon_only("x", env.t("action.remove")).on(Act::Remove)).menu(menu::row(item, busy, env))
}

pub fn rows(state: &FileShelf, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let shelf = state.shelf.lock();
    let limit = to.saturating_sub(from).min(fuyu_plugin::view::ROWS_PER_ASK) as usize;
    shown(state, &shelf)
        .into_iter()
        .skip(from as usize)
        .take(limit)
        .map(|item| draw(item, state.grid, state.screen.busy.is_some(), env))
        .collect()
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

fn left_out(names: &[String], of: usize, env: &Env) -> String {
    let named = names.join(env.t("notice.between"));
    if of > names.len() {
        return env.tf("notice.leftOutMore", &[("names", &named), ("n", &of), ("more", &(of - names.len()))]);
    }
    env.tf("notice.leftOut", &[("names", &named)])
}

pub fn notice(notice: &Notice, env: &Env) -> Node {
    let (words, tone) = match notice {
        Notice::Copied => (env.t("notice.copied").to_owned(), Tone::Good),
        Notice::Already => (env.t("notice.already").to_owned(), Tone::Dim),
        Notice::NotThere(some) => (env.tf("notice.notThere", &[("n", some)]), Tone::Warn),
        Notice::Full(gone) => (env.tf("notice.full", &[("n", gone)]), Tone::Warn),
        Notice::LeftOut(names, of) => (left_out(names, *of, env), Tone::Warn),
        Notice::Trouble(trouble) => {
            let key = match trouble {
                Trouble::Missing => "notice.missing",
                Trouble::Unreachable => "notice.unreachable",
                Trouble::TooBig => "notice.tooBig",
                Trouble::Limits => "notice.limits",
                Trouble::Program => "notice.program",
                Trouble::Stopped => "notice.stopped",
                Trouble::Failed => "notice.failed",
            };
            (env.t(key).to_owned(), Tone::Warn)
        }
    };
    text(words).tone(tone).into()
}

fn nothing(state: &FileShelf, shelf: &Shelf, env: &Env) -> Node {
    if shelf.items.is_empty() {
        return empty(env.t("empty.title")).hint(env.t("empty.hint")).into();
    }
    if state.screen.query.trim().is_empty() {
        return empty(env.t("empty.pinned")).hint(env.t("empty.pinnedHint")).into();
    }
    empty(env.t("empty.search")).kind(EmptyKind::NoMatch).into()
}

fn head(state: &FileShelf, env: &Env) -> Node {
    let search = input(SEARCH, env.t("page.search"))
        .placeholder(env.t("page.searchHint"))
        .value(state.screen.query.as_str())
        .autofocus()
        .send(SendWhen::Every)
        .on(Act::Search);
    let (symbol, words) = if state.grid { ("list", "page.asList") } else { ("layout-grid", "page.asGrid") };
    row([column([search]).grow().into(), Node::from(Button::icon_only(symbol, env.t(words)).on(Act::Layout))]).gap(Size::S).into()
}

fn filters(state: &FileShelf, shelf: &Shelf, env: &Env) -> Node {
    let pinned = shelf.items.iter().filter(|item| item.pinned).count();
    let tab = |id: &str, items: usize| Tab {
        id: id.to_owned(),
        label: env.t(&format!("page.{id}")).to_owned(),
        count: Some(count(items)),
        ..Tab::default()
    };
    let items = [tab("all", shelf.items.len()), tab("pinned", pinned)];
    tabs(if state.screen.pinned { "pinned" } else { "all" }, items).name(env.t("page.filters")).on(Act::Filter).into()
}

fn working(state: &FileShelf, env: &Env) -> Option<Node> {
    let busy = state.screen.busy.as_ref()?;
    let words = if busy.of > 0 {
        env.tf("page.packing", &[("n", &busy.files), ("of", &busy.of)])
    } else {
        env.t("page.working").to_owned()
    };
    let line = row([text(words.clone()).grow().into(), Node::from(button(env.t("action.stop")).ghost().on(Act::Stop))]);
    let mut parts: Vec<Node> = vec![line.into()];
    if busy.of > 0 {
        parts.push(progress(words, Amount::Value(f64::from(busy.files) / f64::from(busy.of))).into());
    }
    Some(column(parts).gap(Size::Xs).into())
}

fn peek(item: &Item, env: &Env) -> Node {
    let mut parts: Vec<Node> = vec![text(name(&item.path)).into()];
    parts.push(text(native(&item.path)).tone(Tone::Dim).size(Size::S).into());
    if item.state != State::Present {
        let key = if item.state == State::Missing { "notice.missing" } else { "notice.unreachable" };
        parts.push(text(env.t(key)).tone(Tone::Warn).into());
    }
    let words = column(parts).gap(Size::Xs);
    if item.thumb != Thumb::Made {
        return words.card().into();
    }
    let picture = image(format!("data:{}", thumb(&item.id)), item.title()).contain().width(PEEK_WIDTH).tallest(PEEK_TALLEST);
    Stack { narrow: TIGHT, ..row([Node::from(picture), words.grow().into()]).align(Align::Start).gap(Size::M).card() }.into()
}

fn picked(state: &FileShelf, env: &Env) -> Option<Node> {
    let picked = state.screen.picked.len();
    let busy = state.screen.busy.is_some();
    (picked > 0).then(|| {
        let count = text(env.tf("page.picked", &[("n", &picked)])).tone(Tone::Dim);
        let actions = row([
            button(env.t("action.copy")).on(Act::Copy),
            button(env.t("action.pack")).disabled(busy).on(Act::Pack),
            button(env.t("action.remove")).on(Act::Remove),
        ]);
        row([Node::from(count), actions.gap(Size::S).wrap().into()]).align(Align::Between).gap(Size::S).wrap().into()
    })
}

fn tools(state: &FileShelf, shelf: &Shelf, env: &Env) -> Option<Node> {
    let whole = !state.screen.pinned && state.screen.query.trim().is_empty();
    let missing = shelf.items.iter().filter(|item| item.state == State::Missing).count();
    let mut tools: Vec<Node> = Vec::new();
    if missing > 0 {
        tools.push(button(env.tf("action.clearMissing", &[("n", &missing)])).on(Act::ClearMissing).into());
    }
    if whole && !shelf.items.is_empty() {
        tools.push(button(env.t("action.clear")).ghost().confirm(env.t("action.confirmClear")).on(Act::Clear).into());
    }
    (!tools.is_empty()).then(|| row(tools).gap(Size::S).wrap().into())
}

pub fn page(state: &FileShelf, env: &Env) -> Node {
    let shelf = state.shelf.lock();
    let screen = &state.screen;
    let mut blocks: Vec<Node> = Vec::new();
    blocks.extend(screen.notice.as_ref().map(|one| notice(one, env)));
    if !shelf.items.is_empty() {
        blocks.push(head(state, env));
        blocks.push(filters(state, &shelf, env));
    }
    blocks.extend(working(state, env));
    if let Some(undo) = &screen.undo {
        let words = env.tf("page.removed", &[("n", &undo.items.len())]);
        blocks.push(toast(undo.id.as_str(), words).undo(Act::Undo).gone(Act::Gone).seconds(UNDO_SECONDS).into());
    }
    blocks.extend(screen.peek.as_ref().and_then(|id| shelf.find(id)).map(|item| peek(item, env)));
    blocks.extend(picked(state, env));
    let mut table = list(LIST, count(shown(state, &shelf).len()))
        .name(env.t("page.list"))
        .selection(Selection::Multi, Act::Picked)
        .takes(Act::Dropped)
        .on_dragged(Act::Dragged)
        .peeks(Act::Peek)
        .renames(Act::Rename)
        .empty(nothing(state, &shelf, env));
    if state.grid {
        table = table.grid(Columns::Least(TILE_WIDTH)).look(Look::Tile);
    }
    if !state.grid && !shelf.items.is_empty() {
        table = table.keys_from(SEARCH);
    }
    blocks.push(table.into());
    blocks.extend(tools(state, &shelf, env));
    column(blocks).gap(Size::S).into()
}
