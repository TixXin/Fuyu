use fuyu_contracts_search::source::Action;
use fuyu_plugin::view::{
    Align, Button, EmptyKind, Icon, IconSource, List, Radius, SendWhen, Size, badge, button, column, empty, icon, image, input, menu,
    menu_item, row, row_item, text,
};
use fuyu_plugin::{Env, Node, Row};

use crate::book::{Book, Question};
use crate::icons::Icons;
use crate::mine::{Fallback, Pin, Place};
use crate::own::path_of;
use crate::rank::Shown;
use crate::{Act, INPUT, LIST, Notice, Screen};

const SLOT_CHARS: usize = 14;
const ICON: u32 = 16;

pub fn picture(name: &str, or: &str) -> IconSource {
    let name = if name.is_empty() { or } else { name };
    if let Some(emoji) = name.strip_prefix("emoji:") {
        return IconSource::Emoji(emoji.to_owned());
    }
    if let Some(ending) = name.strip_prefix("file:") {
        return IconSource::FileType(ending.to_owned());
    }
    IconSource::Name(if name.is_empty() { "circle-dot" } else { name }.to_owned())
}

fn own_icon(icons: &Icons, place: &Place) -> Option<String> {
    path_of(place).and_then(|path| icons.of(path)).map(|blob| format!("blob:{blob}"))
}

fn lead(icons: &Icons, place: &Place, title: &str, icon: IconSource) -> Node {
    match own_icon(icons, place) {
        Some(blob) => image(blob, title).width(ICON).ratio(1.0).contain().radius(Radius::Small).into(),
        None => Icon::of(icon).into(),
    }
}

fn shortcut(env: &Env, slot: usize) -> String {
    if env.system() == "macos" { format!("Ctrl+{slot}") } else { format!("Alt+{slot}") }
}

fn brief(title: &str) -> String {
    match title.char_indices().nth(SLOT_CHARS) {
        Some((at, _)) => format!("{}…", &title[..at]),
        None => title.to_owned(),
    }
}

fn fresh<'a>(book: &'a Book, pin: &'a Pin) -> (&'a str, &'a str, &'a str) {
    match book.item(&pin.place) {
        Some(item) => (&item.title, &item.subtitle, &item.icon),
        None => (&pin.title, &pin.subtitle, &pin.icon),
    }
}

fn slot(book: &Book, icons: &Icons, pin: &Pin, at: usize, env: &Env) -> Node {
    let (title, subtitle, icon) = fresh(book, pin);
    let or = book.find(&pin.place.who).map_or("", |kept| kept.source.icon.as_str());
    let name = if subtitle.is_empty() { title.to_owned() } else { format!("{title} · {subtitle}") };
    let mut slot = button(brief(title)).shortcut(shortcut(env, at + 1)).on(Act::Do(pin.place.clone(), String::new()));
    slot.icon = Some(own_icon(icons, &pin.place).map_or_else(|| picture(icon, or), IconSource::Asset));
    slot.name = name;
    slot.into()
}

fn shelf(book: &Book, icons: &Icons, env: &Env) -> Option<Node> {
    let pins = &book.pins.0;
    if pins.is_empty() {
        return None;
    }
    let last = pins.len() - 1;
    let items = pins.iter().enumerate().map(|(at, pin)| {
        let id = pin.place.key();
        let shift = |left: bool| Act::Shift(pin.place.clone(), left);
        let mut inside = Vec::new();
        if at > 0 {
            inside.push(menu_item(format!("left:{id}"), env.t("pins.left")).icon("arrow-left").on(shift(true)));
        }
        if at < last {
            inside.push(menu_item(format!("right:{id}"), env.t("pins.right")).icon("arrow-right").on(shift(false)));
        }
        inside.push(menu_item(format!("unpin:{id}"), env.t("pins.unpin")).icon("pin-off").on(Act::Pin(pin.place.clone())));
        let mut item = menu_item(format!("pin:{id}"), fresh(book, pin).0);
        item.inside = menu("", inside).groups;
        item
    });
    let head = row([
        Node::from(text(env.t("pins.title")).dim().size(Size::S).grow()),
        menu(env.t("pins.edit"), items).size(Size::S).into(),
    ]);
    let slots = pins.iter().enumerate().map(|(at, pin)| slot(book, icons, pin, at, env));
    Some(column([Node::from(head.align(Align::Center)), row(slots).wrap().gap(Size::S).into()]).gap(Size::S).into())
}

