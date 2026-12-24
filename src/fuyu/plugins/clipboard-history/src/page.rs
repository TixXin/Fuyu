use fuyu_contracts_clipboard::{Kind, Only};
use fuyu_plugin::view::{
    Button, Clock, EmptyKind, Icon, IconSource, List, Size, Tab, Tone, badge, button, column, empty, icon, input, list, row,
    row_item, tabs, text, time_text,
};
use fuyu_plugin::{Env, Node, Row};

use crate::book::{Book, lock};
use crate::find::{Query, Shape, day, is, select, shape};
use crate::item::{Item, file_name, head};
use crate::paste::Ask;
use crate::{Act, History, LIST, NOTE_INPUT, Notice, SEARCH_INPUT};

const DETAIL_BYTES: usize = 4_000;
const TAG_TABS: usize = 3;

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn only(filter: &str) -> Only {
    match filter {
        "favorites" => Only::Favorites,
        "images" => Only::Images,
        "files" => Only::Files,
        "links" => Only::Links,
        "colors" => Only::Colors,
        _ => Only::All,
    }
}

fn typed(history: &History) -> String {
    let tag = Some(history.screen.filter.as_str()).filter(|filter| filter.starts_with('#'));
    [history.screen.query.as_str(), tag.unwrap_or_default()].join(" ")
}

type Section<'a> = (&'static str, Vec<&'a Item>);

fn sections<'a>(history: &History, book: &'a Book, env: &Env) -> Vec<Section<'a>> {
    let query = Query::read(&typed(history));
    let which = only(&history.screen.filter);
    let found = select(&book.items, which, &query, now(env), book.offset_ms);
    let pinned = book.rules.pin_favorites && which == Only::All && query.is_empty();
    let today = day(now(env), book.offset_ms);
    let (mut top, mut first, mut second, mut rest) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for item in found {
        if pinned && item.favorite {
            top.push(item);
            continue;
        }
        match today - day(item.copied_at, book.offset_ms) {
            ..=0 => first.push(item),
            1 => second.push(item),
            _ => rest.push(item),
        }
    }
    top.sort_by_key(|item| item.pin_order.unwrap_or(u32::MAX));
    [("group.pinned", top), ("group.today", first), ("group.yesterday", second), ("group.earlier", rest)]
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .collect()
}

fn symbol(item: &Item) -> IconSource {
    match item.kind {
        Kind::Image => IconSource::Name("image".to_owned()),
        Kind::Files => {
            let name = item.files.iter().flatten().next().map(|path| file_name(path)).unwrap_or_default();
            match name.rsplit_once('.') {
                Some((_, ending)) => IconSource::FileType(ending.to_lowercase()),
                None => IconSource::Name("file".to_owned()),
            }
        }
        Kind::Text => {
            let text = item.text.as_deref().filter(|_| !item.masked).unwrap_or_default();
            match shape(text) {
                Some(Shape::Link) => IconSource::Name("link".to_owned()),
                Some(Shape::Color) if text.trim().starts_with('#') && text.trim().len() == 7 => {
                    IconSource::Swatch(text.trim().to_owned())
                }
                Some(Shape::Color) => IconSource::Name("palette".to_owned()),
                Some(Shape::Json) => IconSource::Name("braces".to_owned()),
                None if item.masked => IconSource::Name("key-round".to_owned()),
                None => IconSource::Name("text".to_owned()),
            }
        }
    }
}

fn title(item: &Item, env: &Env) -> String {
    match (item.kind, &item.image) {
        (Kind::Image, Some(image)) => {
            env.tf("row.image", &[("w", &image.width), ("h", &image.height)])
        }
        _ => item.preview.clone(),
    }
}

fn draw(item: &Item, popup: bool, env: &Env) -> Row {
    let id = item.id.clone();
    let star = if item.favorite { "action.unfavorite" } else { "action.favorite" };
    let mut row = row_item(id.clone(), title(item, env))
        .lead(Icon::of(symbol(item)))
        .meta(time_text(Clock::Ago(u64::try_from(item.copied_at).unwrap_or_default())).tone(Tone::Dim))
        .on(if popup { Act::Paste(id.clone(), Ask::default()) } else { Act::Copy(id.clone()) });
    if let Some(source) = item.source.as_ref().filter(|source| !source.name.is_empty()) {
        row = row.meta(text(source.name.as_str()).tone(Tone::Dim));
    }
    if !item.note.is_empty() && !item.masked {
        row = row.meta(text(item.note.as_str()).tone(Tone::Accent));
    }
    for tag in item.tags.iter().filter(|_| !item.masked) {
        row = row.meta(badge(format!("#{tag}")));
    }
    if item.masked {
        row = row.meta(badge(env.t("row.secret")).tone(Tone::Warn));
    }
    if item.missing {
        row = row.meta(badge(env.t("row.missing")).tone(Tone::Warn));
    }
    if item.favorite {
        row = row.trail(icon("star").size(Size::S).tone(Tone::Accent));
    }
    row.button(Button::icon_only("star", env.t(star)).on(Act::Favorite(id.clone())))
        .button(Button::icon_only("ellipsis", env.t("action.details")).on(Act::Show(id.clone())))
        .button(Button::icon_only("trash-2", env.t("action.delete")).on(Act::Remove(id)).disabled(item.favorite))
}

