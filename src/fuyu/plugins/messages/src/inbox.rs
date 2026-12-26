use fuyu_plugin::view::{Button, menu, menu_item, text};
use fuyu_plugin::{Env, Row};

use crate::book::Kind;
use crate::feed::Thread;
use crate::page::{fitting, preview, row_of};
use crate::reader::{code_button, why};
use crate::words::body;
use crate::{Act, MessagesPlugin};

const LONG: usize = 90;

pub fn draw(plugin: &MessagesPlugin, thread: &Thread<'_>, room: usize, env: &Env) -> Row {
    let newest = thread.newest();
    let at = || (newest.source.clone(), newest.id.clone());
    let act = |make: fn(String, String) -> Act| {
        let (source, id) = at();
        make(source, id)
    };
    let name = plugin.name(&newest.source, env);
    let mut made = row_of(plugin, thread, env).on(act(Act::Open));
    let words = preview(thread, env);
    let long = words.chars().count() > LONG || newest.body.contains('\n') || thread.items.len() > 1;
    if !words.is_empty() {
        made = made.extra(text(words).dim().lines(if long { 1 } else { 2 }));
    }
    if let Some(button) = code_button(newest, env) {
        made = made.button(button);
    }
    let said = newest.kind == Kind::Words;
    if said {
        made = made.button(Button::icon_only("copy", env.t("action.copy")).on(act(Act::Copy)));
    }
    let open = menu_item("open", env.tf("action.open-in", &[("source", &name)]))
        .icon("external-link")
        .on(act(Act::Open));
    let copy = said.then(|| {
        menu_item("copy", env.t("action.copy"))
            .icon("copy")
            .on(act(Act::Copy))
    });
    let rest = [
        menu_item("see", env.t("action.see"))
            .icon("check")
            .disabled(thread.is_seen())
            .on(act(Act::SeeThread)),
        menu_item("drop", env.t("action.drop"))
            .icon("x")
            .on(act(Act::Drop)),
    ];
    let items = [open].into_iter().chain(copy).chain(rest);
    made = made.menu(menu(env.t("action.more"), items));
    if !said {
        made.children = vec![text(why(&newest.source, env)).dim().into()];
    } else if long {
        made.children = fitting(thread, room)
            .iter()
            .filter(|(_, said)| !said.is_empty())
            .map(|(_, said)| body(said))
            .collect();
    }
    made
}
