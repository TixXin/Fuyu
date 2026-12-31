use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::view::{
    Align, Button, Clock, Columns, EmptyKind, List, Look, Menu, Node, ROWS_PER_ASK, Selection,
    SendWhen, Size, Span, Tab, Tone, badge, button, column, empty, icon, input, list, menu,
    menu_item, row, row_item, tabs, text, time_text, toast,
};
use fuyu_plugin::{Env, Row};

use crate::page::arrange::{
    Arranged, Entry, FilterTab, GroupBy, Light, Sort, ViewMode, arrange, is_running, is_urgent,
    prepare,
};
use crate::page::detail::{detail_card, peek_card};
use crate::page::{LIST, PageAct, SEARCH_INPUT, UNDO_SECONDS};
use crate::joined::JoinedAct;
use crate::{Act, Agents};

const INLINE_ROWS: usize = 20;
const SPLIT_WIDE: u32 = 520;
const SPLIT_NARROW: u32 = 480;
const NARROW_FRAME: u32 = 360;
const BENTO_MIN_WIDTH: f32 = 180.0;
const FOLDER_SHORT: usize = 18;
const FOLDER_WIDE: usize = 32;
const FACTS: usize = 2;

fn to_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

pub(crate) fn short(raw: &str, most: usize) -> String {
    if raw.chars().nth(most).is_none() {
        return raw.to_owned();
    }
    raw.chars().take(most.saturating_sub(1)).chain(['…']).collect()
}

pub(crate) fn shown_title<'a>(entry: &'a Entry, env: &'a Env) -> &'a str {
    if entry.title.is_empty() {
        env.t("row.untitled")
    } else {
        entry.title.as_str()
    }
}

pub(crate) fn shown_agent<'a>(entry: &'a Entry, env: &'a Env) -> &'a str {
    if entry.session.agent == "doubao" && env.locale().starts_with("en") {
        "Doubao"
    } else if entry.agent_label.is_empty() {
        env.t("row.unknownAgent")
    } else {
        entry.agent_label.as_str()
    }
}

fn arrange_menu(agents: &Agents, env: &Env) -> Menu {
    let mut top = vec![
        menu_item("hide-finished", env.t("arrange.hideFinished"))
            .checked(agents.page.hide_finished)
            .stays()
            .on(Act::Page(PageAct::ToggleHideFinished)),
    ];
    if !agents.page.muted_folders.is_empty() {
        let count = agents.page.muted_folders.len();
        top.push(
            menu_item(
                "clear-muted",
                env.tf("arrange.clearMuted", &[("n", &count)]),
            )
            .icon("eye")
            .on(Act::Page(PageAct::ClearMutedFolders)),
        );
    }
    if !agents.page.is_default_arrange() {
        top.push(
            menu_item("reset", env.t("arrange.reset"))
                .icon("rotate-ccw")
                .on(Act::Page(PageAct::ResetArrange)),
        );
    }
    let views = ViewMode::ALL.map(|(mode, id)| {
        menu_item(format!("view-{id}"), env.t(&format!("view.{id}")))
            .checked(agents.page.view == mode)
            .on(Act::Page(PageAct::SetView(mode)))
    });
    let sorts = Sort::ALL.map(|(sort, id)| {
        menu_item(format!("sort-{id}"), env.t(&format!("sort.{id}")))
            .checked(agents.page.sort == sort)
            .on(Act::Page(PageAct::SetSort(sort)))
    });
    let groups = GroupBy::ALL.map(|(group, id)| {
        menu_item(format!("group-{id}"), env.t(&format!("group.{id}")))
            .checked(agents.page.group == group)
            .on(Act::Page(PageAct::SetGroup(group)))
    });
    menu(env.t("arrange.label"), top)
        .icon("sliders-horizontal")
        .size(Size::S)
        .group(env.t("arrange.view"), views)
        .group(env.t("arrange.sort"), sorts)
        .group(env.t("arrange.group"), groups)
}

fn filter_bar(agents: &Agents, counts: &[usize; 4], env: &Env) -> Node {
    let defs = [
        (FilterTab::All, "filter.all", counts[0], false),
        (FilterTab::Need, "filter.need", counts[1], counts[1] > 0),
        (FilterTab::Run, "filter.run", counts[2], false),
        (FilterTab::Done, "filter.done", counts[3], false),
    ];
    let items = defs.map(|(tab, key, count, dot)| Tab::new()
        .with_id(tab.id().to_owned())
        .with_label(env.t(key).to_owned())
        .with_count(Some(to_u32(count)))
        .with_dot(dot));
    tabs(agents.screen.filter.id(), items)
        .name(env.t("page.filters"))
        .on(Act::Page(PageAct::Filter))
        .into()
}