fn actions<'a>(book: &'a Book, shown: &'a Shown) -> &'a [Action] {
    if shown.item.actions.is_empty() {
        book.find(&shown.place.who).map_or(&[], |kept| &kept.source.actions)
    } else {
        &shown.item.actions
    }
}

fn result(book: &Book, icons: &Icons, shown: &Shown, env: &Env) -> Row {
    let Shown { place, item } = shown;
    let kept = book.find(&place.who);
    let (title, or) = kept.map_or(("", ""), |kept| (kept.source.title.as_str(), kept.source.icon.as_str()));
    let run = Act::Do(place.clone(), String::new());
    let pinned = book.pins.has(place);
    let (pin_icon, pin_name) = if pinned { ("pin-off", env.t("pins.unpin")) } else { ("pin", env.t("pins.pin")) };
    let falls = if book.fallbacks.has(place) { "fallback.remove" } else { "fallback.add" };
    let own = actions(book, shown).iter().map(|action| {
        let made = menu_item(format!("do:{}", action.id), &action.title).on(Act::Do(place.clone(), action.id.clone()));
        if action.icon.is_empty() { made } else { made.icon(&action.icon) }
    });
    let first = menu_item("run", env.t("row.run")).icon("corner-down-left").on(&run);
    let made = row_item(place.key(), &item.title)
        .lead(lead(icons, place, &item.title, picture(&item.icon, or)))
        .trail(badge(title))
        .button(Button::icon_only(pin_icon, pin_name).on(Act::Pin(place.clone())))
        .on(run)
        .menu(menu(env.t("row.menu"), [first].into_iter().chain(own)).group("", [
            menu_item("pin", pin_name).icon(pin_icon).on(Act::Pin(place.clone())),
            menu_item("fallback", env.t(falls)).icon("life-buoy").shortcut("Alt+F").on(Act::Fall(place.clone())),
        ]));
    if item.subtitle.is_empty() { made } else { made.meta(text(&item.subtitle).dim().lines(1)) }
}

fn last_resort(book: &Book, icons: &Icons, fallback: &Fallback, typed: &str, env: &Env) -> Row {
    let with = env.tf("fallback.with", &[("text", &typed)]);
    let (title, subtitle, icon) = match fallback {
        Fallback::Builtin { .. } => (env.tf("fallback.web", &[("text", &typed)]), env.t("fallback.webHint").to_owned(), picture("globe", "")),
        Fallback::Url { title, .. } => (title.clone(), with, picture("globe", "")),
        Fallback::Entry { place, title, subtitle, icon } => {
            let or = book.find(&place.who).map_or("zap", |kept| kept.source.icon.as_str());
            (title.clone(), if subtitle.is_empty() { with } else { subtitle.clone() }, picture(icon, or))
        }
    };
    let key = fallback.key();
    let lead = match fallback {
        Fallback::Entry { place, .. } => lead(icons, place, &title, icon),
        _ => Icon::of(icon).into(),
    };
    row_item(&key, title)
        .lead(lead)
        .meta(text(subtitle).dim().lines(1))
        .on(Act::Resort(key.clone()))
        .menu(menu(env.t("row.menu"), [
            menu_item("run", env.t("row.run")).icon("corner-down-left").on(Act::Resort(key.clone())),
            menu_item("fallback", env.t("fallback.remove")).icon("x").shortcut("Alt+F").on(Act::DropResort(key)),
        ]))
}

