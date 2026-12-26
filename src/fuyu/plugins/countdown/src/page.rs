use std::collections::BTreeMap;

use fuyu_plugin::view::{
    Align, Button, DayNote, EmptyKind, List, Node, Radius, Row, Size, Tone, badge, button, calendar, column, day_note,
    empty, icon, image, list, menu, menu_item, metric, row, row_item, text, toast,
};
use fuyu_plugin::{Env, Point, Surface};

use crate::day;
use crate::form;
use crate::labels::{describe_item, format_item_date, hero_label, repeat_label, row_label};
use crate::model::{
    CountdownItem, MAX_ITEMS, PastMode, Reading, Settings, effective_date, page_view, read_item, sort_by_date, visible_items,
};
use crate::{Act, Countdown, ISLAND_LIST, MANAGE_LIST, ScreenMode};

const UNDO_SECONDS: u32 = 6;

fn reading_tone(reading: Reading, past_mode: PastMode) -> Tone {
    match reading {
        Reading::Today => Tone::Accent,
        Reading::Day(_) => Tone::Info,
        Reading::Past(_) if past_mode == PastMode::Dim => Tone::Dim,
        _ => Tone::Plain,
    }
}

fn alerts(state: &Countdown, env: &Env) -> Vec<Node> {
    let mut out = Vec::new();
    if state.screen.damaged {
        out.push(text(env.t("page.damaged")).tone(Tone::Warn).size(Size::S).lines(3).into());
    }
    if state.screen.skipped > 0 {
        out.push(text(env.tf("page.skipped", &[("n", &state.screen.skipped)])).tone(Tone::Warn).size(Size::S).lines(2).into());
    }
    if state.screen.write_failed {
        let bar = row([
            Node::from(text(env.t("page.writeFailed")).tone(Tone::Danger).size(Size::S).grow().lines(2)),
            button(env.t("page.retry")).ghost().on(Act::RetrySave).into(),
        ])
        .align(Align::Center)
        .gap(Size::S);
        out.push(bar.into());
    }
    if state.screen.old_failed {
        out.push(text(env.t("page.oldFailed")).tone(Tone::Warn).size(Size::S).lines(2).into());
    }
    if let Some(msg) = &state.screen.notice {
        out.push(text(msg.as_str()).tone(Tone::Danger).size(Size::S).lines(3).into());
    }
    out
}

fn undo_toast(state: &Countdown, env: &Env) -> Option<Node> {
    let removed = state.screen.removed.as_ref()?;
    let msg = env.tf("manage.deleted", &[("title", &removed.item.title)]);
    Some(
        toast(format!("del-{}", removed.seq), msg)
            .undo(Act::UndoRemove)
            .label(env.t("manage.undo"))
            .gone(Act::GoneRemove)
            .seconds(UNDO_SECONDS)
            .into(),
    )
}

fn hero_card(item: &CountdownItem, settings: &Settings, today: &str, env: &Env) -> Node {
    let reading = read_item(item, today);
    let dim = matches!(reading, Reading::Past(_)) && settings.past_mode == PastMode::Dim;
    let mut left_parts: Vec<Node> = vec![text(&item.title).bold().lines(2).tone(if dim { Tone::Dim } else { Tone::Plain }).into()];
    if settings.show_date {
        let rep = repeat_label(item, env);
        let date_text = format_item_date(item, today, env, true);
        let line = if item.repeat_rule.is_some() && !rep.is_empty() { format!("{rep} · {date_text}") } else { date_text };
        left_parts.push(text(line).dim().size(Size::S).lines(2).into());
    }
    let reading_node: Node = match reading {
        Reading::Left(days) => metric(days).unit(env.t("reading.heroUnit")).into(),
        _ => metric(hero_label(reading, env)).into(),
    };
    let head = row([
        Node::from(column(left_parts).gap(Size::Xs).grow()),
        reading_node,
        Button::icon_only("settings-2", env.t("page.settingsTip")).ghost().on(Act::OpenManage).into(),
    ])
    .align(Align::Center)
    .gap(Size::S);
    let mut card_parts: Vec<Node> = Vec::new();
    if let Some(bg) = &item.bg_path {
        card_parts.push(image(format!("data:{bg}"), env.t("page.heroBg")).ratio(16.0 / 6.0).tallest(96).radius(Radius::Medium).into());
    }
    card_parts.push(head.into());
    column(card_parts).gap(Size::S).card().padded().into()
}