fn row_menu(entry: &Entry, title: &str, env: &Env) -> Menu {
    let has_folder = !entry.session.folder.trim().is_empty();
    let can_reveal = has_folder && !entry.session.remote;
    let (pin_icon, pin_key) = if entry.session.pinned { ("pin-off", "menu.unpin") } else { ("pin", "menu.pin") };
    let first = [
        menu_item("read", env.t("menu.read"))
            .icon("message-square-text")
            .on(Act::Page(PageAct::MenuRead)),
        menu_item("focus", env.t("menu.focus"))
            .icon("app-window")
            .on(Act::Page(PageAct::MenuFocus)),
        menu_item("reveal", env.t("menu.reveal"))
            .icon("folder-open")
            .disabled(!can_reveal)
            .on(Act::Page(PageAct::MenuReveal)),
    ];
    let second = [
        menu_item("copy-path", env.t("menu.copyPath"))
            .icon("copy")
            .disabled(!has_folder)
            .on(Act::Page(PageAct::MenuCopyPath)),
        menu_item("copy-id", env.t("menu.copyId"))
            .icon("hash")
            .on(Act::Page(PageAct::MenuCopyId)),
        menu_item("seen", env.t("menu.seen"))
            .icon("check")
            .disabled(!entry.session.unseen)
            .on(Act::Page(PageAct::MenuSeen)),
    ];
    let third = [
        menu_item("pin", env.t(pin_key)).icon(pin_icon).on(Act::Page(PageAct::MenuPin)),
        menu_item("hide-folder", env.t("menu.hideFolder"))
            .icon("eye-off")
            .disabled(!has_folder)
            .on(Act::Page(PageAct::MenuHideFolder)),
        menu_item("archive", env.t("menu.archive"))
            .icon("archive")
            .shortcut("Delete")
            .danger()
            .on(Act::Page(PageAct::MenuArchive)),
    ];
    menu(env.tf("menu.label", &[("title", &title)]), first)
        .group("", second)
        .group("", third)
}

pub(crate) fn status_icon(entry: &Entry, env: &Env) -> Node {
    let mut mark = icon(entry.light.icon())
        .tone(entry.light.tone(entry.session.unseen))
        .name(env.t(entry.light.light_key()));
    if entry.light == Light::Working {
        mark = mark.spin();
    }
    mark.into()
}

fn activity_text(entry: &Entry, env: &Env) -> Option<String> {
    if entry.activity.is_empty() {
        return None;
    }
    if entry.activity_is_prompt {
        Some(env.tf("row.prompt", &[("text", &entry.activity)]))
    } else if entry.session.status == Status::Done {
        Some(entry.activity.clone())
    } else {
        Some(doing(&entry.activity, env))
    }
}

fn doing(activity: &str, env: &Env) -> String {
    let (tool, rest) = activity.split_once(' ').unwrap_or((activity, ""));
    let (key, is_path) = match tool {
        "Bash" | "PowerShell" | "Shell" | "run_command" | "exec_command" => ("do.run", false),
        "Read" | "read_file" | "view_file" => ("do.read", true),
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "write_to_file" | "replace_file_content" => ("do.edit", true),
        "Grep" | "Glob" | "grep_search" | "find_by_name" => ("do.search", false),
        "WebFetch" | "WebSearch" | "search_web" => ("do.web", false),
        "Agent" | "Task" => ("do.agent", false),
        "TodoWrite" | "update_plan" => ("do.plan", false),
        "Skill" => ("do.skill", false),
        _ => return activity.to_owned(),
    };
    let rest = if is_path { crate::rules::folder_name(rest) } else { rest };
    let does = env.t(key);
    if rest.trim().is_empty() { does.to_owned() } else { format!("{does} · {rest}") }
}

fn should_show_status_badge(view: ViewMode, entry: &Entry) -> bool {
    match view {
        ViewMode::Minimal => matches!(entry.light, Light::Waiting | Light::Failed | Light::Stale),
        ViewMode::Focused => !matches!(entry.light, Light::Done | Light::Idle),
        ViewMode::Split | ViewMode::Bento | ViewMode::Projects => true,
    }
}

