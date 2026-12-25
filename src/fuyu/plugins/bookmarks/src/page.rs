use fuyu_plugin::view::{
    Align, Button, EmptyKind, List, Node, Row, SendWhen, Size, Span, Text, Tone, badge, button, column, empty, icon, input, list, menu,
    menu_item, row, row_item, text, toast,
};
use fuyu_plugin::{Env, view::ROWS_PER_ASK};

use crate::model::{Bookmark, MAX_ROWS, civil_from_days, cut, full_folder, highlight_spans, host_of, inner_folder};
use crate::{Act, Bookmarks, Notice};

pub const PAGE: &str = "main";
pub const INPUT: &str = "query";
pub const LIST: &str = "bookmarks";

const DAY_MS: i64 = 86_400_000;
const ROW_TITLE_CHARS: usize = 200;
const ROW_HOST_CHARS: usize = 120;
const ROW_FOLDER_CHARS: usize = 48;
const DETAIL_TITLE_CHARS: usize = 300;
const DETAIL_URL_CHARS: usize = 500;
const DETAIL_FOLDER_CHARS: usize = 200;

fn mod_prefix(env: &Env) -> &'static str {
    if env.system() == "macos" { "Cmd+" } else { "Ctrl+" }
}

fn offset_ms(env: &Env) -> i64 {
    i64::try_from(env.local_ms()).unwrap_or(0) - i64::try_from(env.now_ms()).unwrap_or(0)
}

fn format_date(ms: i64, env: &Env) -> String {
    let (year, month, day) = civil_from_days(ms.saturating_add(offset_ms(env)).div_euclid(DAY_MS));
    let month = env.t(&format!("month.m{month}")).to_owned();
    env.tf("detail.date", &[("year", &year), ("month", &month), ("day", &day)])
}

fn notice_text(notice: &Notice, env: &Env) -> (String, Tone) {
    match notice {
        Notice::Gone => (env.t("notice.gone").to_owned(), Tone::Warn),
        Notice::OpenFailed(why) => (env.tf("notice.openFailed", &[("why", why)]), Tone::Danger),
        Notice::CopyFailed(why) => (env.tf("notice.copyFailed", &[("why", why)]), Tone::Danger),
    }
}

fn maybe_toast(plugin: &Bookmarks, env: &Env) -> Option<Node> {
    let item = plugin.toast.as_ref()?;
    let label = env.t(if item.markdown { "notice.copiedMarkdown" } else { "notice.copiedUrl" });
    Some(toast(&item.id, label).gone(Act::ToastGone).seconds(3).into())
}

pub fn bookmark_row(bookmark: &Bookmark, query: &str, env: &Env) -> Row {
    let prefix = mod_prefix(env);
    let title = cut(&bookmark.title, ROW_TITLE_CHARS);
    let host = cut(&host_of(&bookmark.url), ROW_HOST_CHARS);
    let id = bookmark.id.clone();
    let mut item = row_item(&id, &title)
        .lead(icon("star"))
        .meta(text(host).dim().lines(1))
        .on(Act::Open(id.clone()))
        .menu(menu(env.t("action.menu"), [
            menu_item("open", env.t("action.open")).icon("globe").on(Act::Open(id.clone())),
            menu_item("details", env.t("action.details")).icon("info").shortcut(format!("{prefix}D")).on(Act::Details(id.clone())),
            menu_item("copy-url", env.t("action.copyUrl")).icon("copy").shortcut(format!("{prefix}C")).on(Act::CopyUrl(id.clone())),
            menu_item("copy-markdown", env.t("action.copyMarkdown"))
                .icon("file-text")
                .shortcut(format!("{prefix}Shift+C"))
                .on(Act::CopyMarkdown(id)),
        ]));
    item.title = highlight_spans(&title, query);
    if let Some(folder) = inner_folder(bookmark) {
        item = item.trail(text(cut(folder, ROW_FOLDER_CHARS)).dim().size(Size::S).lines(1));
    }
    item
}

pub fn rows(plugin: &Bookmarks, from: u32, to: u32, env: &Env) -> Vec<Row> {
    let start = from as usize;
    let max_end = start.saturating_add(ROWS_PER_ASK as usize);
    let end = (to as usize).min(plugin.fitted.order.len()).min(max_end);
    if start >= end {
        return Vec::new();
    }
    plugin.fitted.order[start..end]
        .iter()
        .map(|&idx| bookmark_row(&plugin.bookmarks[idx], &plugin.query, env))
        .collect()
}

fn meta_line(label: &str, value: Node) -> Node {
    row([Node::from(text(label).dim().size(Size::S)), value]).wrap().gap(Size::S).align(Align::Between).into()
}

