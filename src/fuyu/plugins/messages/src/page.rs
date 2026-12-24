use fuyu_plugin::view::{
    Button, Clock, Size, Span, Stack, Tab, Tone, button, column, empty, icon, list, row, tabs,
    text, time_text, toast,
};
use fuyu_plugin::{Env, Node, Row};

use crate::book::{Item, Kind};
use crate::feed::{Thread, buckets, count_text, threads};
use crate::words::{cut, one_line};
use crate::{Act, FEED, MessagesPlugin, access, inbox, notice, now, offset, panel, reader};

pub const WIDE: u32 = 560;
const PREVIEW: usize = 200;
const MOST_AT_ONCE: usize = 40_000;

pub fn is_inbox(env: &Env) -> bool {
    env.setting::<String>("layout") == "inbox"
}

pub fn clock(at_ms: i64) -> Clock {
    Clock::Ago(u64::try_from(at_ms).unwrap_or_default())
}

pub fn shown<'a>(plugin: &'a MessagesPlugin) -> Vec<Thread<'a>> {
    threads(&plugin.book, plugin.filter.as_deref())
}

pub fn page(plugin: &MessagesPlugin, width: u32, env: &Env) -> Node {
    let mut blocks: Vec<Node> = Vec::new();
    if plugin.panel {
        blocks.push(panel::panel(plugin, env));
    } else if plugin.locked {
        blocks.push(
            empty(env.t("page.locked")).icon("lock")
                .hint(env.t("page.locked-hint"))
                .into(),
        );
    } else {
        let on = plugin.sources_on(env);
        blocks.push(head(plugin, &on, width, env));
        let access = access::notice(plugin, env);
        let blocked = access.is_some();
        blocks.extend(access);
        if on.is_empty() {
            let settings = button(env.t("action.settings")).primary().on(Act::Settings);
            let none = empty(env.t("page.no-sources")).hint(env.t("page.no-sources-hint"));
            blocks.push(none.action(settings).into());
        } else if plugin.book.is_empty() {
            if !blocked {
                blocks.push(empty(env.t("page.empty")).hint(day(plugin, env)).into());
            }
        } else if is_inbox(env) {
            blocks.push(feed(plugin, env));
        } else {
            blocks.push(reader::reader(plugin, &on, width, env));
        }
    }
    let note = plugin.note.as_ref().map(|(id, words)| {
        toast(id.to_string(), words.as_str())
            .gone(Act::NoteGone)
            .into()
    });
    blocks.extend(note);
    column(blocks).padded().gap(Size::M).into()
}

fn day(plugin: &MessagesPlugin, env: &Env) -> String {
    let today = &plugin.today;
    if today.count == 0 || today.day != (now(env) + offset(env)).div_euclid(crate::feed::DAY_MS) {
        return env.t("page.empty-hint").to_owned();
    }
    let minutes = (today.last_ms + offset(env)).rem_euclid(crate::feed::DAY_MS) / 60_000;
    let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    env.tf(
        "page.today",
        &[
            ("n", &today.count),
            ("time", &time),
            ("source", &today.last_source),
        ],
    )
}

fn head(plugin: &MessagesPlugin, on: &[String], width: u32, env: &Env) -> Node {
    let unread = plugin.book.all_unread();
    let with_tabs = !on.is_empty() && !plugin.book.is_empty() && (is_inbox(env) || width < WIDE);
    let title: Node = if unread.count > 0 {
        text(env.tf("page.unread", &[("n", &unread.count)]))
            .bold()
            .grow()
            .into()
    } else {
        text(env.t(if unread.pending {
            "item.hint"
        } else {
            "page.title"
        }))
        .bold()
        .grow()
        .into()
    };
    let mut line = vec![title];
    if unread.any() {
        line.push(
            Button::icon_only("check-check", env.t("action.see-all"))
                .on(Act::See(None))
                .into(),
        );
    }
    if !plugin.book.is_empty() {
        let clear =
            Button::icon_only("trash-2", env.t("action.clear")).confirm(env.t("action.clear-sure"));
        line.push(clear.on(Act::Clear(None)).into());
    }
    line.push(
        Button::icon_only("sliders-horizontal", env.t("action.sources"))
            .on(Act::Panel(true))
            .into(),
    );
    let line = row(line).gap(Size::S);
    if with_tabs {
        column([Node::from(line), source_tabs(plugin, on, env)])
            .gap(Size::S)
            .into()
    } else {
        line.into()
    }
}