fn should_show_activity(view: ViewMode, entry: &Entry) -> bool {
    match view {
        ViewMode::Minimal | ViewMode::Split => false,
        ViewMode::Projects => {
            is_urgent(&entry.session) || is_running(&entry.session) || entry.session.unseen
        }
        ViewMode::Focused | ViewMode::Bento => true,
    }
}

fn draw_row(
    agents: &Agents,
    entry: &Entry,
    hide_project: bool,
    width: u32,
    env: &Env,
) -> Row {
    let view = agents.page.view;
    let title = shown_title(entry, env);
    let span = if entry.session.unseen {
        Span::new(title).bold()
    } else {
        Span::new(title)
    };
    let on_press = if view == ViewMode::Split {
        Act::Page(PageAct::SelectRow(entry.key.clone()))
    } else {
        Act::Jump(entry.key.clone())
    };
    let mut line = Row::new().with_id(entry.id.clone()).with_title(vec![span])
    .lead(status_icon(entry, env))
    .on(on_press);

    if should_show_status_badge(view, entry) {
        let mut status_badge =
            badge(env.t(entry.light.status_key())).tone(entry.light.tone(entry.session.unseen));
        if entry.light == Light::Waiting && entry.session.unseen {
            status_badge = status_badge.blink();
        }
        line = line.meta(status_badge);
    }

    if entry.session.pinned {
        line = line.meta(icon("pin").name(env.t("row.pinned")));
    }

    if entry.session.unseen {
        line = line.meta(badge(env.t("row.unseen")).tone(Tone::Accent));
    }

    if entry.session.remote {
        line = line.meta(badge(env.t("row.remote")).tone(Tone::Info));
    }

    let folder_cap = if width < NARROW_FRAME {
        FOLDER_SHORT
    } else {
        FOLDER_WIDE
    };
    if !hide_project && !entry.folder.is_empty() && entry.folder != title {
        line = line.meta(text(short(&entry.folder, folder_cap)).dim().size(Size::S));
    }

    line = line.meta(text(shown_agent(entry, env)).dim().size(Size::S));
    if view != ViewMode::Minimal {
        for fact in entry.session.facts.iter().take(FACTS) {
            line = line.meta(text(short(fact, FOLDER_WIDE)).dim().size(Size::S));
        }
    }

    if entry.session.updated_ms > 0 {
        let ago = time_text(Clock::Ago(entry.session.updated_ms))
            .size(Size::S)
            .tone(Tone::Dim);
        line = if view == ViewMode::Bento {
            line.meta(ago)
        } else {
            line.trail(ago)
        };
    }

    if let Some((problem, tone)) = agents.row_problem(&entry.key) {
        line = line.extra(text(problem).tone(tone).size(Size::S).lines(1));
    } else if should_show_activity(view, entry)
        && let Some(words) = activity_text(entry, env)
    {
        line = line.extra(text(words).dim().size(Size::S).lines(1));
    }

    let archive_label = env.tf("row.archive", &[("title", &title)]);
    line.button(
        Button::icon_only("message-square-text", env.tf("row.read", &[("title", &title)]))
            .on(Act::Open(entry.key.clone())),
    )
    .button(
        Button::icon_only("archive", archive_label)
            .on(Act::Page(PageAct::ArchiveOne(entry.key.clone()))),
    )
    .menu(row_menu(entry, title, env))
}

