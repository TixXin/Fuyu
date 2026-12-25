use fuyu_plugin::view::{
    Align, Button, Empty, EmptyKind, Icon, IconSource, List, Row, SendWhen, Size, Tone, badge, button, column, empty, icon, input, menu,
    menu_item, row, row_item, text,
};
use fuyu_plugin::{Env, Node};

use crate::find::Status;
use crate::model::{Hit, ending, native, shorten, spans};
use crate::tools::Tool;
use crate::{Act, FileSearch, Notice, limit};

pub const INPUT: &str = "q";
pub const LIST: &str = "files";
pub const CHIPS: [(&str, &str); 5] = [("pdf", ".pdf"), ("doc", ".docx"), ("image", ".png"), ("note", ".md"), ("sheet", ".xlsx")];

pub fn picture(hit: &Hit) -> IconSource {
    match ending(hit.name()) {
        _ if hit.dir => IconSource::Name("folder".into()),
        Some(ending) => IconSource::FileType(ending),
        None => IconSource::Name("file".into()),
    }
}

fn mac(env: &Env) -> bool {
    env.system() == "macos"
}

fn hit_row(plugin: &FileSearch, hit: &Hit, query: &str, env: &Env) -> Row {
    let windows = env.system() == "windows";
    let open = Act::Open(hit.path.clone(), query.to_owned());
    let reveal = Act::Reveal(hit.path.clone(), query.to_owned());
    let said = env.t(if mac(env) { "row.revealMac" } else { "row.reveal" });
    let folder = native(&shorten(hit.folder(), &plugin.home), windows);
    let mut made = row_item(&hit.path, hit.name())
        .lead(Icon::of(picture(hit)))
        .meta(text(folder).dim().lines(1))
        .button(Button::icon_only("folder-open", said).on(&reveal))
        .on(&open)
        .menu(menu(env.t("row.menu"), [
            menu_item("open", env.t("row.open")).icon("corner-down-left").on(&open),
            menu_item("reveal", said).icon("folder-open").shortcut("Ctrl+Enter").on(&reveal),
        ]));
    made.title = spans(hit.name(), query);
    made
}

fn results(plugin: &FileSearch, hits: &[Hit], query: &str, env: &Env) -> Node {
    let rows = hits.iter().map(|hit| hit_row(plugin, hit, query, env));
    List::of(LIST, rows).name(env.t("page.results")).keys_from(INPUT).into()
}

fn head(title: &str, count: String) -> Node {
    row([Node::from(text(title).dim().size(Size::S).grow()), badge(count).into()]).align(Align::Center).into()
}

fn blank(title: &str, kind: EmptyKind) -> Node {
    let made: Empty = empty(title).kind(kind);
    made.into()
}

fn missing(plugin: &FileSearch, status: &Status, env: &Env) -> Node {
    let retry = button(env.t("missing.retry")).icon("refresh-cw").on(Act::Retry);
    let download = button(env.t("missing.download")).icon("external-link").primary().on(Act::Download);
    let line = |key: &str| Node::from(text(env.t(key)));
    let aside = |key: &str| Node::from(text(env.t(key)).dim().size(Size::S));
    let (mut lines, buttons): (Vec<Node>, Vec<Node>) = match status {
        Status::NoEverything => (vec![line("missing.everything"), aside("missing.lite")], vec![download.into(), retry.into()]),
        Status::NoEs => (vec![line("missing.es"), aside("missing.lite")], vec![download.into(), retry.into()]),
        Status::NotRunning => {
            let installed = plugin.shown.tools.as_ref().is_some_and(|tools| tools.everything.path.is_some());
            let launch = installed.then(|| Node::from(button(env.t("missing.start")).icon("play").primary().on(Act::Start)));
            (vec![line("missing.stopped")], launch.into_iter().chain([retry.into()]).collect())
        }
        Status::Unsupported => (vec![line("missing.unsupported")], Vec::new()),
        Status::Timeout => (vec![line("missing.failed"), aside("missing.timeout")], vec![retry.into()]),
        Status::Failed(why) => (vec![line("missing.failed"), text(why).dim().size(Size::S).into()], vec![retry.into()]),
        Status::Ok => (Vec::new(), Vec::new()),
    };
    if !buttons.is_empty() {
        lines.push(row(buttons).wrap().gap(Size::S).into());
    }
    column(lines).gap(Size::S).into()
}

