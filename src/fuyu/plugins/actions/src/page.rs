use fuyu_plugin::api::{Point, Surface};
use fuyu_plugin::view::{
    Banner, Button, Control, Field as Row, List, Node, Opt, Section, Stack, Tone, badge, button, code, column, empty, form, input,
    row, row_item, select, text, textarea,
};
use fuyu_plugin::Env;
use serde_json::Value;

use crate::check::{input_of, surfaces_of};
use crate::clock::date_time_text;
use crate::gate::{Origin, content_print, why_ask};
use crate::library::{Entry, local_text};
use crate::run::Stopped;
use crate::schedule::{RunState, Schedule, Trigger, next};
use crate::share;
use crate::state::{Arriving, Asking, Card, Draft, Screen};
use crate::steps;
use crate::summary::{Risk, Summary, summarize};
use crate::{Act, Actions, Field};

const AI_PLUGIN: &str = "@fuyu/ai-services";
const MOST_INLINE: usize = 40;
const SCHEDULES_A_PAGE: usize = 20;
const MOST_SHOWN_BYTES: usize = 96 * 1024;

fn sentence(env: &Env, key: &str, args: &[(&'static str, String)]) -> String {
    args.iter().fold(env.t(key).to_owned(), |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
}

fn sentences(env: &Env, summary: &Summary) -> Vec<Node> {
    summary.sentences.iter().map(|one| text(sentence(env, one.key, &one.args)).into()).collect()
}

fn line(children: Vec<Node>) -> Node {
    row(children).wrap().into()
}

fn stack(children: Vec<Node>) -> Stack {
    column(children)
}

fn risk_badge(env: &Env, risk: Risk) -> Option<Node> {
    let tone = match risk {
        Risk::None | Risk::Low => return None,
        Risk::Medium => Tone::Warn,
        Risk::High => Tone::Danger,
    };
    Some(badge(env.t(risk.key())).tone(tone).into())
}

fn needs_click(entry: &Entry, doc: &Value, summary: &Summary) -> bool {
    why_ask(entry.origin, summary, &content_print(doc), entry.trust.as_ref()).is_some()
}

pub fn reason(env: &Env, stopped: &Stopped) -> String {
    let key = format!("error.{}", stopped.error.code);
    let message = env.t(&key).replace("{detail}", &stopped.error.detail);
    let message = if message == key { stopped.error.detail.clone() } else { message };
    let kind = env.t(&format!("step.{}", stopped.kind)).to_owned();
    env.tf("result.failed", &[("step", &stopped.step), ("kind", &kind), ("reason", &message)])
}

pub fn result_banner(env: &Env, card: &Card) -> Banner {
    let mut banner = Banner { title: card.title.clone(), ttl_ms: 9_000, ..Banner::default() };
    match &card.stopped {
        Some(stopped) => {
            banner.body = reason(env, stopped);
            banner.tone = Tone::Warn;
            banner.ttl_ms = 14_000;
        }
        None => {
            banner.body = card.shown.iter().map(|shown| shown.text.as_str()).collect::<Vec<_>>().join("\n").chars().take(300).collect();
            if card.shown.iter().any(|shown| shown.actions.iter().any(|action| action == "copy")) {
                banner.buttons = vec![button(env.t("result.copy")).on(Act::CopyShown(0))];
            }
        }
    }
    banner
}

fn card_view(env: &Env, card: &Card) -> Node {
    let mut nodes: Vec<Node> = vec![text(card.title.as_str()).bold().into()];
    let mut room = MOST_SHOWN_BYTES;
    for (at, shown) in card.shown.iter().enumerate() {
        let mut fits = shown.text.len().min(room);
        while !shown.text.is_char_boundary(fits) {
            fits -= 1;
        }
        room -= fits;
        nodes.push(text(&shown.text[..fits]).into());
        if fits < shown.text.len() {
            nodes.push(text(env.t("result.clipped")).dim().into());
        }
        let buttons = shown.actions.iter().filter_map(|action| {
            let (key, act) = match action.as_str() {
                "copy" => ("result.copy", Act::CopyShown(at)),
                "paste" => ("result.paste", Act::PasteShown(at)),
                "todo" => ("result.todo", Act::TodoShown(at)),
                _ => return None,
            };
            Some(button(env.t(key)).on(act).into())
        });
        nodes.push(line(buttons.collect()));
    }
    if let Some(local) = card.ai_local {
        nodes.push(text(env.t(if local { "result.ai_local" } else { "result.ai_cloud" })).dim().into());
    }
    let mut last: Vec<Node> = Vec::new();
    if let Some(stopped) = &card.stopped {
        nodes.push(text(reason(env, stopped)).tone(Tone::Warn).into());
        let fix = match stopped.error.code.as_str() {
            "ai-not-set" => Some(("result.set_up", AI_PLUGIN.to_owned())),
            "plugin-missing" => Some(("result.see_plugin", stopped.error.detail.clone())),
            _ => None,
        };
        if let Some((key, plugin)) = fix.filter(|(_, plugin)| plugin.starts_with('@')) {
            last.push(button(env.t(key)).on(Act::Settings(plugin)).into());
        }
    }
    last.push(button(env.t("result.close")).ghost().on(Act::Dismiss).into());
    nodes.push(line(last));
    stack(nodes).card().into()
}

fn top(actions: &Actions, env: &Env) -> Vec<Node> {
    let mut nodes = Vec::new();
    if !actions.waiting.is_empty() {
        let is_editing = matches!(actions.screen, Screen::Edit(_));
        let told = env.t(if is_editing { "import.waiting_edit" } else { "import.waiting" });
        let mut row = vec![text(told).tone(Tone::Info).into()];
        if !is_editing {
            row.push(button(env.t("import.review")).on(Act::OpenWaiting).into());
        }
        nodes.push(line(row));
    }
    if let Some(note) = &actions.live.note {
        nodes.push(line(vec![text(note.as_str()).tone(Tone::Warn).into(), Button::icon_only("x", env.t("result.close")).ghost().on(Act::Dismiss).into()]));
    }
    for (id, running) in &actions.live.runs {
        let title = env.tf("result.running_step", &[("title", &running.title), ("step", &running.step)]);
        nodes.push(line(vec![text(title).into(), button(env.t("result.stop")).on(Act::Stop(*id)).into()]));
    }
    if let Some(card) = &actions.live.card {
        nodes.push(card_view(env, card));
    }
    nodes
}

fn ordered<'a>(actions: &'a Actions, env: &Env) -> Vec<(String, &'a String, &'a Entry)> {
    let zh = Actions::zh(env);
    let mut found: Vec<(String, &String, &Entry)> = actions.library.actions.iter().map(|(id, entry)| (actions.library.title(id, zh), id, entry)).collect();
    crate::map::sort_by(&mut found, |a, b| a.0.to_lowercase() < b.0.to_lowercase());
    found
}

fn action_row(env: &Env, (title, id, entry): (String, &String, &Entry)) -> fuyu_plugin::view::Row {
    let doc = entry.doc();
    let summary = summarize(&doc);
    let mut item = row_item(id.as_str(), title.as_str()).on(Act::Open(id.clone()));
    if let Some(mark) = risk_badge(env, summary.risk) {
        item = item.meta(mark);
    }
    if entry.origin != Origin::Here {
        item = item.meta(badge(env.t("list.unreviewed")));
    }
    if entry.off {
        item = item.meta(badge(env.t("list.off")));
    } else if entry.revoked {
        item = item.meta(badge(env.t("list.revoked")).tone(Tone::Danger));
    } else if needs_click(entry, &doc, &summary) {
        item = item.meta(badge(env.t("list.unconfirmed")).tone(Tone::Warn));
    }
    let run = Button::icon_only("play", env.tf("list.run", &[("title", &title)]));
    item.trail(run.disabled(entry.off || entry.revoked).on(Act::Start { id: id.clone(), trial: false }))
}

pub(crate) fn rows(actions: &Actions, env: &Env, from: u32, to: u32) -> Vec<fuyu_plugin::view::Row> {
    let found = ordered(actions, env).into_iter().skip(from as usize).take(to.saturating_sub(from) as usize);
    found.map(|one| action_row(env, one)).collect()
}

fn list(actions: &Actions, env: &Env) -> Vec<Node> {
    let total = actions.library.actions.len();
    let shown = if total > MOST_INLINE { 0 } else { total };
    let mut all = List::of("actions", rows(actions, env, 0, shown as u32)).empty(empty(env.t("list.empty")).hint(env.t("list.empty_hint"))).takes(Act::Dropped);
    all.total = u32::try_from(total).unwrap_or(u32::MAX);
    vec![
        line(vec![button(env.t("list.new")).icon("plus").on(Act::New).into(), button(env.t("list.import")).icon("download").on(Act::Import).into()]),
        all.into(),
    ]
}

fn when(env: &Env, ms: i64) -> String {
    date_time_text(ms, Actions::offset(env))[..16].to_owned()
}

fn trigger_text(env: &Env, trigger: &Trigger) -> String {
    match trigger {
        Trigger::Once { run_at } => env.tf("schedule.once_at", &[("time", &when(env, *run_at))]),
        Trigger::Interval { every_minutes, .. } => env.tf("schedule.every", &[("n", every_minutes)]),
        Trigger::Daily { hour, minute, weekdays } => {
            let days: Vec<String> = weekdays.iter().map(|day| env.t(&format!("week.{day}")).to_owned()).collect();
            let days = if days.is_empty() { env.t("schedule.every_day").to_owned() } else { days.join(" ") };
            env.tf("schedule.daily_at", &[("days", &days), ("time", &format!("{hour:02}:{minute:02}"))])
        }
        Trigger::Cron { expr } => format!("cron {expr}"),
    }
}

fn schedule_view(env: &Env, schedule: &Schedule, usable: bool) -> Node {
    let mut facts = vec![trigger_text(env, &schedule.trigger)];
    let coming = next(&schedule.trigger, Actions::now(env), Actions::offset(env)).filter(|_| schedule.enabled && usable);
    if let Some(at) = coming {
        facts.push(env.tf("schedule.next", &[("time", &when(env, at))]));
    }
    if schedule.off_by == Some(crate::schedule::OffBy::Missed) {
        facts.push(env.t("schedule.missed").to_owned());
    }
    if let Some(last) = &schedule.last_run {
        let state = match last.state {
            RunState::Done => "schedule.done",
            RunState::Failed => "schedule.failed",
            RunState::Canceled => "schedule.canceled",
            RunState::Blocked => "schedule.blocked",
        };
        let detail = last.error.as_deref().unwrap_or_default();
        facts.push(env.tf("schedule.last", &[("time", &when(env, last.at)), ("state", &env.t(state)), ("detail", &detail)]));
    }
    let id = &schedule.id;
    let pick = |on: bool, key: &str| format!("{} {}", env.t(key), env.t(if on { "schedule.yes" } else { "schedule.no" }));
    let buttons = vec![
        button(env.t(if schedule.enabled { "schedule.turn_off" } else { "schedule.turn_on" })).on(Act::ScheduleSwitch(id.clone())).into(),
        button(pick(schedule.catch_up_missed, "schedule.catch_up")).ghost().on(Act::ScheduleOption(format!("{id}:catch"))).into(),
        button(pick(schedule.notify_on_failure, "schedule.notify")).ghost().on(Act::ScheduleOption(format!("{id}:notify"))).into(),
        button(env.t("schedule.run_now")).ghost().on(Act::ScheduleNow(id.clone())).into(),
        button(env.t("schedule.delete")).danger().confirm(env.t("schedule.delete_sure")).on(Act::ScheduleDelete(id.clone())).into(),
    ];
    let mut nodes: Vec<Node> = facts.into_iter().map(|fact| text(fact).into()).collect();
    nodes.push(line(buttons));
    stack(nodes).key(id.as_str()).card().into()
}

fn schedules(actions: &Actions, env: &Env, id: &str, usable: bool) -> Vec<Node> {
    let mut nodes: Vec<Node> = vec![text(env.t("schedule.title")).bold().into()];
    let mine: Vec<&Schedule> = actions.library.schedules.iter().filter(|schedule| schedule.action_id == id).collect();
    let last = mine.len().saturating_sub(1) / SCHEDULES_A_PAGE;
    let page = actions.live.schedule_page.min(last);
    nodes.extend(mine.iter().skip(page * SCHEDULES_A_PAGE).take(SCHEDULES_A_PAGE).map(|schedule| schedule_view(env, schedule, usable)));
    if last > 0 {
        let from = page * SCHEDULES_A_PAGE + 1;
        let to = mine.len().min((page + 1) * SCHEDULES_A_PAGE);
        nodes.push(line(vec![
            button(env.t("schedule.earlier")).ghost().disabled(page == 0).on(Act::SchedulePage(page.saturating_sub(1))).into(),
            text(env.tf("schedule.shown", &[("from", &from), ("to", &to), ("total", &mine.len())])).dim().into(),
            button(env.t("schedule.later")).ghost().disabled(page == last).on(Act::SchedulePage(page + 1)).into(),
        ]));
    }
    let kind = match actions.live.schedule_kind.as_str() {
        "" => "once",
        other => other,
    };
    let kinds = ["once", "interval", "daily", "cron"].map(|kind| Opt::new(kind, env.t(&format!("schedule.kind_{kind}"))));
    let field = match kind {
        "interval" => Field::Every,
        "cron" => Field::Cron,
        _ => Field::At,
    };
    let value = input(format!("schedule-{id}-{kind}"), env.t("schedule.value"))
        .placeholder(env.t(&format!("schedule.hint_{kind}")))
        .value(actions.live.schedule_value.as_str())
        .on(Act::Typed(field))
        .submit(Act::AddSchedule(id.into()));
    nodes.push(line(vec![
        select(env.t("schedule.kind"), kinds).value(kind).on(Act::ScheduleKind(String::new())).into(),
        value.into(),
        button(env.t("schedule.add")).on(Act::AddSchedule(id.into())).into(),
    ]));
    nodes
}

fn detail(actions: &Actions, env: &Env, id: &str) -> Vec<Node> {
    let Some(entry) = actions.library.actions.get(id) else {
        return vec![back(env), text(env.t("refused.missing")).into()];
    };
    let zh = Actions::zh(env);
    let doc = entry.doc();
    let summary = summarize(&doc);
    let mut nodes = vec![back(env), text(actions.library.title(id, zh)).bold().into()];
    let description = local_text(doc.get("description"), zh);
    if !description.is_empty() {
        nodes.push(text(description).dim().into());
    }
    if entry.origin != Origin::Here {
        nodes.push(text(env.t("detail.unreviewed")).tone(Tone::Warn).into());
    }
    if entry.revoked {
        nodes.push(text(env.t("refused.revoked")).tone(Tone::Danger).into());
    }
    if let Err(key) = steps::supported(&doc) {
        nodes.push(text(env.t(key)).tone(Tone::Warn).into());
    }
    nodes.extend(sentences(env, &summary));
    if let Some(keys) = doc.get("keybinding").and_then(Value::as_str).filter(|_| surfaces_of(&doc).iter().any(|surface| surface == "hotkey")) {
        let taken = actions.live.refused_keys.contains(&format!("run:{id}"));
        let key = if taken { "detail.hotkey_taken" } else { "detail.hotkey" };
        nodes.push(text(env.tf(key, &[("keys", &env.shortcut(keys))])).dim().into());
    }
    let id_owned = || id.to_owned();
    let mut buttons: Vec<Node> = vec![
        button(env.t(if entry.off { "detail.try" } else { "detail.run" })).primary().on(Act::Start { id: id_owned(), trial: entry.off }).into(),
        button(env.t(if entry.off { "detail.turn_on" } else { "detail.turn_off" })).on(Act::Switch(id_owned())).into(),
        button(env.t("detail.edit")).on(Act::Edit(id_owned())).into(),
        button(env.t("detail.export")).on(Act::Export(id_owned())).into(),
        button(env.t(if actions.library.pinned.contains(&id_owned()) { "detail.unpin" } else { "detail.pin" })).on(Act::Pin(id_owned())).into(),
        button(env.t("detail.copy_link")).disabled(share::link(&entry.text).is_none()).on(Act::CopyLink(id_owned())).into(),
    ];
    if entry.trust.is_some() {
        buttons.push(button(env.t("detail.forget")).ghost().on(Act::Forget(id_owned())).into());
    }
    buttons.push(button(env.t("detail.delete")).danger().confirm(env.t("detail.delete_sure")).on(Act::Delete(id_owned())).into());
    nodes.push(line(buttons));
    let secrets = steps::secrets_of(&doc);
    if !secrets.is_empty() {
        nodes.push(secret_form(env, &secrets, 0));
        let save = secrets.iter().map(|name| button(env.tf("detail.save_secret", &[("name", name)])).on(Act::SaveSecret { id: id_owned(), name: name.clone() }).into());
        nodes.push(line(save.collect()));
    }
    let usable = actions.library.available(id, env.system(), false).is_ok();
    nodes.extend(schedules(actions, env, id, usable));
    nodes
}

fn secret_form(env: &Env, names: &[String], ticket: u64) -> Node {
    let rows = names.iter().map(|name| Row::new(name.as_str(), name.as_str(), Control::Secret { kept: false, placeholder: env.t("ask.secret_hint").to_owned() }));
    form([Section { title: env.t("ask.secrets").to_owned(), rows: rows.collect(), ..Section::default() }]).on(Act::Secret(ticket)).into()
}

fn param_control(param: &Value, value: Option<&Value>) -> Control {
    let text = |value: Option<&Value>| value.map(|value| value.as_str().map_or_else(|| value.to_string(), str::to_owned)).unwrap_or_default();
    match param.get("type").and_then(Value::as_str).unwrap_or_default() {
        "boolean" => Control::Toggle(value.and_then(Value::as_bool) == Some(true)),
        "number" => Control::Number { value: value.and_then(Value::as_f64).unwrap_or_default(), min: -1e12, max: 1e12, step: 1.0 },
        "select" => {
            let options = param.get("options").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
            Control::Select { options: options.map(|option| Opt::new(option, option)).collect(), value: text(value) }
        }
        _ => Control::Text { value: text(value), placeholder: String::new() },
    }
}

fn ask(actions: &Actions, env: &Env, asking: &Asking) -> Vec<Node> {
    let id = &asking.request.id;
    let Some(entry) = actions.library.actions.get(id) else {
        return vec![back(env), text(env.t("refused.missing")).into()];
    };
    let zh = Actions::zh(env);
    let doc = entry.doc();
    let summary = summarize(&doc);
    let mut nodes = vec![back(env), text(actions.library.title(id, zh)).bold().into()];
    if let Some(why) = asking.why {
        nodes.push(text(env.t(why.key())).tone(Tone::Warn).into());
        if entry.origin != Origin::Here {
            nodes.push(text(env.t("detail.unreviewed")).tone(Tone::Warn).into());
        }
        nodes.extend(sentences(env, &summary));
        nodes.push(code(share::file_text(&doc.get("steps").cloned().unwrap_or_default().to_string())).into());
    }
    if input_of(&doc) != "none" && asking.text.len() > MOST_SHOWN_BYTES {
        nodes.push(text(env.tf("ask.input_long", &[("n", &asking.text.chars().count())])).dim().into());
    } else if input_of(&doc) != "none" {
        let field = textarea(format!("input-{}", asking.ticket), env.t("ask.input")).value(asking.text.as_str()).lines(3, 8);
        nodes.push(field.on(Act::Typed(Field::Input)).into());
    }
    let params: Vec<Row> = doc
        .get("params")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|param| {
            let key = param.get("id").and_then(Value::as_str)?;
            Some(Row::new(key, local_text(param.get("label"), zh), param_control(param, asking.params.get(key))))
        })
        .collect();
    if !params.is_empty() {
        nodes.push(form([Section { rows: params, ..Section::default() }]).on(Act::Param(asking.ticket)).into());
    }
    if !asking.missing.is_empty() {
        nodes.push(secret_form(env, &asking.missing, asking.ticket));
    }
    let ticket = asking.ticket;
    let mut buttons: Vec<Node> = vec![button(env.t("ask.run")).primary().on(Act::Confirm { ticket, always: false }).into()];
    if asking.why.is_some() && summary.risk == Risk::High {
        buttons.push(button(env.t("ask.always")).on(Act::Confirm { ticket, always: true }).into());
    }
    buttons.push(button(env.t("ask.cancel")).ghost().on(Act::Home).into());
    nodes.push(line(buttons));
    nodes
}

fn edit(env: &Env, draft: &Draft) -> Vec<Node> {
    let mut nodes = vec![back(env), text(env.t("edit.title")).bold().into(), text(env.t("edit.hint")).dim().into()];
    nodes.extend(draft.problems.iter().map(|problem| text(problem.as_str()).tone(Tone::Danger).into()));
    let key = format!("draft-{}", draft.id.as_deref().unwrap_or("new"));
    nodes.push(textarea(key, env.t("edit.body")).value(draft.text.as_str()).lines(10, 22).on(Act::Typed(Field::Draft)).into());
    nodes.push(line(vec![button(env.t("edit.save")).primary().on(Act::Save).into(), button(env.t("ask.cancel")).ghost().on(Act::Home).into()]));
    nodes
}

fn import(actions: &Actions, env: &Env, arriving: &Arriving) -> Vec<Node> {
    let mut nodes = vec![back(env), text(env.t("import.title")).bold().into()];
    nodes.extend(arriving.problems.iter().map(|problem| text(problem.as_str()).tone(Tone::Danger).into()));
    let Some(doc) = arriving.action.as_ref().and_then(|_| serde_json::from_str::<Value>(&arriving.text).ok()) else {
        let paste = textarea("import", env.t("import.paste")).placeholder(env.t("import.hint")).value(arriving.text.as_str()).lines(4, 12);
        nodes.push(paste.on(Act::Typed(Field::Paste)).into());
        nodes.push(List::of("drop", Vec::<fuyu_plugin::view::Row>::new()).empty(empty(env.t("import.drop"))).takes(Act::Dropped).into());
        nodes.push(line(vec![button(env.t("import.read")).primary().on(Act::Preview).into(), button(env.t("ask.cancel")).ghost().on(Act::Home).into()]));
        return nodes;
    };
    let zh = Actions::zh(env);
    let id = arriving.action.as_deref().unwrap_or_default();
    nodes.push(text(local_text(doc.get("title"), zh)).bold().into());
    nodes.push(text(env.t("detail.unreviewed")).tone(Tone::Warn).into());
    if actions.library.actions.contains_key(id) {
        nodes.push(text(env.tf("import.replaces", &[("title", &actions.library.title(id, zh))])).tone(Tone::Warn).into());
    }
    nodes.extend(sentences(env, &summarize(&doc)));
    nodes.push(code(share::file_text(&arriving.text)).into());
    nodes.push(line(vec![button(env.t("ask.cancel")).primary().on(Act::Home).into(), button(env.t("import.accept")).on(Act::Accept).into()]));
    nodes
}

fn back(env: &Env) -> Node {
    line(vec![button(env.t("back")).icon("arrow-left").ghost().on(Act::Home).into()])
}

fn widget(actions: &Actions, env: &Env) -> Node {
    let zh = Actions::zh(env);
    let tiles: Vec<Node> = actions
        .library
        .pinned
        .iter()
        .filter_map(|id| {
            let entry = actions.library.actions.get(id)?;
            let usable = actions.library.available(id, env.system(), false).is_ok() && !entry.off;
            Some(button(actions.library.title(id, zh)).disabled(!usable).on(Act::Tile(id.clone())).into())
        })
        .collect();
    if tiles.is_empty() {
        return empty(env.t("widget.empty")).into();
    }
    line(tiles)
}

pub(crate) fn view(actions: &Actions, surface: &Surface, env: &Env) -> Node {
    if surface.point == Point::Widget {
        return widget(actions, env);
    }
    if surface.point != Point::IslandPage {
        return column(Vec::<Node>::new()).into();
    }
    let mut nodes = top(actions, env);
    nodes.extend(match &actions.screen {
        Screen::List => list(actions, env),
        Screen::Detail(id) => detail(actions, env, id),
        Screen::Ask(asking) => ask(actions, env, asking),
        Screen::Edit(draft) => edit(env, draft),
        Screen::Import(arriving) => import(actions, env, arriving),
    });
    column(nodes).into()
}
