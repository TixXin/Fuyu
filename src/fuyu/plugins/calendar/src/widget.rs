use fuyu_contracts_island::{IslandV1, Open};
use fuyu_plugin::view::{Align, Button, List, Node, Size, Tone, button, column, icon, row, row_item, text};
use fuyu_plugin::{Cx, Env, Row};

use crate::page::{self, Page};
use crate::agenda::Shown;
use crate::{Act, Calendar, PAGE};

pub const WIDGET: &str = "agenda";
const LIST: &str = "agenda-items";
const HEAD: u32 = 32;
const LINE: u32 = 40;

pub(crate) fn open_page(cx: &mut Cx<Act>) {
    let island = cx.service::<IslandV1>();
    cx.send(async move { island.open(Default::default(), Open::new().with_page(PAGE.to_owned())).await });
}

fn left<'a>(page: &'a Page<'_>, day: i64) -> Vec<&'a Shown> {
    let mut events = page.on_day(day);
    events.retain(|shown| shown.event.end_ms > page.now);
    events.sort_by_key(|shown| (shown.event.all_day, shown.event.start_ms));
    events
}

fn line(page: &Page<'_>, shown: &Shown, at: usize) -> Row {
    let event = &shown.event;
    let going = !event.all_day && event.start_ms <= page.now;
    let time = text(page.when(shown)).bold().size(Size::S).tone(if going { Tone::Accent } else { Tone::Dim });
    let title = page.title_of(shown);
    let made = row_item(format!("{}:{}:{at}", event.uid, event.start_ms), title.clone()).lead(time).on(Act::OpenPage);
    match &event.meeting_link {
        Some(link) => {
            let mut join = button(page.t("meeting.join_short")).on(Act::Join(link.clone()));
            join.name = page.env.tf("meeting.join_named", &[("title", &title)]);
            made.button(join)
        }
        None => made,
    }
}

pub fn widget(calendar: &Calendar, tall: u32, env: &Env) -> Node {
    let page = page::look(calendar, env);
    let (today, tomorrow) = (left(&page, page.today), left(&page, page.today + 1));
    let (day, events) = if today.is_empty() && !tomorrow.is_empty() { (page.today + 1, tomorrow) } else { (page.today, today) };
    let room = usize::try_from(tall.saturating_sub(HEAD) / LINE).unwrap_or(1).max(1);
    let more = events.len().saturating_sub(room);
    let mut head: Vec<Node> = vec![
        icon("calendar-days").tone(Tone::Accent).into(),
        column([Node::from(text(page.day_name(day)).bold().size(Size::S).lines(1))]).grow().into(),
    ];
    if more > 0 {
        head.push(text(env.tf("widget.more", &[("n", &more)])).dim().size(Size::S).into());
    }
    head.push(Button::icon_only("arrow-up-right", env.t("widget.open")).on(Act::OpenPage).into());
    let nothing = if calendar.source_count() == 0 { env.t("widget.none").to_owned() } else { page.empty_day(day) };
    let rows = events.iter().take(room).enumerate().map(|(at, shown)| line(&page, shown, at));
    let list = List::of(LIST, rows).name(env.t("widget.name")).empty(text(nothing).dim().size(Size::S).lines(2));
    column([Node::from(row(head).align(Align::Center).gap(Size::Xs)), list.into()]).gap(Size::Xs).into()
}
