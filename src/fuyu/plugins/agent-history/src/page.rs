use fuyu_plugin::view::{
    Align, Button, EmptyKind, Opt, SendWhen, Size, Tone, badge, button, column, empty, icon, input, list, row, row_item, select, text,
};
use fuyu_plugin::{Env, Node, Row};

use crate::agents::record_label;
use crate::day;
use crate::model::{Record, Settings, folder_name, group_by_day};
use crate::{Act, AgentHistory, LIST, Note, SEARCH_INPUT};

const NARROW_WIDTH: u32 = 360;
const MAX_ROWS_PER_ASK: usize = 60;

fn day_title(day: &str, today: &str, yesterday: &str, env: &Env) -> String {
    if day == today {
        env.t("page.today").to_owned()
    } else if day == yesterday {
        env.t("page.yesterday").to_owned()
    } else {
        day.to_owned()
    }
}

fn count_label(count: usize, env: &Env) -> String {
    if count == 1 {
        env.t("page.countOne").to_owned()
    } else {
        env.tf("page.count", &[("n", &count)])
    }
}

fn search_box(state: &AgentHistory, env: &Env) -> Node {
    let made = input(SEARCH_INPUT, env.t("page.searchLabel"))
        .value(&state.screen.query)
        .placeholder(env.t("page.searchPlaceholder"))
        .send(SendWhen::Every)
        .before(icon("search"))
        .on(Act::Query);
    if state.screen.query.is_empty() {
        made.into()
    } else {
        made.after(Button::icon_only("x", env.t("page.clearSearch")).on(Act::ClearQuery))
            .into()
    }
}

fn agent_select(providers: &[String], active: &str, names: &dyn Fn(&str) -> String, env: &Env) -> Node {
    let mut options = Vec::with_capacity(providers.len() + 1);
    options.push(Opt::new("", env.t("page.allAgents")));
    for provider in providers {
        options.push(Opt::new(provider.as_str(), names(provider)));
    }
    select(env.t("page.agentFilter"), options)
        .value(active)
        .on(Act::Provider)
        .into()
}

fn toolbar(state: &AgentHistory, providers: &[String], active: &str, env: &Env) -> Node {
    let settings_btn = Button::icon_only("settings-2", env.t("page.settings"))
        .ghost()
        .on(Act::OpenSettings);
    let width = env.frame().width;
    if width > 0 && width < NARROW_WIDTH {
        let top = row([search_box(state, env), settings_btn.into()])
            .gap(Size::S)
            .align(Align::Center);
        column([Node::from(top), agent_select(providers, active, &|provider| state.name_of(provider), env)])
            .gap(Size::S)
            .into()
    } else {
        row([search_box(state, env), agent_select(providers, active, &|provider| state.name_of(provider), env), settings_btn.into()])
            .gap(Size::S)
            .align(Align::Center)
            .into()
    }
}

fn empty_state(settings: &Settings, paused: bool, total_records: usize, env: &Env) -> Node {
    if paused && total_records == 0 {
        return empty(env.t("page.settingsLost"))
            .kind(EmptyKind::Failed)
            .action(button(env.t("page.settings")).on(Act::OpenSettings))
            .into();
    }
    if settings.retention_days == 0 && !paused {
        return empty(env.t("page.off"))
            .icon("history")
            .action(button(env.t("page.settings")).on(Act::OpenSettings))
            .into();
    }
    if total_records == 0 {
        return empty(env.t("page.empty")).icon("history").into();
    }
    empty(env.t("page.noMatch")).kind(EmptyKind::NoMatch).into()
}

fn note_text(note: &Note, env: &Env) -> String {
    match note {
        Note::FocusMiss => env.t("focus.miss").to_owned(),
        Note::FocusFail => env.t("focus.fail").to_owned(),
        Note::Error(message) => message.clone(),
    }
}

