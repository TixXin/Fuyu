use fuyu_plugin::view::{
    Align, Button, Columns, EmptyKind, Icon, IconSource, Look, Radius, SendWhen, Size, badge, button, column, empty, image, input, list,
    menu, menu_item, row, row_item, text, toast,
};
use fuyu_plugin::{Env, Node, Row};

use crate::model::{Ranked, key, twins};
use crate::quick::{Item, MOST, Target, title};
use crate::{Act, Asking, INPUT, LIST, Launcher, Notice, QUICK};

const ROW_ICON: u32 = 24;
const TILE_ICON: u32 = 36;
const TILE_WIDTH: f32 = 84.0;
const UNDO_SECONDS: u32 = 8;

fn picture(state: &Launcher, path: &str, name: &str, side: u32) -> Node {
    match state.icons.of(path) {
        Some(blob) => image(format!("blob:{blob}"), name).width(side).ratio(1.0).contain().radius(Radius::Small).into(),
        None => fallback("app-window", side).into(),
    }
}

fn fallback(name: &str, side: u32) -> Icon {
    let made = Icon::of(IconSource::Name(name.to_owned()));
    if side >= TILE_ICON { made.size(Size::L) } else { made }
}

fn target_name(target: Target, env: &Env) -> String {
    env.t(&format!("quick.{}", target.id())).to_owned()
}

fn item_name(state: &Launcher, item: &Item, env: &Env) -> String {
    match item {
        Item::Builtin { builtin } => target_name(*builtin, env),
        Item::App { path, name } => title(path, state.catalog.name(path).unwrap_or(name)),
    }
}

fn tile(state: &Launcher, item: &Item, at: usize, last: usize, env: &Env) -> Row {
    let id = item.key();
    let name = item_name(state, item, env);
    let lead = match item {
        Item::Builtin { builtin } => fallback(builtin.icon(), TILE_ICON).into(),
        Item::App { path, .. } => picture(state, path, &name, TILE_ICON),
    };
    let mut moves = Vec::new();
    if at > 0 {
        moves.push(menu_item(format!("left:{id}"), env.t("quick.left")).icon("arrow-left").on(Act::Shift(id.clone(), true)));
    }
    if at < last {
        moves.push(menu_item(format!("right:{id}"), env.t("quick.right")).icon("arrow-right").on(Act::Shift(id.clone(), false)));
    }
    moves.push(menu_item("remove", env.t("quick.remove")).icon("x").on(Act::Drop(id.clone())));
    let first = menu_item("open", env.t("row.open")).icon("external-link").on(Act::Tile(id.clone()));
    row_item(id.clone(), name).lead(lead).on(Act::Tile(id.clone())).menu(menu(env.t("row.menu"), [first]).group("", moves))
}

fn tiles(state: &Launcher, env: &Env) -> Node {
    let items = state.items();
    let last = items.len().saturating_sub(1);
    let rows = items.iter().enumerate().map(|(at, item)| tile(state, item, at, last, env));
    fuyu_plugin::view::List::of(QUICK, rows)
        .name(env.t("quick.title"))
        .grid(Columns::Least(TILE_WIDTH))
        .look(Look::Tile)
        .sorts(Act::Sort)
        .into()
}

fn restores(state: &Launcher, env: &Env) -> Vec<Node> {
    if state.items().len() >= MOST {
        return Vec::new();
    }
    let hidden = state.hidden_targets().into_iter();
    hidden
        .map(|target| {
            let label = env.tf("quick.restore", &[("name", &target_name(target, env))]);
            button(label).icon("plus").ghost().on(Act::Restore(target)).into()
        })
        .collect()
}

fn shortcuts(state: &Launcher, env: &Env) -> Vec<Node> {
    let head = row([
        Node::from(text(env.t("quick.title")).dim().size(Size::S).grow()),
        Button::icon_only("settings-2", env.t("page.manage")).ghost().on(Act::Manage).into(),
    ])
    .align(Align::Center);
    let mut parts = vec![head.into()];
    if state.items().is_empty() {
        parts.push(text(env.t("quick.empty")).dim().size(Size::S).into());
    } else {
        parts.push(tiles(state, env));
    }
    let restores = restores(state, env);
    if !restores.is_empty() {
        parts.push(row(restores).wrap().gap(Size::S).into());
    }
    parts
}

fn said(notice: &Notice, env: &Env) -> String {
    match notice {
        Notice::Failed(why) => env.tf("notice.failed", &[("why", why)]),
        Notice::Cleared => env.t("notice.cleared").to_owned(),
        Notice::Rescanned(count) => env.tf("notice.rescanned", &[("count", count)]),
        Notice::NoFolder => env.t("notice.noFolder").to_owned(),
        Notice::Full => env.tf("notice.full", &[("most", &MOST)]),
        Notice::NotProgram => env.t("notice.notProgram").to_owned(),
        Notice::Temporary => env.t("notice.temporary").to_owned(),
        Notice::Added(name) => env.tf("notice.added", &[("name", name)]),
    }
}

pub fn status(state: &Launcher, env: &Env) -> Option<Node> {
    state.screen.notice.as_ref().map(|notice| text(said(notice, env)).dim().size(Size::S).lines(3).into())
}