fn island_row(item: &CountdownItem, settings: &Settings, today: &str, env: &Env) -> Row {
    let reading = read_item(item, today);
    let tone = reading_tone(reading, settings.past_mode);
    let pin_label = if item.pinned { env.t("manage.unpin") } else { env.t("manage.pin") };
    let row_menu = menu(
        env.t("manage.menu"),
        [
            menu_item("pin", pin_label).icon("star").on(Act::Pin(item.id.clone())),
            menu_item("edit", env.t("manage.edit")).icon("pencil").on(Act::StartEdit(item.id.clone())),
            menu_item("delete", env.t("manage.remove")).icon("trash-2").danger().on(Act::Remove(item.id.clone())),
        ],
    );
    let mut made = row_item(item.id.clone(), &item.title)
        .trail(badge(row_label(reading, env)).tone(tone))
        .on(Act::StartEdit(item.id.clone()))
        .menu(row_menu);
    if settings.show_date {
        made = made.meta(text(format_item_date(item, today, env, false)).dim().size(Size::S).lines(1));
    }
    made
}

fn calendar_notes(items: &[CountdownItem], month: &str, today: &str) -> Vec<DayNote> {
    let mut by_day: BTreeMap<String, Vec<(&CountdownItem, Reading)>> = BTreeMap::new();
    let Some((year, month_num)) = parse_month(month) else {
        return Vec::new();
    };
    let month_start = day::of(year, month_num, 1);
    let days_in = day::month_len(year, month_num);
    for item in items {
        if item.repeat_rule.is_some() || item.repeat {
            for d in 1..=days_in {
                let candidate = day::of(year, month_num, d);
                if effective_date(item, &candidate) == candidate {
                    by_day.entry(candidate).or_default().push((item, read_item(item, today)));
                }
            }
        } else if item.date.starts_with(&month_start[..7]) {
            by_day.entry(item.date.clone()).or_default().push((item, read_item(item, today)));
        }
    }
    by_day
        .into_iter()
        .map(|(date, list)| {
            let first = list[0].0.title.clone();
            let mut note = day_note(date, first);
            for (item, _) in list.iter().take(4) {
                let tone = if item.pinned { Tone::Accent } else { Tone::Info };
                note = note.dot(tone);
            }
            note
        })
        .collect()
}

fn parse_month(month: &str) -> Option<(i32, u32)> {
    let (y, m) = month.split_once('-')?;
    let year: i32 = y.parse().ok()?;
    let month_num: u32 = m.parse().ok()?;
    (1..=12).contains(&month_num).then_some((year, month_num))
}

fn calendar_view(state: &Countdown, today: &str, env: &Env) -> Node {
    let month = state.screen.calendar_month.clone().unwrap_or_else(|| today[..7].to_owned());
    let notes = calendar_notes(&state.book.items, &month, today);
    let head = row([
        Node::from(text(env.t("page.calendarTitle")).bold().grow()),
        button(env.t("page.listView")).ghost().on(Act::ShowList).into(),
    ])
    .align(Align::Center)
    .gap(Size::S);
    let cal = calendar(env.t("page.calendarTitle"))
        .month(month)
        .today(today)
        .notes(notes)
        .on_pick(Act::CalendarPick)
        .on_turn(Act::CalendarTurn);
    let mut parts: Vec<Node> = vec![head.into(), cal.into()];
    parts.extend(alerts(state, env));
    column(parts).gap(Size::S).into()
}

fn island_manage(state: &Countdown, today: &str, env: &Env) -> Node {
    let head = row([
        Node::from(text(env.t("manage.title")).bold().grow()),
        button(env.t("manage.settings")).ghost().on(Act::OpenSettings).into(),
        button(env.t("page.back")).ghost().on(Act::ShowList).into(),
    ])
    .align(Align::Center)
    .gap(Size::S);
    let mut parts: Vec<Node> = vec![head.into()];
    parts.push(manage_body(state, today, env));
    column(parts).gap(Size::S).into()
}