fn empty_view(agents: &Agents, arranged: &Arranged, env: &Env) -> Node {
    if !agents.screen.query.trim().is_empty() {
        return empty(env.t("empty.noMatch"))
            .kind(EmptyKind::NoMatch)
            .hint(env.t("empty.noMatchHint"))
            .action(button(env.t("action.clearSearch")).on(Act::Page(PageAct::ClearSearch)))
            .into();
    }
    if agents.screen.filter != FilterTab::All && arranged.counts[0] > 0 {
        return empty(env.t("empty.filterEmpty"))
            .kind(EmptyKind::NoMatch)
            .action(button(env.t("action.showAll")).on(Act::Page(PageAct::ShowAllFilter)))
            .into();
    }
    if arranged.hidden_finished > 0 {
        return empty(env.t("empty.noActive"))
            .icon("circle-check")
            .hint(env.tf(
                "empty.hiddenFinished",
                &[("n", &arranged.hidden_finished)],
            ))
            .action(
                button(env.t("action.showFinished")).on(Act::Page(PageAct::ToggleHideFinished)),
            )
            .into();
    }
    if !agents.page.muted_folders.is_empty() {
        let muted = agents.muted_session_count();
        if muted > 0 {
            return empty(env.t("empty.sleepTitle"))
                .icon("eye-off")
                .hint(env.tf("empty.mutedFolders", &[("n", &muted)]))
                .action(
                    button(env.t("action.clearMutedFolders"))
                        .on(Act::Page(PageAct::ClearMutedFolders)),
                )
                .into();
        }
    }
    if agents.total_known_sessions() > 0 && arranged.total_listed == 0 {
        let hours: u64 = env.setting("sessionHours");
        let hours = if hours == 0 { 24 } else { hours };
        return empty(env.tf("empty.noneInHours", &[("hours", &hours)]))
            .icon("clock")
            .hint(env.t("empty.sleepHint"))
            .into();
    }
    if agents.none_connected() {
        return empty(env.t("empty.notJoined"))
            .icon("plug")
            .hint(env.t("empty.notJoinedHint"))
            .action(button(env.t("joined.title")).on(Act::Joined(JoinedAct::Show(true))))
            .into();
    }
    empty(env.t("empty.sleepTitle"))
        .icon("moon")
        .hint(env.t("empty.sleepHint"))
        .into()
}

fn build_list(agents: &Agents, arranged: &Arranged, width: u32, env: &Env) -> List {
    let total = arranged.rows.len();
    let mut table = if total <= INLINE_ROWS {
        let rows: Vec<Row> = arranged
            .rows
            .iter()
            .map(|entry| draw_row(agents, entry, arranged.hide_project_in_row, width, env))
            .collect();
        List::of(LIST, rows)
    } else {
        list(LIST, to_u32(total))
    };
    table = table
        .name(env.t("page.list"))
        .empty(empty_view(agents, arranged, env))
        .selection(Selection::Single, Act::Page(PageAct::Picked));

    for group in &arranged.groups {
        table = table.group(group.id.as_str(), group.title.as_str(), group.count);
        if let Some(badge_text) = &group.badge
            && agents.page.view != ViewMode::Bento
        {
            table = table.group_badge(&group.id, badge_text.as_str());
        }
    }

    if agents.page.view == ViewMode::Bento {
        table
            .grid(Columns::Least(BENTO_MIN_WIDTH))
            .look(Look::Tile)
            .gap(Size::S)
    } else {
        table = table
            .peeks(Act::Page(PageAct::Peek))
            .keys_from(SEARCH_INPUT);
        if agents.screen.query.is_empty() {
            table = table.digits(0);
        }
        table
    }
}

fn split_view(agents: &Agents, arranged: &Arranged, width: u32, env: &Env) -> Node {
    let selected = agents
        .screen
        .selected
        .as_deref()
        .and_then(|id| arranged.rows.iter().find(|entry| entry.id == id))
        .or_else(|| arranged.rows.first());

    if width < SPLIT_WIDE {
        if agents.screen.detail_open
            && let Some(entry) = selected
        {
            let back = button(env.t("detail.back"))
                .icon("arrow-left")
                .ghost()
                .on(Act::Page(PageAct::CloseDetail));
            return column([
                Node::from(row([back])),
                column([detail_card(agents, entry, env)]).card().into(),
            ])
            .gap(Size::S)
            .into();
        }
        return build_list(agents, arranged, width, env).into();
    }

    let right = match selected {
        Some(entry) => detail_card(agents, entry, env),
        None => text(env.t("detail.choose")).dim().into(),
    };
    let left = build_list(agents, arranged, width, env);
    row([
            Node::from(column([left]).grow()),
            column([right]).card().grow().into(),
        ])
        .align(Align::Start)
        .gap(Size::M).with_narrow(SPLIT_NARROW)
    .into()
}

fn archived_item(session: &Session, env: &Env) -> Row {
    let entry = Entry::from_session(session.clone());
    let restore = Button::icon_only("archive-restore", env.t("action.restore")).on(Act::Restore(entry.key.clone()));
    row_item(entry.id.clone(), shown_title(&entry, env))
        .meta(text(shown_agent(&entry, env)).dim().size(Size::S))
        .on(Act::Open(entry.key.clone()))
        .button(restore)
}