fn printable(path: &str) -> String {
    let hidden = |letter: char| {
        letter.is_control() || matches!(letter, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    path.chars().filter(|letter| !hidden(*letter)).collect()
}

pub fn question(asking: &Asking, env: &Env) -> Node {
    let buttons = row([
        Node::from(button(env.t("ask.cancel")).ghost().on(Act::Deny)),
        button(env.t("ask.open")).primary().on(Act::Allow).into(),
    ])
    .gap(Size::S);
    column([
        Node::from(text(env.t("ask.title"))),
        text(env.t("ask.body")).dim().size(Size::S).lines(6).into(),
        text(printable(&asking.what)).size(Size::S).lines(4).into(),
        buttons.into(),
    ])
    .gap(Size::S)
    .into()
}

fn toasted(state: &Launcher, env: &Env) -> Option<Node> {
    let path = state.screen.hidden.as_ref()?;
    let name = title(path, state.catalog.name(path).unwrap_or_default());
    let words = env.tf("notice.hidden", &[("name", &name)]);
    Some(toast(format!("hidden:{}", key(path)), words).undo(Act::Undo).gone(Act::Gone).seconds(UNDO_SECONDS).into())
}

fn bar(state: &Launcher, env: &Env) -> Node {
    let made = input(INPUT, env.t("page.input"))
        .value(&state.screen.query)
        .placeholder(env.t("page.placeholder"))
        .send(SendWhen::Every)
        .autofocus()
        .before(fuyu_plugin::view::icon("search"))
        .on(Act::Typed)
        .submit(Act::Enter);
    if state.screen.query.is_empty() {
        made.into()
    } else {
        made.after(Button::icon_only("x", env.t("page.clear")).on(Act::Clear)).into()
    }
}

fn nothing(state: &Launcher, env: &Env) -> Node {
    let catalog = &state.catalog;
    let searching = !state.screen.query.trim().is_empty();
    if let Some(why) = &catalog.failed {
        let words = env.tf("page.failed", &[("why", why)]);
        return empty(words).action(button(env.t("page.rescan")).on(Act::Rescan)).into();
    }
    if !catalog.loaded {
        return empty(env.t("page.scanning")).kind(EmptyKind::Loading).into();
    }
    if catalog.entries.is_empty() {
        return empty(env.t("page.none")).action(button(env.t("page.rescan")).on(Act::Rescan)).into();
    }
    if searching {
        empty(env.t("page.noMatch")).kind(EmptyKind::NoMatch).into()
    } else {
        empty(env.t("page.idle")).into()
    }
}

pub fn page(state: &Launcher, env: &Env) -> Node {
    let mut parts = vec![bar(state, env)];
    if let Some(asking) = &state.screen.asking {
        parts.push(question(asking, env));
    }
    let searching = !state.screen.query.trim().is_empty();
    if !searching {
        parts.extend(shortcuts(state, env));
    }
    let shown = state.shown(env);
    if !searching && !shown.is_empty() {
        let heading = if env.setting::<String>("emptyView") == "all" { "page.all" } else { "page.recent" };
        parts.push(text(env.t(heading)).dim().size(Size::S).into());
    }
    let count = u32::try_from(shown.len()).unwrap_or(u32::MAX);
    let apps = list(LIST, count).name(env.t("page.results")).keys_from(INPUT).empty(nothing(state, env));
    parts.push(column([apps]).grow().into());
    parts.extend(status(state, env));
    parts.extend(toasted(state, env));
    column(parts).gap(Size::S).grow().into()
}

fn line(state: &Launcher, one: &Ranked<'_>, folder: bool, env: &Env) -> Row {
    let entry = one.entry;
    let path = entry.path.clone();
    let known = Item::App { path: path.clone(), name: String::new() }.key();
    let kept = state.items().iter().any(|item| item.key() == known);
    let mut inside = vec![menu_item("open", env.t("row.open")).icon("external-link").on(Act::Open(path.clone()))];
    if !kept {
        inside.push(menu_item("keep", env.t("row.keep")).icon("pin").on(Act::Keep(path.clone())));
    }
    inside.push(menu_item("exclude", env.t("row.exclude")).icon("eye-off").on(Act::Exclude(path.clone())));
    let mut made = row_item(path.clone(), &entry.name)
        .lead(picture(state, &path, &entry.name, ROW_ICON))
        .on(Act::Open(path))
        .menu(menu(env.t("row.menu"), inside));
    if folder && !entry.folder.is_empty() {
        made = made.meta(text(&entry.folder).dim().lines(1));
    }
    if one.used.count > 0 && env.setting("showCount") {
        made = made.trail(badge(env.tf("row.count", &[("count", &one.used.count)])));
    }
    made
}

pub fn rows(state: &Launcher, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let shown = state.shown(env);
    let excluded = state.excluded_keys();
    let entries = state.catalog.entries.iter().filter(|entry| !excluded.contains(&key(&entry.path)));
    let twins = twins(entries);
    let folders: bool = env.setting("showFolder");
    shown
        .iter()
        .skip(from as usize)
        .take(to.saturating_sub(from) as usize)
        .map(|one| line(state, one, folders || twins.contains(&one.entry.name.to_lowercase()), env))
        .collect()
}

pub fn widget(state: &Launcher, env: &Env) -> Node {
    let mut parts = Vec::new();
    if let Some(asking) = &state.screen.asking {
        parts.push(question(asking, env));
    } else if state.items().is_empty() {
        parts.push(empty(env.t("quick.empty")).action(button(env.t("quick.add")).on(Act::Manage)).into());
    } else {
        parts.push(tiles(state, env));
    }
    parts.extend(status(state, env));
    column(parts).gap(Size::S).grow().into()
}