fn source_tabs(plugin: &MessagesPlugin, on: &[String], env: &Env) -> Node {
    let all = Tab {
        label: env.t("page.all").to_owned(),
        ..Tab::default()
    };
    let with_items = on
        .iter()
        .filter(|id| !plugin.book.of(id).is_empty() || plugin.filter.as_ref() == Some(id));
    let each = with_items.map(|id| {
        let unread = plugin.book.unread(id);
        let count = (unread.count > 0).then_some(unread.count);
        Tab {
            id: id.clone(),
            label: plugin.name(id, env),
            count,
            dot: unread.pending && count.is_none(),
        }
    });
    let active = plugin.filter.clone().unwrap_or_default();
    tabs(active, std::iter::once(all).chain(each))
        .name(env.t("page.by-source"))
        .on(Act::Filter(None))
        .into()
}

pub fn feed(plugin: &MessagesPlugin, env: &Env) -> Node {
    let threads = shown(plugin);
    let total = u32::try_from(threads.len()).unwrap_or(u32::MAX);
    let mut made = list(FEED, total)
        .name(env.t("page.list"))
        .empty(empty(env.t("page.nothing-here")));
    for (id, count) in buckets(&threads, now(env), offset(env)) {
        made = made.group(id, env.t(id), count);
    }
    made.into()
}

pub fn rows(plugin: &MessagesPlugin, from: u32, to: u32, env: &Env) -> Vec<Row> {
    if plugin.locked {
        return Vec::new();
    }
    let span = to.saturating_sub(from) as usize;
    let draw = if is_inbox(env) {
        inbox::draw
    } else {
        reader::draw
    };
    let threads = shown(plugin);
    let asked: Vec<_> = threads.iter().skip(from as usize).take(span).collect();
    let room = MOST_AT_ONCE / asked.len().max(1);
    asked
        .into_iter()
        .map(|thread| draw(plugin, thread, room, env))
        .collect()
}

pub fn fitting<'a>(thread: &Thread<'a>, mut room: usize) -> Vec<(&'a Item, String)> {
    let mut fitting = Vec::new();
    for item in &thread.items {
        let words = cut(&item.body, room);
        room -= words.chars().count();
        fitting.push((*item, words));
        if room == 0 {
            break;
        }
    }
    fitting
}

pub fn row_of(plugin: &MessagesPlugin, thread: &Thread<'_>, env: &Env) -> Row {
    let newest = thread.newest();
    let seen = thread.is_seen();
    let title = Span::new(notice::title(newest, env));
    let mut made = Row {
        id: thread.id(),
        title: vec![if seen { title } else { title.bold() }],
        lead: Some(Box::new(
            icon("message-circle")
                .tone(if seen { Tone::Dim } else { Tone::Accent })
                .into(),
        )),
        ..Row::default()
    };
    if plugin.filter.is_none() {
        made = made.meta(text(plugin.name(&newest.source, env)).dim());
    }
    made = made.meta(time_text(clock(newest.at_ms)).tone(Tone::Dim));
    if thread.items.len() > 1 {
        made = made.meta(text(env.tf("item.thread", &[("n", &thread.items.len())])).dim());
    }
    made
}

pub fn preview(thread: &Thread<'_>, env: &Env) -> String {
    let newest = thread.newest();
    match newest.kind {
        Kind::Words => cut(&one_line(&newest.body), PREVIEW),
        Kind::Hint | Kind::Count(_) => env.t("item.no-words").to_owned(),
    }
}

pub fn source_button(plugin: &MessagesPlugin, id: &str, env: &Env) -> Stack {
    let unread = plugin.book.unread(id);
    let count = if unread.count == 0 && unread.pending {
        "•".to_owned()
    } else {
        count_text(unread)
    };
    let name = plugin.name(id, env);
    let label = if count.is_empty() {
        name.clone()
    } else {
        format!("{name}  {count}")
    };
    let mut one = button(label).ghost().on(Act::Filter(Some(id.to_owned())));
    if unread.any() {
        one.tone = Tone::Accent;
        one.name = if unread.count > 0 {
            format!("{name}, {}", env.tf("page.unread", &[("n", &unread.count)]))
        } else {
            format!("{name}, {}", env.t("item.hint"))
        };
    }
    if plugin.filter.as_deref() == Some(id) {
        one.style = fuyu_plugin::view::ButtonStyle::Plain;
    }
    column([one])
}
