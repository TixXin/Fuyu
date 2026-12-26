use fuyu_contracts_clipboard::{Kind, Only};
use fuyu_plugin::view::{SendWhen, 
    Button, Clock, EmptyKind, Icon, IconSource, Image, Radius, Size, Tab, Tone, badge, button, column, empty, icon,
    image, input, list, row, row_item, tabs, text, time_text, toast,
};
use fuyu_plugin::{Env, Node, Row};

use crate::book::{Book, UNDO_MS, lock};
use crate::serve::full_path;
use crate::detail::{detail, peek};
use crate::find::{Query, Shape, day, is, select, shape};
use crate::item::{Item, file_name};
use crate::paste::Ask;
use crate::{Act, History, LIST, Notice, SEARCH_INPUT, menu};

const TAG_TABS: usize = 3;
const THUMB_WIDTH: u32 = 44;
const THUMB_RATIO: f32 = 4.0 / 3.0;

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

pub fn symbol(item: &Item) -> IconSource {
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
        _ => IconSource::Name("file".to_owned()),
    }
}

pub fn title(item: &Item, env: &Env) -> String {
    match (item.kind, &item.image) {
        (Kind::Image, Some(image)) => {
            env.tf("row.image", &[("w", &image.width), ("h", &image.height)])
        }
        _ => item.preview.clone(),
    }
}

pub fn picture(item: &Item, name: &str) -> Option<Image> {
    let hidden = item.masked || item.private || item.missing;
    let held = item.image.as_ref().filter(|_| item.kind != Kind::Text && !hidden)?;
    let inside = |path: &&String| !path.is_empty() && !path.starts_with(['/', '\\']) && !path.contains(':');
    let path = [&held.thumbnail_path, &held.original_path].into_iter().find(inside)?;
    Some(image(format!("data:{path}"), name))
}

fn draw(item: &Item, popup: bool, data_dir: &str, env: &Env) -> Row {
    let id = item.id.clone();
    let star = if item.favorite { "action.unfavorite" } else { "action.favorite" };
    let words = title(item, env);
    let lead: Node = match picture(item, &words) {
        Some(shown) => shown.width(THUMB_WIDTH).ratio(THUMB_RATIO).radius(Radius::Small).into(),
        None => Icon::of(symbol(item)).into(),
    };
    let mut row = row_item(id.clone(), words)
        .lead(lead)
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
    if item.lost {
        row = row.meta(badge(env.t("row.lost")).tone(Tone::Warn));
    }
    if item.favorite {
        row = row.trail(icon("star").size(Size::S).tone(Tone::Accent));
    }
    row.button(Button::icon_only("star", env.t(star)).on(Act::Favorite(id.clone())))
        .button(Button::icon_only("trash-2", env.t("action.delete")).on(Act::Remove(id)).disabled(item.favorite))
        .files(dragged(item, data_dir))
        .menu(menu::row(item, popup, env))
}

fn dragged(item: &Item, data_dir: &str) -> Vec<String> {
    match item.kind {
        Kind::Files => item.files.clone().unwrap_or_default(),
        Kind::Image => item.image.iter().filter(|_| !item.lost).map(|image| full_path(data_dir, &image.original_path)).collect(),
        Kind::Text => Vec::new(),
        _ => Vec::new(),
    }
}

pub fn rows(history: &History, popup: bool, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let book = lock(&history.book);
    sections(history, &book, env)
        .iter()
        .flat_map(|(_, items)| items)
        .skip(from as usize)
        .take(to.saturating_sub(from) as usize)
        .map(|item| draw(item, popup, &book.data_dir, env))
        .collect()
}

fn filters(history: &History, book: &Book, env: &Env) -> Node {
    let mut items: Vec<Tab> = ["all", "favorites", "images", "files", "links", "colors"]
        .into_iter()
        .map(|id| Tab::new().with_id(id.to_owned()).with_label(env.t(&format!("filter.{id}")).to_owned()))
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
        Tab::new().with_id(label.clone()).with_label(label)
    }));
    let active = if history.screen.filter.is_empty() { "all" } else { &history.screen.filter };
    tabs(active, items).name(env.t("page.filters")).on(Act::Filter).into()
}

pub fn notice(notice: &Notice, env: &Env) -> Node {
    let (words, tone) = match notice {
        Notice::Copied => (env.t("notice.copied").to_owned(), Tone::Good),
        Notice::Missing => (env.t("notice.missing").to_owned(), Tone::Warn),
        Notice::NotCopied => (env.t("notice.notCopied").to_owned(), Tone::Warn),
        Notice::TooLarge => (env.t("notice.tooLarge").to_owned(), Tone::Warn),
        Notice::NotRead => (env.t("notice.notRead").to_owned(), Tone::Warn),
        Notice::NotOpened => (env.t("notice.notOpened").to_owned(), Tone::Warn),
        Notice::TooLong => (env.t("notice.tooLong").to_owned(), Tone::Warn),
        Notice::Blank => (env.t("notice.blank").to_owned(), Tone::Warn),
        Notice::OldUnread => (env.t("notice.oldUnread").to_owned(), Tone::Warn),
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

pub fn page(history: &History, popup: bool, env: &Env) -> Node {
    let book = lock(&history.book);
    let mut blocks: Vec<Node> = Vec::new();
    if let Some(shown) = &history.screen.notice {
        blocks.push(notice(shown, env));
    }
    if history.failures > 0 {
        let words = text(env.t("notice.notWritten")).tone(Tone::Warn).grow();
        let again = button(env.t("notice.saveAgain")).on(Act::Save);
        blocks.push(row([Node::from(words), again.into()]).into());
    }
    if let Some(item) = history.screen.open.as_ref().and_then(|id| book.find(id)) {
        blocks.push(detail(item, &history.screen, popup, env));
        return column(blocks).gap(Size::S).into();
    }
    let search = input(SEARCH_INPUT, env.t("page.search"))
        .placeholder(env.t("page.searchHint"))
        .value(history.screen.query.as_str())
        .autofocus()
        .send(SendWhen::Every)
        .on(Act::Search);
    blocks.push(if popup { search.escape_leaves() } else { search }.into());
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
        let words = env.tf("page.removed", &[("n", &items.len())]);
        if popup {
            let words = text(words).grow();
            blocks.push(row([words.into(), Node::from(button(env.t("action.undo")).on(Act::Undo))]).into());
        } else {
            let id = format!("removed-{deadline}");
            let seconds = u32::try_from(UNDO_MS / 1000).unwrap_or(10);
            blocks.push(toast(id, words).undo(Act::Undo).gone(Act::Gone).seconds(seconds).into());
        }
    }
    if let Some(item) = history.screen.peek.as_ref().and_then(|id| book.find(id)) {
        blocks.push(peek(item, env));
    }
    let groups = sections(history, &book, env);
    let total: usize = groups.iter().map(|(_, items)| items.len()).sum();
    let mut table = list(LIST, u32::try_from(total).unwrap_or(u32::MAX))
        .name(env.t("page.list"))
        .empty(nothing(history, &book, env))
        .peeks(Act::Peek)
        .keys_from(SEARCH_INPUT);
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