pub fn view(state: &AgentHistory, env: &Env) -> Node {
    if !state.loaded {
        if let Some(error) = &state.load_error {
            return empty(env.t("page.loadFail"))
                .kind(EmptyKind::Failed)
                .hint(error)
                .action(button(env.t("page.retry")).on(Act::RetryLoad))
                .into();
        }
        return empty(env.t("page.loading")).kind(EmptyKind::Loading).into();
    }

    let settings = Settings::read(env);
    let paused = state.is_paused(&settings);
    let all = state.capped_records();
    let total_records = all.len();
    let providers = state.providers_in(&all);
    let active = state.effective_provider(&providers);
    let filtered = state.filtered_records(&all, active);
    let groups = group_by_day(filtered);
    let offset = state.offset_min(env);
    let today = day::day_key(env.now_ms(), offset);
    let yesterday = day::days_before(env.now_ms(), offset, 1);

    let mut parts = vec![toolbar(state, &providers, active, env)];
    if paused && total_records > 0 {
        parts.push(text(env.t("page.settingsLost")).tone(Tone::Warn).size(Size::S).lines(3).into());
    }
    if state.save_problem {
        parts.push(text(env.t("page.saveFail")).tone(Tone::Warn).size(Size::S).lines(2).into());
    }

    let total: u32 = groups
        .iter()
        .map(|group| u32::try_from(group.records.len()).unwrap_or(u32::MAX))
        .fold(0u32, u32::saturating_add);
    let mut made = list(LIST, total)
        .name(env.t("page.listName"))
        .keys_from(SEARCH_INPUT)
        .empty(empty_state(&settings, paused, total_records, env));
    for group in &groups {
        let count = group.records.len();
        let label = day_title(&group.day, &today, &yesterday, env);
        made = made
            .group(&group.day, label, u32::try_from(count).unwrap_or(u32::MAX))
            .group_badge(&group.day, count_label(count, env));
    }
    parts.push(column([made]).grow().into());

    if let Some(note) = &state.screen.note {
        parts.push(text(note_text(note, env)).tone(Tone::Warn).size(Size::S).lines(2).into());
    }

    column(parts).gap(Size::S).grow().into()
}

fn make_row(record: &Record, offset: i32, env: &Env) -> Row {
    let title = record
        .title
        .as_deref()
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| env.t("row.untitled"));
    let row_id = format!("{}:{}", record.day, record.key);
    let mut item = row_item(row_id, title)
        .meta(badge(record_label(record)))
        .trail(text(day::clock_hm(record.updated_at, offset)).dim().size(Size::S))
        .on(Act::Focus(record.day.clone(), record.key.clone()));
    if let Some(host) = record.remote_host.as_deref().filter(|host| !host.is_empty()) {
        item = item.meta(badge(env.tf("row.remoteHost", &[("host", &host)])).tone(Tone::Info));
    } else if record.remote {
        item = item.meta(badge(env.t("row.remote")).tone(Tone::Info));
    }
    if let Some(model) = record.model.as_deref().filter(|model| !model.is_empty()) {
        item = item.meta(badge(model).tone(Tone::Dim));
    }
    if let Some(cwd) = record.cwd.as_deref().filter(|cwd| !cwd.is_empty()) {
        item = item.meta(text(folder_name(cwd)).dim().size(Size::S).lines(1));
    }
    item
}

pub fn rows(state: &AgentHistory, env: &Env, from: u32, to: u32) -> Vec<Row> {
    if !state.loaded {
        return Vec::new();
    }
    let all = state.capped_records();
    let providers = state.providers_in(&all);
    let active = state.effective_provider(&providers);
    let filtered = state.filtered_records(&all, active);
    let groups = group_by_day(filtered);
    let offset = state.offset_min(env);
    let take = usize::try_from(to.saturating_sub(from)).unwrap_or(0).min(MAX_ROWS_PER_ASK);
    groups
        .into_iter()
        .flat_map(|group| group.records)
        .skip(from as usize)
        .take(take)
        .map(|record| make_row(record, offset, env))
        .collect()
}