fn detail_view(plugin: &Bookmarks, bookmark: &Bookmark, env: &Env) -> Node {
    let mut back = button(env.t("action.back")).icon("arrow-left").ghost().on(Act::Back);
    back.size = Size::S;
    let top = row([
        Node::from(back),
        badge(bookmark.browser.title()).into(),
        badge(bookmark.profile.as_str()).tone(Tone::Dim).into(),
    ])
    .wrap()
    .gap(Size::S)
    .align(Align::Center);

    let title = text(cut(&bookmark.title, DETAIL_TITLE_CHARS)).bold().lines(3);
    let url_line = text(cut(&bookmark.url, DETAIL_URL_CHARS)).dim().size(Size::S).lines(4);

    let mut meta_rows: Vec<Node> = vec![meta_line(
        env.t("detail.browser"),
        text(format!("{} · {}", bookmark.browser.title(), bookmark.profile)).lines(1).into(),
    )];
    let folder = full_folder(bookmark);
    if !folder.is_empty() {
        meta_rows.push(meta_line(env.t("detail.folder"), text(cut(&folder, DETAIL_FOLDER_CHARS)).lines(2).into()));
    }
    if let Some(added) = bookmark.added_at {
        let formatted = format_date(added, env);
        meta_rows.push(meta_line(env.t("detail.added"), text(formatted).into()));
    }
    let host = cut(&host_of(&bookmark.url), ROW_HOST_CHARS);
    meta_rows.push(meta_line(env.t("detail.link"), Text::rich([Span::new(host).link(&bookmark.url)]).into()));
    let meta_card = column(meta_rows).card().gap(Size::S);

    let id = bookmark.id.clone();
    let actions = row([
        button(env.t("action.open")).icon("globe").primary().on(Act::Open(id.clone())),
        button(env.t("action.copyUrl")).icon("copy").on(Act::CopyUrl(id.clone())),
        button(env.t("action.copyMarkdown")).icon("file-text").on(Act::CopyMarkdown(id)),
    ])
    .wrap()
    .gap(Size::S);

    let mut children: Vec<Node> = vec![top.into(), title.into(), url_line.into(), meta_card.into(), actions.into()];
    if let Some(notice) = &plugin.notice {
        let (msg, tone) = notice_text(notice, env);
        children.push(text(msg).tone(tone).size(Size::S).into());
    }
    if let Some(item) = maybe_toast(plugin, env) {
        children.push(item);
    }
    column(children).gap(Size::S).into()
}

fn list_body(plugin: &Bookmarks, env: &Env) -> Vec<Node> {
    if plugin.loading && !plugin.loaded_once {
        return vec![empty(env.t("state.loading")).kind(EmptyKind::Loading).into()];
    }
    if plugin.files_found == 0 {
        return vec![
            empty(env.t("state.noBrowser"))
                .hint(env.t("state.noBrowserHint"))
                .icon("star")
                .action(button(env.t("action.retry")).icon("refresh-cw").on(Act::Refresh))
                .into(),
        ];
    }
    if plugin.files_failed >= plugin.files_found && plugin.bookmarks.is_empty() {
        return vec![
            empty(env.t("state.readError"))
                .hint(env.t("state.readErrorHint"))
                .kind(EmptyKind::Failed)
                .action(button(env.t("action.retry")).icon("refresh-cw").on(Act::Refresh))
                .into(),
        ];
    }
    if plugin.bookmarks.is_empty() && plugin.query.trim().is_empty() {
        return vec![
            empty(env.t("state.empty"))
                .icon("star")
                .action(button(env.t("page.refresh")).icon("refresh-cw").on(Act::Refresh))
                .into(),
        ];
    }
    if plugin.fitted.order.is_empty() && plugin.search_halt.is_some() {
        return vec![empty(env.t("state.loading")).kind(EmptyKind::Loading).into()];
    }
    if plugin.fitted.order.is_empty() {
        return vec![empty(env.t("state.noMatch")).kind(EmptyKind::NoMatch).into()];
    }

    let shown = plugin.fitted.order.len();
    let total = plugin.bookmarks.len();
    let summary = if plugin.query.trim().is_empty() && shown == total {
        env.tf("page.countAll", &[("total", &total)])
    } else {
        env.tf("page.count", &[("shown", &shown), ("total", &total)])
    };
    let mut refresh = Button::icon_only("refresh-cw", env.t("page.refresh")).busy(plugin.loading).on(Act::Refresh);
    refresh.size = Size::S;
    let mut header_nodes: Vec<Node> = vec![text(summary).dim().size(Size::S).grow().into()];
    if plugin.fitted.capped {
        header_nodes.push(badge(env.tf("page.capped", &[("max", &MAX_ROWS)])).tone(Tone::Dim).into());
    }
    header_nodes.push(refresh.into());
    let header = row(header_nodes).wrap().gap(Size::S).align(Align::Center);

    let mut made: List = list(LIST, shown as u32).name(env.t("page.list")).keys_from(INPUT);
    for &(browser, count) in &plugin.fitted.groups {
        made = made.group(browser.id(), browser.title(), count);
    }

    let hint_key = if env.system() == "macos" { "page.keysMac" } else { "page.keys" };
    vec![header.into(), made.into(), text(env.t(hint_key)).dim().size(Size::S).into()]
}

fn list_view(plugin: &Bookmarks, env: &Env) -> Node {
    let mut field = input(INPUT, env.t("page.input"))
        .value(&plugin.query)
        .placeholder(env.t("page.placeholder"))
        .send(SendWhen::Every)
        .autofocus()
        .before(icon("search"))
        .on(Act::Typed);
    if !plugin.query.is_empty() {
        field = field.after(Button::icon_only("x", env.t("page.clear")).on(Act::Clear));
    }

    let mut children: Vec<Node> = vec![field.into()];
    if plugin.files_failed > 0 && plugin.files_failed < plugin.files_found {
        let msg = env.tf("notice.partialRead", &[("n", &plugin.files_failed)]);
        children.push(text(msg).tone(Tone::Warn).size(Size::S).into());
    }
    if let Some(notice) = &plugin.notice {
        let (msg, tone) = notice_text(notice, env);
        children.push(text(msg).tone(tone).size(Size::S).into());
    }
    children.extend(list_body(plugin, env));
    if let Some(item) = maybe_toast(plugin, env) {
        children.push(item);
    }
    column(children).gap(Size::S).into()
}

pub fn view(plugin: &Bookmarks, env: &Env) -> Node {
    if let Some(bookmark) = plugin.selected_detail() {
        detail_view(plugin, bookmark, env)
    } else {
        list_view(plugin, env)
    }
}