fn said(notice: &Notice, env: &Env) -> String {
    match notice {
        Notice::Network => env.t("notice.network").to_owned(),
        Notice::Gone => env.t("notice.gone").to_owned(),
        Notice::Failed(why) => env.tf("notice.failed", &[("why", why)]),
        Notice::Download(why) => env.tf("notice.download", &[("why", why)]),
    }
}

fn body(plugin: &FileSearch, env: &Env) -> Vec<Node> {
    let shown = &plugin.shown;
    if plugin.query.is_empty() {
        if env.setting::<bool>("showRecent") && !plugin.recent.is_empty() {
            let count = plugin.recent.len().to_string();
            return vec![head(env.t("page.recent"), count), results(plugin, &plugin.recent, "", env)];
        }
        return vec![blank(env.t("page.idle"), EmptyKind::Nothing)];
    }
    let searching = plugin.searching.is_some();
    if shown.status != Status::Ok && !searching {
        return vec![missing(plugin, &shown.status, env)];
    }
    if shown.hits.is_empty() {
        let (title, kind) = if searching { ("page.searching", EmptyKind::Loading) } else { ("page.none", EmptyKind::NoMatch) };
        return vec![blank(env.t(title), kind)];
    }
    let more = if shown.more { "+" } else { "" };
    let mut made = vec![head(env.t("page.results"), format!("{}{more}", shown.hits.len())), results(plugin, &shown.hits, &shown.query, env)];
    if shown.more {
        made.push(text(env.tf("page.more", &[("count", &limit(env))])).dim().size(Size::S).into());
    }
    made
}

pub fn page(plugin: &FileSearch, env: &Env) -> Node {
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
    let chips = CHIPS.iter().enumerate().map(|(at, (name, ending))| {
        let mut chip = button(env.t(&format!("chip.{name}"))).on(Act::Chip(at));
        chip.size = Size::S;
        if plugin.query == *ending {
            chip = chip.primary();
        }
        chip
    });
    let mut settings = Button::icon_only("settings-2", env.t("page.settings")).on(Act::Settings);
    settings.size = Size::S;
    let mut made: Vec<Node> = vec![field.into(), row(chips.chain([settings])).wrap().gap(Size::S).into()];
    if let Some(notice) = &plugin.notice {
        made.push(text(said(notice, env)).tone(Tone::Warn).into());
    }
    made.extend(body(plugin, env));
    made.push(text(env.t(if mac(env) { "page.keysMac" } else { "page.keys" })).dim().size(Size::S).into());
    column(made).gap(Size::S).into()
}

fn tool_line(name: &str, tool: &Tool, none: &str, env: &Env) -> Node {
    let windows = env.system() == "windows";
    let line = match &tool.path {
        Some(path) => {
            let key = if tool.custom_missing { "tools.fallback" } else { "tools.using" };
            env.tf(key, &[("tool", &name), ("path", &native(path, windows))])
        }
        None if tool.custom_missing => env.tf("tools.wrong", &[("tool", &name)]),
        None => env.t(none).to_owned(),
    };
    let tone = if tool.custom_missing || tool.path.is_none() { Tone::Warn } else { Tone::Dim };
    text(line).tone(tone).into()
}

pub fn settings(plugin: &FileSearch, env: &Env) -> Node {
    if env.system() != "windows" {
        let key = if mac(env) { "tools.mac" } else { "missing.unsupported" };
        return text(env.t(key)).dim().into();
    }
    let mut lines: Vec<Node> = vec![text(env.t("tools.windows")).dim().into()];
    match &plugin.looked {
        Some(tools) => {
            lines.push(tool_line("Everything", &tools.everything, "tools.noEverything", env));
            lines.push(tool_line("es.exe", &tools.es, "tools.noEs", env));
        }
        None => lines.push(text(env.t("tools.looking")).dim().into()),
    }
    if let Some(notice) = &plugin.notice {
        lines.push(text(said(notice, env)).tone(Tone::Warn).into());
    }
    let again = button(env.t("tools.again")).icon("refresh-cw").on(Act::Look);
    let download = button(env.t("missing.download")).icon("external-link").on(Act::Download);
    lines.push(row([again, download]).wrap().gap(Size::S).into());
    column(lines).gap(Size::S).into()
}