fn island_page(state: &Countdown, today: &str, env: &Env) -> Node {
    if !state.ready {
        if state.screen.open_failed {
            return empty(env.t("page.openFailed"))
                .kind(EmptyKind::Failed)
                .action(button(env.t("page.retry")).primary().on(Act::RetryOpen))
                .into();
        }
        return empty(env.t("page.loading")).kind(EmptyKind::Loading).into();
    }
    match state.screen.mode {
        ScreenMode::Calendar => return calendar_view(state, today, env),
        ScreenMode::Manage => return island_manage(state, today, env),
        ScreenMode::List => {}
    }
    let settings = Settings::read(env);
    let slice = page_view(&state.book.items, &settings, today);
    let mut parts: Vec<Node> = Vec::new();
    if state.book.sample && slice.hero.is_some() {
        let banner = row([
            Node::from(text(env.t("page.sampleNotice")).dim().size(Size::S).grow().lines(1)),
            button(env.t("page.customize")).ghost().on(Act::OpenManage).into(),
        ])
        .align(Align::Center)
        .gap(Size::S);
        parts.push(banner.into());
    }
    parts.extend(alerts(state, env));
    if let Some(hero) = slice.hero {
        parts.push(hero_card(hero, &settings, today, env));
        if !slice.rows.is_empty() {
            let items = slice.rows.into_iter().map(|item| island_row(item, &settings, today, env));
            parts.push(List::of(ISLAND_LIST, items).name(env.t("page.listName")).into());
        }
        let more_label = if slice.hidden > 0 { env.tf("page.more", &[("n", &slice.hidden)]) } else { String::new() };
        let foot = row([
            Node::from(text(more_label).dim().size(Size::S).grow()),
            button(env.t("page.calendar")).ghost().icon("calendar").on(Act::ShowCalendar).into(),
            button(env.t("page.manage")).ghost().on(Act::OpenManage).into(),
        ])
        .align(Align::Center)
        .gap(Size::S)
        .wrap();
        parts.push(foot.into());
    } else if !state.book.items.is_empty() {
        parts.push(
            empty(env.t("page.allHidden"))
                .hint(env.t("page.allHiddenHint"))
                .icon("calendar-off")
                .action(button(env.t("page.manage")).primary().on(Act::OpenManage))
                .into(),
        );
    } else {
        parts.push(
            empty(env.t("page.empty"))
                .hint(env.t("page.emptyHint"))
                .icon("calendar-clock")
                .action(button(env.t("page.add")).primary().on(Act::OpenManage))
                .into(),
        );
        let extras = row([
            Node::from(button(env.t("page.loadSample")).ghost().on(Act::RestoreSample)),
            button(env.t("page.goSettings")).ghost().on(Act::OpenSettings).into(),
        ])
        .gap(Size::S)
        .wrap();
        parts.push(extras.into());
    }
    parts.extend(undo_toast(state, env));
    column(parts).gap(Size::S).into()
}

fn manage_body(state: &Countdown, today: &str, env: &Env) -> Node {
    let mut parts: Vec<Node> = Vec::new();
    parts.push(text(env.t("manage.hint")).dim().size(Size::S).lines(3).into());
    parts.extend(alerts(state, env));
    let draft = state.screen.draft.clone().unwrap_or_else(|| form::FormDraft::blank(today));
    parts.push(form::render(state, &draft, today, env));
    if state.book.items.is_empty() {
        parts.push(
            empty(env.t("page.empty"))
                .hint(env.t("page.emptyHint"))
                .action(button(env.t("page.loadSample")).ghost().on(Act::RestoreSample))
                .into(),
        );
    } else {
        let total = u32::try_from(state.book.items.len()).unwrap_or(u32::MAX);
        let items_list = list(MANAGE_LIST, total).name(env.t("manage.items")).sorts(Act::Move);
        parts.push(items_list.into());
    }
    if state.book.items.len() >= MAX_ITEMS {
        parts.push(text(env.tf("form.full", &[("max", &MAX_ITEMS)])).tone(Tone::Warn).size(Size::S).lines(2).into());
    }
    parts.extend(undo_toast(state, env));
    column(parts).gap(Size::S).into()
}