pub fn rows(history: &History, popup: bool, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let book = lock(&history.book);
    sections(history, &book, env)
        .iter()
        .flat_map(|(_, items)| items)
        .skip(from as usize)
        .take(to.saturating_sub(from) as usize)
        .map(|item| draw(item, popup, env))
        .collect()
}

fn filters(history: &History, book: &Book, env: &Env) -> Node {
    let mut items: Vec<Tab> = ["all", "favorites", "images", "files", "links", "colors"]
        .into_iter()
        .map(|id| Tab { id: id.to_owned(), label: env.t(&format!("filter.{id}")).to_owned(), ..Tab::default() })
        .collect();
    let mut tags: Vec<(String, usize)> = Vec::new();
    for tag in book.items.iter().filter(|item| !item.masked).flat_map(|item| &item.tags) {
        match tags.iter_mut().find(|(known, _)| known.to_lowercase() == tag.to_lowercase()) {
            Some((_, count)) => *count += 1,
            None => tags.push((tag.clone(), 1)),
        }
    }
    tags.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    items.extend(tags.into_iter().take(TAG_TABS).map(|(tag, _)| {
        let label = format!("#{tag}");
        Tab { id: label.clone(), label, ..Tab::default() }
    }));
    let active = if history.screen.filter.is_empty() { "all" } else { &history.screen.filter };
    tabs(active, items).name(env.t("page.filters")).on(Act::Filter).into()
}

fn notice(notice: &Notice, env: &Env) -> Node {
    let (words, tone) = match notice {
        Notice::Copied => (env.t("notice.copied").to_owned(), Tone::Good),
        Notice::Missing => (env.t("notice.missing").to_owned(), Tone::Warn),
        Notice::NotCopied => (env.t("notice.notCopied").to_owned(), Tone::Warn),
        Notice::NotRead => (env.t("notice.notRead").to_owned(), Tone::Warn),
        Notice::NotOpened => (env.t("notice.notOpened").to_owned(), Tone::Warn),
        Notice::NotWritten => (env.t("notice.notWritten").to_owned(), Tone::Warn),
        Notice::SetAside(file) => (env.tf("notice.setAside", &[("file", file)]), Tone::Warn),
    };
    text(words).tone(tone).into()
}

fn nothing(history: &History, book: &Book, env: &Env) -> Node {
    if !book.loaded {
        return empty(env.t("empty.loading")).kind(EmptyKind::Loading).into();
    }
    if !history.screen.query.trim().is_empty() {
        return empty(env.t("empty.search")).kind(EmptyKind::NoMatch).into();
    }
    if only(&history.screen.filter) == Only::Favorites && !book.items.iter().any(|item| is(item, Only::Favorites)) {
        return empty(env.t("empty.favorites")).into();
    }
    if book.items.is_empty() {
        return empty(env.t("empty.all")).hint(env.t("empty.hint")).into();
    }
    empty(env.t("empty.search")).kind(EmptyKind::NoMatch).into()
}

fn ways(item: &Item, popup: bool, env: &Env) -> Vec<Node> {
    let id = item.id.clone();
    let paste = |label: &str, ask: Ask| button(env.t(label)).on(Act::Paste(id.clone(), ask));
    let rich = item.kind == Kind::Text && item.long;
    let mut actions: Vec<Node> = Vec::new();
    if popup {
        actions.push(paste("action.paste", Ask::default()).primary().into());
        actions.push(paste("action.pasteEnter", Ask { enter: true, ..Ask::default() }).into());
        if rich {
            actions.push(paste("action.pastePlain", Ask { plain: true, ..Ask::default() }).into());
        }
    }
    let copy = button(env.t("action.copy")).on(Act::Copy(id.clone()));
    actions.push(if popup { copy.into() } else { copy.primary().into() });
    if rich {
        actions.push(button(env.t("action.copyPlain")).on(Act::CopyPlain(id.clone())).into());
    }
    if item.kind != Kind::Text {
        actions.push(button(env.t("action.copyPath")).on(Act::CopyPath(id.clone())).into());
    }
    actions
}

