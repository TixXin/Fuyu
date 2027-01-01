use fuyu_contracts_island::Open;
use fuyu_plugin::view::{Align, Button, List, Node, Size, Span, Tone, column, icon, row, row_item, text};
use fuyu_plugin::{Cx, Env, Row, sort_few};

use crate::page::arrange::{Entry, is_running, is_urgent, prepare, status_rank};
use crate::page::view::{shown_title, status_icon, when};
use crate::services::IslandV1;
use crate::{Act, Agents};

pub const WIDGET: &str = "sessions";
const LIST: &str = "session-items";
const HEAD: u32 = 32;
const LINE: u32 = 40;

pub(crate) fn open_page(cx: &mut Cx<Act>) {
    let island = cx.service::<IslandV1>();
    cx.send(async move { island.open(Default::default(), Open::new().with_page("main".to_owned())).await });
}

fn line(agents: &Agents, entry: &Entry, env: &Env) -> Row {
    let mut title = Span::new(shown_title(entry, env));
    if entry.session.unseen {
        title = title.bold();
    }
    let mut words = vec![title];
    if let Some((problem, tone)) = agents.row_problem(&entry.key) {
        words.push(Span::new(format!("  {problem}")).tone(tone));
    }
    let made = row_item(entry.id.clone(), "").with_title(words).lead(status_icon(entry, env)).on(Act::Jump(entry.key.clone()));
    when(entry).into_iter().fold(made, Row::meta)
}

pub fn widget(agents: &Agents, tall: u32, env: &Env) -> Node {
    let mut entries = prepare(agents.known(), env.now_ms());
    entries.retain(|entry| !entry.session.ended || is_urgent(&entry.session));
    sort_few(&mut entries, |one, other| {
        let rank = |entry: &Entry| (status_rank(&entry.session), std::cmp::Reverse(entry.session.updated_ms));
        rank(one).cmp(&rank(other))
    });
    let waiting = entries.iter().filter(|entry| is_urgent(&entry.session)).count();
    let running = entries.iter().filter(|entry| is_running(&entry.session)).count();
    let summary = if waiting > 0 {
        text(env.tf("foot.need", &[("n", &waiting)])).tone(Tone::Warn)
    } else if running > 0 {
        text(env.tf("foot.run", &[("n", &running)])).tone(Tone::Accent)
    } else {
        text(env.tf("foot.all", &[("n", &entries.len())])).dim()
    };
    let head = row([
        Node::from(icon("bot").tone(Tone::Accent)),
        column([Node::from(summary.size(Size::S).lines(1))]).grow().into(),
        Button::icon_only("arrow-up-right", env.t("widget.open")).on(Act::OpenPage).into(),
    ]);
    let room = usize::try_from(tall.saturating_sub(HEAD) / LINE).unwrap_or(1).max(1);
    let rows = entries.iter().take(room).map(|entry| line(agents, entry, env));
    let list = List::of(LIST, rows).name(env.t("page.list")).empty(text(env.t("empty.sleepTitle")).dim().size(Size::S).lines(2));
    column([Node::from(head.align(Align::Center).gap(Size::Xs)), list.into()]).gap(Size::Xs).into()
}
