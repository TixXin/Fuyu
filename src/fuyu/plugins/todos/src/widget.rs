use fuyu_contracts_island::{IslandV1, Open};
use fuyu_plugin::view::{Align, Button, EmptyKind, List, Node, Size, Tone, button, column, empty, icon, input, row, row_item, text};
use fuyu_plugin::{Cx, Env, Row};

use crate::item::Todo;
use crate::page::{arranged, priority_badge};
use crate::{Act, Todos, lock};

pub const WIDGET: &str = "today";
pub const MORE: &str = "more";
const LIST: &str = "today-items";
const HEAD: u32 = 32;
const LINE: u32 = 40;
const ROOM_TO_COUNT: usize = 3;

pub(crate) fn open_page(todos: &mut Todos, todo: Option<String>, cx: &mut Cx<Act>) {
    todos.screen.tab = crate::Tab::Today;
    todos.screen.review = None;
    todos.screen.open = todo;
    let island = cx.service::<IslandV1>();
    cx.send(async move { island.open(Default::default(), Open::new().with_page("main".to_owned())).await });
}

fn line(env: &Env, todo: &Todo) -> Row {
    let (name, key) = if todo.completed { ("circle-check", "row.uncheck") } else { ("circle", "row.check") };
    let check = Button::icon_only(name, env.tf(key, &[("title", &todo.title)])).on(Act::Check(todo.id.clone()));
    let mut made = row_item(todo.id.as_str(), todo.title.as_str()).lead(check).on(Act::Page(Some(todo.id.clone())));
    if todo.completed {
        made.title[0].tone = Tone::Dim;
    } else if let Some(priority) = &todo.priority {
        made = made.meta(priority_badge(env, priority));
    }
    made
}

pub fn widget(todos: &Todos, tall: u32, env: &Env) -> Node {
    if !todos.ready() {
        return match todos.screen.problem {
            Some(key) => empty(env.t(key)).kind(EmptyKind::Failed).action(button(env.t("retry")).on(Act::Retry)).into(),
            None => empty(env.t("loading")).kind(EmptyKind::Loading).into(),
        };
    }
    let mut all = arranged(todos, None);
    all.sort_by_key(|todo| todo.completed);
    let (total, done) = {
        let core = lock(&todos.core);
        (core.book.live.len(), core.book.live.len() - core.book.open_count())
    };
    let open = Button::icon_only("arrow-up-right", env.t("widget.open")).on(Act::Page(None));
    let head = row([
        Node::from(icon("list-checks").tone(Tone::Accent)),
        column([Node::from(input("new", env.t("today.add")).placeholder(env.t("today.placeholder")).submit(Act::Add))]).grow().into(),
        text(env.tf("today.progress", &[("done", &done), ("total", &total)])).dim().size(Size::S).into(),
        open.into(),
    ]);
    let room = usize::try_from(tall.saturating_sub(HEAD) / LINE).unwrap_or(1).max(1);
    let counted = all.len() > room && room >= ROOM_TO_COUNT;
    let fit = all.len().min(room - usize::from(counted));
    let last = counted.then(|| {
        let words = env.tf("widget.more", &[("n", &(all.len() - fit))]);
        row_item(MORE, words).lead(icon("ellipsis")).on(Act::Page(None))
    });
    let rows = all.iter().take(fit).map(|todo| line(env, todo)).chain(last);
    let nothing = text(env.t("today.empty")).dim().size(Size::S).lines(2);
    let list = List::of(LIST, rows).name(env.t("tab.today")).empty(nothing);
    column([Node::from(head.align(Align::Center).gap(Size::Xs)), list.into()]).gap(Size::Xs).into()
}