fn detail(item: &Item, popup: bool, env: &Env) -> Node {
    let id = item.id.clone();
    let mut blocks: Vec<Node> = vec![button(env.t("action.back")).icon("arrow-left").ghost().on(Act::Back).into()];
    match item.kind {
        Kind::Text if item.masked => {
            blocks.push(text(item.preview.as_str()).into());
            blocks.push(text(env.t("detail.secret")).tone(Tone::Dim).into());
        }
        Kind::Text => {
            let whole = item.text.as_deref().unwrap_or_default();
            let shown = head(whole, DETAIL_BYTES);
            let mut words = text(shown);
            words.selectable = true;
            blocks.push(words.into());
            if shown.len() < whole.len() {
                blocks.push(text(env.t("detail.more")).tone(Tone::Dim).into());
            }
            if item.truncated {
                blocks.push(text(env.t("detail.truncated")).tone(Tone::Warn).into());
            }
        }
        Kind::Image => blocks.push(text(title(item, env)).into()),
        Kind::Files => {
            let paths = item.files.clone().unwrap_or_default();
            let rows = paths.iter().map(|path| row_item(path.as_str(), path.as_str()));
            blocks.push(List::of("files", rows).name(env.t("detail.files")).into());
        }
    }
    if !item.masked {
        let mut written = item.note.clone();
        for tag in &item.tags {
            written.push_str(" #");
            written.push_str(tag);
        }
        let note = input(NOTE_INPUT, env.t("detail.note"))
            .placeholder(env.t("detail.notePlaceholder"))
            .value(written.trim())
            .submit(Act::Note(id.clone()));
        blocks.push(note.into());
    }
    let mut actions = ways(item, popup, env);
    let star = if item.favorite { "action.unfavorite" } else { "action.favorite" };
    actions.push(button(env.t(star)).on(Act::Favorite(id.clone())).into());
    actions.push(button(env.t("action.delete")).danger().disabled(item.favorite).on(Act::Remove(id)).into());
    blocks.push(row(actions).gap(Size::S).wrap().into());
    column(blocks).gap(Size::S).into()
}

pub fn page(history: &History, popup: bool, env: &Env) -> Node {
    let book = lock(&history.book);
    let mut blocks: Vec<Node> = Vec::new();
    if let Some(shown) = &history.screen.notice {
        blocks.push(notice(shown, env));
    }
    if let Some(item) = history.screen.open.as_ref().and_then(|id| book.find(id)) {
        blocks.push(detail(item, popup, env));
        return column(blocks).gap(Size::S).into();
    }
    let search = input(SEARCH_INPUT, env.t("page.search"))
        .placeholder(env.t("page.searchHint"))
        .value(history.screen.query.as_str())
        .autofocus()
        .on(Act::Search);
    blocks.push(search.into());
    blocks.push(filters(history, &book, env));
    let paused = book.paused(now(env));
    if !book.rules.enabled {
        blocks.push(text(env.t("page.off")).tone(Tone::Dim).into());
    } else if paused {
        let words = text(env.t("page.paused")).tone(Tone::Warn).grow();
        blocks.push(row([words.into(), Node::from(button(env.t("action.resume")).on(Act::Resume))]).into());
    }
    if let Some((deadline, items)) = &book.undo
        && now(env) <= *deadline
    {
        let words = text(env.tf("page.removed", &[("n", &items.len())])).grow();
        blocks.push(row([words.into(), Node::from(button(env.t("action.undo")).on(Act::Undo))]).into());
    }
    let groups = sections(history, &book, env);
    let total: usize = groups.iter().map(|(_, items)| items.len()).sum();
    let mut table = list(LIST, u32::try_from(total).unwrap_or(u32::MAX))
        .name(env.t("page.list"))
        .empty(nothing(history, &book, env));
    if history.screen.query.is_empty() {
        table = table.digits(0);
    }
    for (key, items) in groups {
        table = table.group(key, env.t(key), u32::try_from(items.len()).unwrap_or(u32::MAX));
    }
    blocks.push(table.into());
    if !book.items.is_empty() {
        let mut tools: Vec<Node> = vec![
            button(env.t("action.clear")).ghost().confirm(env.t("action.confirmClear")).on(Act::Clear).into(),
        ];
        if book.rules.enabled && !paused {
            tools.push(button(env.t("action.pause")).ghost().on(Act::Pause).into());
        }
        blocks.push(row(tools).gap(Size::S).into());
    }
    column(blocks).gap(Size::S).into()
}