pub fn manage_rows(state: &Countdown, today: &str, env: &Env, from: u32, to: u32) -> Vec<Row> {
    let last = state.book.items.len().saturating_sub(1);
    state
        .book
        .items
        .iter()
        .enumerate()
        .skip(from as usize)
        .take(to.saturating_sub(from) as usize)
        .map(|(at, item)| {
            let pin_label = if item.pinned { env.t("manage.unpin") } else { env.t("manage.pin") };
            let mut items = vec![
                menu_item("edit", env.t("manage.edit")).icon("pencil").on(Act::StartEdit(item.id.clone())),
                menu_item("pin", pin_label).icon("star").on(Act::Pin(item.id.clone())),
            ];
            if at > 0 {
                items.push(menu_item("up", env.t("manage.moveUp")).icon("arrow-up").on(Act::Shift(item.id.clone(), -1)));
            }
            if at < last {
                items.push(menu_item("down", env.t("manage.moveDown")).icon("arrow-down").on(Act::Shift(item.id.clone(), 1)));
            }
            items.push(menu_item("delete", env.t("manage.remove")).icon("trash-2").danger().on(Act::Remove(item.id.clone())));
            let lead_icon = if item.pinned { icon("star").tone(Tone::Accent) } else { icon("calendar").tone(Tone::Dim) };
            row_item(item.id.clone(), &item.title)
                .lead(lead_icon)
                .meta(text(describe_item(item, today, env)).dim().size(Size::S).lines(2))
                .on(Act::StartEdit(item.id.clone()))
                .menu(menu(env.t("manage.menu"), items))
        })
        .collect()
}

fn widget_view(state: &Countdown, today: &str, env: &Env) -> Node {
    if !state.ready {
        return empty(env.t("page.loading")).kind(EmptyKind::Loading).into();
    }
    let settings = Settings::read(env);
    let visible = visible_items(&state.book.items, &settings, today);
    let mut ordered = match settings.order {
        crate::model::SortOrder::Manual => visible,
        crate::model::SortOrder::Date => sort_by_date(&visible, today),
    };
    if let Some(pos) = ordered.iter().position(|item| item.pinned) {
        let pinned = ordered.remove(pos);
        ordered.insert(0, pinned);
    }
    let Some(item) = ordered.get(state.widget_index % ordered.len().max(1)).copied() else {
        return empty(env.t("page.empty"))
            .action(button(env.t("page.add")).ghost().on(Act::OpenSettings))
            .into();
    };
    let reading = read_item(item, today);
    let frame = env.frame();
    let wide = frame.width == 0 || frame.width >= 160;
    let mut parts: Vec<Node> = vec![text(&item.title).bold().size(Size::S).lines(1).into()];
    let figure: Node = match reading {
        Reading::Left(days) => metric(days).unit(env.t("reading.heroUnit")).into(),
        _ => metric(hero_label(reading, env)).into(),
    };
    parts.push(figure);
    if wide {
        let meta = format_item_date(item, today, env, false);
        let mut foot_parts: Vec<Node> = vec![text(meta).dim().size(Size::Xs).lines(1).grow().into()];
        if ordered.len() > 1 {
            let at = (state.widget_index % ordered.len()) + 1;
            let total = ordered.len();
            foot_parts.push(text(env.tf("page.cardCount", &[("at", &at), ("total", &total)])).dim().size(Size::Xs).into());
        }
        parts.push(row(foot_parts).align(Align::Center).gap(Size::Xs).into());
    }
    let stack = column(parts).gap(Size::Xs).padded();
    if ordered.len() > 1 {
        stack.on(Act::WidgetNext, env.t("page.nextCard")).into()
    } else {
        stack.into()
    }
}

pub fn view(state: &Countdown, surface: &Surface, today: &str, env: &Env) -> Node {
    match surface.point {
        Point::Settings => {
            if !state.ready {
                if state.screen.open_failed {
                    return empty(env.t("page.openFailed"))
                        .kind(EmptyKind::Failed)
                        .action(button(env.t("page.retry")).primary().on(Act::RetryOpen))
                        .into();
                }
                return empty(env.t("page.loading")).kind(EmptyKind::Loading).into();
            }
            manage_body(state, today, env)
        }
        Point::Widget => widget_view(state, today, env),
        _ => island_page(state, today, env),
    }
}