fn said(notice: &Notice, env: &Env) -> String {
    match notice {
        Notice::Failed(why) => env.tf("notice.failed", &[("why", why)]),
        Notice::Said(words) => words.clone(),
        Notice::Full => env.t("notice.full").to_owned(),
        Notice::FallbacksFull => env.t("notice.fallbacksFull").to_owned(),
        Notice::NotOpened => env.t("notice.notOpened").to_owned(),
        Notice::NotSaved => env.t("notice.notSaved").to_owned(),
        Notice::Added(title) => env.tf("notice.added", &[("title", title)]),
        Notice::Removed(title) => env.tf("notice.removed", &[("title", title)]),
        Notice::Restored => env.t("notice.restored").to_owned(),
        Notice::SetAside => env.t("notice.setAside").to_owned(),
    }
}

fn bar(book: &Book, screen: &Screen, waiting: bool, env: &Env) -> Node {
    let scope = screen.input.only.as_ref().and_then(|who| book.find(who));
    let lead = if waiting { icon("loader-circle").spin().name(env.t("page.looking")) } else { icon("search") };
    let before: Node = match scope {
        Some(kept) => {
            let only = env.tf("page.only", &[("source", &kept.source.title)]);
            row([Node::from(lead), badge(only).into()]).align(Align::Center).gap(Size::S).into()
        }
        None => lead.into(),
    };
    let made = input(INPUT, env.t("page.input"))
        .value(&screen.text)
        .placeholder(env.t("page.placeholder"))
        .send(SendWhen::Every)
        .autofocus()
        .before(before)
        .on(Act::Typed)
        .submit(Act::Enter);
    if screen.text.is_empty() {
        made.into()
    } else {
        made.after(Button::icon_only("x", env.t("page.clear")).on(Act::Clear)).into()
    }
}

pub fn page(book: &Book, icons: &Icons, screen: &Screen, env: &Env) -> Node {
    let blank = screen.input.is_blank();
    let waiting = screen.question.and_then(|number| book.questions.get(&number)).is_some_and(Question::is_open);
    let missing = env.tf("page.none", &[("text", &screen.input.text)]);
    let resorts = crate::resorts(book, screen);
    let count = |rows: usize| u32::try_from(rows).unwrap_or(u32::MAX);
    let rows = screen.shown.iter().map(|shown| result(book, icons, shown, env));
    let rows = rows.chain(resorts.iter().map(|one| last_resort(book, icons, one, &screen.input.text, env)));
    let mut list = List::of(LIST, rows).name(env.t("page.results")).keys_from(INPUT);
    if !screen.shown.is_empty() && (blank || !resorts.is_empty()) {
        let title = if blank { "page.recent" } else { "page.results" };
        list = list.group("found", env.t(title), count(screen.shown.len())).group_badge("found", "");
    }
    if !resorts.is_empty() {
        let title = if screen.shown.is_empty() { "fallback.empty" } else { "fallback.title" };
        list = list.group("resorts", env.t(title), count(resorts.len())).group_badge("resorts", "");
    }
    let nothing = if !book.loaded {
        empty(env.t("page.opening")).kind(EmptyKind::Loading)
    } else if blank {
        empty(env.t("page.idle"))
    } else if waiting {
        empty(env.t("page.looking")).kind(EmptyKind::Loading)
    } else if book.fallbacks.list().iter().any(Fallback::shows) || screen.input.is_scoped() {
        empty(&missing).kind(EmptyKind::NoMatch)
    } else {
        empty(&missing).kind(EmptyKind::NoMatch).action(button(env.t("fallback.restore")).on(Act::Restore))
    };
    let mut parts = vec![bar(book, screen, waiting, env)];
    if blank {
        parts.extend(shelf(book, icons, env));
    }
    parts.push(column([list.empty(nothing)]).grow().into());
    let status = match &screen.notice {
        Some(notice) => Some(said(notice, env)),
        None if screen.shown.is_empty() && !resorts.is_empty() && waiting => Some(env.t("page.looking").to_owned()),
        None if screen.shown.is_empty() && !resorts.is_empty() => Some(missing),
        None => None,
    };
    parts.extend(status.map(|status| text(status).dim().size(Size::S).lines(2).into()));
    column(parts).gap(Size::S).grow().into()
}