fn archived_view(known: &[Session], env: &Env) -> Node {
    let rows = known.iter().filter(|session| session.archived).take(INLINE_ROWS * 3);
    let table = List::of(LIST, rows.map(|session| archived_item(session, env)))
        .name(env.t("page.list"))
        .empty(empty(env.t("empty.noArchived")));
    let back = button(env.t("detail.back")).icon("arrow-left").ghost().on(Act::Archived(false));
    column([Node::from(row([back])), table.into()]).gap(Size::S).padded().into()
}

pub fn page(agents: &Agents, env: &Env) -> Node {
    let known = agents.sent.as_deref().unwrap_or_default();
    if agents.screen.archived {
        return archived_view(known, env);
    }

    let entries = prepare(known);
    let arranged = arrange(
        &entries,
        &agents.page,
        agents.screen.filter,
        &agents.screen.query,
        env,
    );
    let width = env.frame().width;
    let mut blocks: Vec<Node> = Vec::new();

    if let Some((words, tone)) = &agents.screen.problem {
        blocks.push(
            row([
                Node::from(text(words.as_str()).tone(*tone).grow()),
                Button::icon_only("x", env.t("action.dismiss"))
                    .on(Act::Page(PageAct::DismissProblem))
                    .into(),
            ])
            .gap(Size::S)
            .into(),
        );
    }

    blocks.extend(agents.card_nodes(env));

    let search = input(SEARCH_INPUT, env.t("page.search"))
        .placeholder(env.t("page.searchHint"))
        .value(agents.screen.query.as_str())
        .autofocus()
        .send(SendWhen::Every)
        .on(Act::Page(PageAct::Search))
        .submit(Act::Page(PageAct::SubmitSearch));

    blocks.push(
        row([
            Node::from(column([search]).grow()),
            arrange_menu(agents, env).into(),
            Button::icon_only("bot", env.t("joined.title")).on(Act::Joined(JoinedAct::Show(true))).into(),
        ])
        .gap(Size::S)
        .into(),
    );

    let show_filters = arranged.total_listed > 0
        || agents.screen.filter != FilterTab::All
        || !agents.screen.query.trim().is_empty();
    if show_filters {
        blocks.push(filter_bar(agents, &arranged.counts, env));
    }

    if let Some(peek_id) = &agents.screen.peek
        && let Some(entry) = entries.iter().find(|one| &one.id == peek_id)
    {
        blocks.push(peek_card(entry, env));
    }

    if arranged.rows.is_empty() {
        blocks.push(empty_view(agents, &arranged, env));
    } else if agents.page.view == ViewMode::Split {
        blocks.push(split_view(agents, &arranged, width, env));
    } else {
        blocks.push(build_list(agents, &arranged, width, env).into());
    }

    if let Some(undo) = agents.active_undo(env.now_ms()) {
        blocks.push(
            toast(undo.toast_id(), undo.message(env))
                .icon("archive")
                .undo(Act::Page(PageAct::Undo))
                .gone(Act::Page(PageAct::UndoGone))
                .seconds(UNDO_SECONDS)
                .into(),
        );
    } else if let Some((seq, words)) = &agents.screen.toast {
        blocks.push(
            toast(format!("info-{seq}"), words.as_str())
                .gone(Act::Page(PageAct::ToastGone))
                .seconds(3)
                .into(),
        );
    }

    let hidden = known.iter().filter(|session| session.archived).count();
    if hidden > 0 {
        let count = env.tf("page.archivedCount", &[("n", &hidden)]);
        blocks.push(button(count).icon("archive").ghost().on(Act::Archived(true)).into());
    }

    column(blocks).gap(Size::S).padded().into()
}

pub fn rows(agents: &Agents, list_id: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
    if list_id != LIST {
        return Vec::new();
    }
    let entries = prepare(agents.sent.as_deref().unwrap_or_default());
    let arranged = arrange(
        &entries,
        &agents.page,
        agents.screen.filter,
        &agents.screen.query,
        env,
    );
    let span = to.saturating_sub(from).min(ROWS_PER_ASK) as usize;
    let width = env.frame().width;
    arranged
        .rows
        .iter()
        .skip(from as usize)
        .take(span)
        .map(|entry| draw_row(agents, entry, arranged.hide_project_in_row, width, env))
        .collect()
}
