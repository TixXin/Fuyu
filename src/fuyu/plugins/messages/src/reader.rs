use fuyu_plugin::view::{
    Align, Button, ButtonStyle, Size, Stack, Tone, button, column, row, text, time_text,
};
use fuyu_plugin::{Env, Node, Row};

use crate::book::{Item, Kind};
use crate::feed::Thread;
use crate::page::{WIDE, clock, feed, fitting, preview, row_of, shown, source_button};
use crate::words::body;
use crate::{Act, MessagesPlugin, notice};

const TIGHT: u32 = 420;
const MOST_READ: usize = 40_000;

pub fn draw(plugin: &MessagesPlugin, thread: &Thread<'_>, _: usize, env: &Env) -> Row {
    let newest = thread.newest();
    let words = preview(thread, env);
    let made =
        row_of(plugin, thread, env).on(Act::Choose(newest.source.clone(), newest.id.clone()));
    if words.is_empty() {
        made
    } else {
        made.extra(text(words).dim().lines(1))
    }
}

pub fn reader(plugin: &MessagesPlugin, on: &[String], width: u32, env: &Env) -> Node {
    let threads = shown(plugin);
    let open = plugin
        .chosen
        .as_ref()
        .and_then(|(source, id)| threads.iter().find(|thread| thread.has(source, id)));
    if width < WIDE {
        return match open {
            Some(thread) => {
                let back = button(env.t("action.back"))
                    .icon("chevron-left")
                    .ghost()
                    .on(Act::Back);
                column([Node::from(row([back])), reading(plugin, thread, env)])
                    .gap(Size::S)
                    .into()
            }
            None => feed(plugin, env),
        };
    }
    let right = match open {
        Some(thread) => reading(plugin, thread, env),
        None => text(env.t("page.choose")).dim().into(),
    };
    let panes = [
        Node::from(sources(plugin, on, env)),
        column([feed(plugin, env)]).grow().into(),
        column([right]).card().grow().into(),
    ];
    Stack {
        narrow: TIGHT,
        ..row(panes).align(Align::Start).gap(Size::M)
    }
    .into()
}

fn sources(plugin: &MessagesPlugin, on: &[String], env: &Env) -> Stack {
    let mut all = button(env.t("page.all"))
        .ghost()
        .on(Act::Filter(Some(String::new())));
    if plugin.filter.is_none() {
        all.style = ButtonStyle::Plain;
    }
    let each = on
        .iter()
        .map(|id| Node::from(source_button(plugin, id, env)));
    column(std::iter::once(Node::from(all)).chain(each))
        .align(Align::Start)
        .gap(Size::Xs)
}

fn reading(plugin: &MessagesPlugin, thread: &Thread<'_>, env: &Env) -> Node {
    let newest = thread.newest();
    let source = plugin.name(&newest.source, env);
    let at = || (newest.source.clone(), newest.id.clone());
    let (one, two) = (at(), at());
    let about = row([
        Node::from(text(&*source).dim()),
        time_text(clock(newest.at_ms)).tone(Tone::Dim).into(),
    ])
    .gap(Size::S)
    .wrap();
    let mut blocks: Vec<Node> = vec![
        text(notice::title(newest, env)).bold().size(Size::L).into(),
        about.into(),
    ];
    let mut buttons = vec![
        button(env.tf("action.open-in", &[("source", &source)]))
            .primary()
            .on(Act::Open(one.0, one.1)),
    ];
    buttons.push(
        button(env.t("action.drop"))
            .ghost()
            .on(Act::Drop(two.0, two.1)),
    );
    blocks.push(row(buttons).wrap().gap(Size::S).into());
    if newest.kind == Kind::Words {
        blocks.extend(
            fitting(thread, MOST_READ)
                .into_iter()
                .map(|(item, said)| words(item, &said, thread.items.len() > 1, env)),
        );
    } else {
        blocks.push(text(why(&newest.source, env)).dim().into());
    }
    column(blocks).gap(Size::M).into()
}

pub fn why(source: &str, env: &Env) -> String {
    let key = if env.system() == "windows" {
        format!("how.{source}")
    } else {
        "how.mac".to_owned()
    };
    env.t(&key).to_owned()
}

fn words(item: &Item, said: &str, one_of_many: bool, env: &Env) -> Node {
    let at = || (item.source.clone(), item.id.clone());
    let copy = at();
    let mut buttons =
        vec![Button::icon_only("copy", env.t("action.copy")).on(Act::Copy(copy.0, copy.1))];
    if let Some(button) = code_button(item, env) {
        buttons.insert(0, button);
    }
    let buttons = row(buttons).gap(Size::S);
    let mut blocks: Vec<Node> = Vec::new();
    if one_of_many {
        let time = time_text(clock(item.at_ms)).tone(Tone::Dim);
        let line = row([Node::from(time), buttons.into()]).align(Align::Between);
        blocks.push(line.into());
        if !said.is_empty() {
            blocks.push(body(said));
        }
    } else {
        if !said.is_empty() {
            blocks.push(body(said));
        }
        blocks.push(buttons.into());
    }
    column(blocks).gap(Size::S).into()
}

pub fn code_button(item: &Item, env: &Env) -> Option<Button> {
    let code = item.code.as_ref().filter(|_| env.setting("otpCopy"))?;
    Some(
        button(env.tf("action.copy-code", &[("code", code)]))
            .icon("copy")
            .on(Act::CopyCode(item.source.clone(), item.id.clone())),
    )
}
