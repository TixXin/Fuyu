use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::view::{
    Align, Amount, Button, Clock, Icon, IconSource, List, Menu, Node, ROWS_PER_ASK,
    Size, Span, Text, Tone, badge, button, column, empty, icon, list, menu,
    menu_item, progress, row, row_item, text, time_text, toast,
};
use fuyu_plugin::{Env, Row};

use crate::page::arrange::{
    Arranged, Entry, Light, Sort, ViewMode, arrange, prepare,
};
use crate::page::detail::peek_card;
use crate::page::{LIST, PageAct, UNDO_SECONDS, can_clear};
use crate::joined::JoinedAct;
use crate::{Act, Agents};

const PLAIN_HELPERS: [&str; 7] = ["workflow-subagent", "fork", "general-purpose", "claude", "web-fetch", "Explore", "Plan"];
const MOST_HELPERS: usize = 12;
const INLINE_ROWS: usize = 20;
const NARROW_FRAME: u32 = 360;
const FOLDER_SHORT: usize = 18;
const FOLDER_WIDE: usize = 32;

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
    } else if !entry.session.parent_id.is_empty() && PLAIN_HELPERS.contains(&entry.title.as_str()) {
        env.t("row.helper")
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

fn more_menu(agents: &Agents, arranged: &Arranged, archived: usize, env: &Env) -> Menu {
    let clearing = arranged.rows.iter().filter(|entry| can_clear(entry)).count();
    let mut top = vec![
        menu_item("archive-finished", env.tf("arrange.archiveFinished", &[("n", &clearing)]))
            .icon("archive")
            .disabled(clearing == 0)
            .on(Act::Page(PageAct::ArchiveFinished)),
        menu_item("hide-finished", env.t("arrange.hideFinished"))
            .checked(agents.page.hide_finished)
            .stays()
            .on(Act::Page(PageAct::ToggleHideFinished)),
    ];
    if archived > 0 {
        let count = env.tf("page.archivedCount", &[("n", &archived)]);
        top.push(menu_item("archived", count).icon("archive-restore").on(Act::Archived(true)));
    }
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
    let shows = |mode: ViewMode| mode != ViewMode::Projects || arranged.projects > 1 || agents.page.view == mode;
    let views = ViewMode::ALL.into_iter().filter(|(mode, _)| shows(*mode)).map(|(mode, id)| {
        menu_item(format!("view-{id}"), env.t(&format!("view.{id}")))
            .checked(agents.page.view == mode)
            .on(Act::Page(PageAct::SetView(mode)))
    });
    let sorts = Sort::ALL.map(|(sort, id)| {
        menu_item(format!("sort-{id}"), env.t(&format!("sort.{id}")))
            .checked(agents.page.sort == sort)
            .on(Act::Page(PageAct::SetSort(sort)))
    });
    menu(env.t("arrange.label"), top)
        .icon("ellipsis")
        .size(Size::S)
        .group(env.t("arrange.view"), views)
        .group(env.t("arrange.sort"), sorts)
        .group("", [menu_item("joined", env.t("joined.title")).icon("plug").on(Act::Joined(JoinedAct::Show(true)))])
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
    } else if entry.session.status == Status::Done && !entry.session.last_reply.trim().is_empty() {
        Some(entry.activity.clone())
    } else {
        let does = doing(&entry.activity, &entry.session.last_prompt, env);
        Some(does).filter(|does| matches!(entry.light, Light::Working | Light::Waiting | Light::Stale) || does != env.t("do.tool"))
    }
}

fn is_setup(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'))
}

fn is_told(text: &str) -> bool {
    let text = text.trim_end_matches('…');
    let first = text.chars().next().unwrap_or(' ');
    let reads_as_words = !text.is_ascii() && !text.contains(" -") && !text.contains(['"', '\'']);
    reads_as_words || (first.is_ascii_uppercase() && !text.split(' ').next().is_some_and(is_setup))
}

fn first_step(raw: &str) -> &str {
    const JOINS: [&str; 5] = ["&&", "; ", " | ", "<<", " > "];
    let mut rest = raw.trim();
    loop {
        rest = rest.trim_start_matches(['(', ' ', ';', '&']);
        let step = rest.find([';', '&']).map_or(rest, |at| &rest[..at]).trim();
        let (word, after) = step.split_once(' ').unwrap_or((step, ""));
        let skipped = match word {
            "cd" | "export" | "set" if step.len() < rest.len() || word == "cd" => step.len(),
            _ if is_setup(word) => word.len(),
            _ => break,
        };
        rest = &rest[skipped..];
        if after.is_empty() && rest.trim().is_empty() {
            break;
        }
    }
    JOINS.iter().filter_map(|join| rest.find(join)).min().map_or(rest, |at| &rest[..at]).trim()
}

fn command(raw: &str) -> String {
    if is_told(raw) {
        return raw.to_owned();
    }
    let mut quote = None;
    let mut plain = String::new();
    for ch in first_step(raw).chars() {
        match quote {
            Some(open) if open == ch => quote = None,
            Some(_) => {}
            None if matches!(ch, '"' | '\'') => quote = Some(ch),
            None => plain.push(ch),
        }
    }
    let names = |word: &&str| word.starts_with(|ch: char| ch.is_ascii_alphabetic() || matches!(ch, '.' | '/' | '~'));
    let mut words = plain.split_whitespace();
    let program = words.next().map(crate::rules::folder_name);
    let rest = words.filter(names).map(crate::rules::folder_name).filter(|word| !word.is_empty());
    program.into_iter().chain(rest.take(2)).collect::<Vec<_>>().join(" ")
}

pub(crate) fn doing(activity: &str, prompt: &str, env: &Env) -> String {
    if prompt.starts_with(activity.trim_end_matches('…')) {
        return activity.to_owned();
    }
    let activity = activity.split_once("needs your permission to use ").map_or(activity, |(_, tool)| tool);
    let (tool, rest) = activity.split_once(' ').unwrap_or((activity, ""));
    let (key, is_path) = match tool {
        "Bash" | "PowerShell" | "Shell" | "run_command" | "exec_command" | "run_in_terminal" | "Monitor" => ("do.run", false),
        "Read" | "read_file" | "view_file" => ("do.read", true),
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "write_to_file" | "replace_file_content" => ("do.edit", true),
        "Grep" | "Glob" | "grep_search" | "find_by_name" => ("do.search", false),
        "WebFetch" | "WebSearch" | "search_web" | "navigate" => ("do.web", false),
        "Agent" | "Task" => ("do.agent", false),
        "TodoWrite" | "update_plan" => ("do.plan", false),
        "Skill" => ("do.skill", false),
        "SendMessage" | "send_message" => ("do.message", false),
        "AskUserQuestion" | "ask_question" | "ask_user" => ("do.ask", false),
        "ToolSearch" => return env.t("do.tool").to_owned(),
        _ if !is_name(tool) => return activity.to_owned(),
        _ if rest.trim().is_empty() => return env.t("do.tool").to_owned(),
        _ if tool.contains('_') || tool.chars().skip(1).any(|ch| ch.is_ascii_uppercase()) => return rest.to_owned(),
        _ => return activity.to_owned(),
    };
    let rest = match key {
        "do.run" => command(rest),
        _ if is_path => crate::rules::folder_name(rest).to_owned(),
        _ => rest.to_owned(),
    };
    let does = env.t(key);
    if rest.trim().is_empty() { does.to_owned() } else { format!("{does} · {rest}") }
}

fn is_name(word: &str) -> bool {
    word.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

const ICONS: [&str; 13] = [
    "antigravity", "claudeCode", "codebuddy", "codex", "copilot", "cursor", "droid", "grok", "kimiCode", "mimo", "opencode",
    "qoder", "qwen",
];
const NEARLY_FULL: f64 = 0.8;

fn agent_mark(entry: &Entry, env: &Env) -> Node {
    let name = shown_agent(entry, env);
    match ICONS.iter().find(|id| **id == entry.session.agent) {
        Some(id) => Icon::of(IconSource::Asset(format!("assets/agents/{id}.png"))).name(name).into(),
        None => text(name).dim().size(Size::S).into(),
    }
}

fn figures(entry: &Entry, env: &Env) -> Node {
    let session = &entry.session;
    let beside = |parts: [Node; 2], gap: Size| -> Node { row(parts).gap(gap).align(Align::Center).into() };
    let words = |words: String| -> Node { text(words).dim().size(Size::S).into() };
    let speed = (session.speed > 0).then(|| beside([icon("zap").size(Size::Xs).tone(Tone::Dim).into(), words(format!("{} tok/s", session.speed))], Size::Xs));
    let (used, window) = (session.context_used, session.context_window);
    let context = (used > 0 && used <= window).then(|| {
        let share = used as f64 / window as f64;
        let percent = (used * 100 + window / 2) / window;
        let ring = progress(env.tf("row.context", &[("percent", &percent)]), Amount::Value(share)).ring().size(Size::Xs).tone(Tone::Dim).with_steps(vec![(NEARLY_FULL, Tone::Warn)]);
        beside([words(format!("{percent}%")), ring.into()], Size::S)
    });
    row(speed.into_iter().chain(context)).gap(Size::L).align(Align::Center).into()
}

pub(crate) fn when(entry: &Entry) -> Option<Node> {
    let session = &entry.session;
    let clock = if entry.light == Light::Working && session.turn_ms > 0 { Clock::Elapsed(session.turn_ms) } else { Clock::Ago(session.updated_ms) };
    (session.updated_ms > 0).then(|| time_text(clock).size(Size::S).tone(Tone::Dim).into())
}

fn helper_lines(entry: &Entry, env: &Env) -> Vec<Node> {
    let line = |helper: &Entry| {
        let mut words = vec![Span::new(shown_title(helper, env))];
        words.extend(activity_text(helper, env).map(|doing| Span::new(format!("  {doing}")).tone(Tone::Dim)));
        let parts = [status_icon(helper, env), Text::rich(words).size(Size::S).lines(1).grow().into()];
        row(parts.into_iter().chain(when(helper))).gap(Size::S).align(Align::Center).into()
    };
    let (over, going): (Vec<&Entry>, Vec<&Entry>) = entry.helpers.iter().partition(|helper| helper.session.ended || helper.is_finished());
    let rest = going.len().saturating_sub(MOST_HELPERS);
    let more = (rest > 0).then(|| text(env.tf("row.moreHelpers", &[("n", &rest)])).dim().size(Size::S).into());
    let done = (!over.is_empty()).then(|| {
        let mut names: Vec<&str> = Vec::new();
        for name in over.iter().map(|helper| shown_title(helper, env)) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let words = format!("{}  {}", env.tf("row.doneHelpers", &[("n", &over.len())]), names.join(env.t("row.and")));
        let mark = icon("circle-check").tone(Tone::Dim).size(Size::S);
        row([Node::from(mark), text(words).dim().size(Size::S).lines(2).grow().into()]).gap(Size::S).align(Align::Start).into()
    });
    going.into_iter().take(MOST_HELPERS).map(line).chain(more).chain(done).collect()
}

fn draw_row(
    agents: &Agents,
    entry: &Entry,
    names_folder: bool,
    width: u32,
    env: &Env,
) -> Row {
    let title = shown_title(entry, env);
    let is_big = agents.page.view != ViewMode::Minimal;
    let tone = entry.light.tone(entry.session.unseen);
    let (words, problem) = match agents.row_problem(&entry.key) {
        Some((problem, tone)) => (Some(problem.to_owned()), Some(tone)),
        None => (activity_text(entry, env), None),
    };
    let mut name = Span::new(title);
    if entry.session.unseen || (is_big && entry.is_active()) {
        name = name.bold();
    }
    let mut spans = vec![name];
    let at_work = entry.helpers_at_work();
    let helpers = (at_work > 0).then(|| env.tf("row.helpers", &[("n", &at_work)]));
    if !is_big {
        let words = words.as_deref().map(|words| Span::new(words).tone(problem.unwrap_or(Tone::Dim)));
        let parts: Vec<Span> = helpers.as_deref().map(|helpers| Span::new(helpers).tone(Tone::Accent)).into_iter().chain(words).collect();
        for (at, part) in parts.into_iter().enumerate() {
            spans.extend([Span::new(if at == 0 { "  " } else { " · " }).tone(Tone::Dim), part]);
        }
    }
    let mut line = Row::new().with_id(entry.id.clone()).with_title(spans).lead(status_icon(entry, env)).on(Act::Jump(entry.key.clone())).with_children(helper_lines(entry, env));

    let mut about: Vec<Node> = Vec::new();
    if entry.session.pinned {
        about.push(icon("pin").name(env.t("row.pinned")).into());
    }
    if entry.session.remote {
        about.push(badge(env.t("row.remote")).tone(Tone::Info).into());
    }
    let folder_cap = if width < NARROW_FRAME { FOLDER_SHORT } else { FOLDER_WIDE };
    if names_folder && !entry.names_folder && !entry.folder.is_empty() && entry.folder != title {
        about.push(text(short(&entry.folder, folder_cap)).dim().size(Size::S).into());
    }
    let model = entry.session.facts.first().filter(|_| is_big && width >= NARROW_FRAME);
    about.extend(model.map(|model| text(short(model, FOLDER_WIDE)).dim().size(Size::S).into()));
    let kept = about.len();
    about.extend(when(entry));
    about.push(agent_mark(entry, env));

    line = about.into_iter().fold(line, Row::trail).keeps(u8::try_from(kept).unwrap_or(u8::MAX));
    if is_big {
        let status = Span::new(env.t(entry.light.status_key())).tone(tone);
        let rest = words.map(|words| Span::new(format!(" · {words}")).tone(problem.unwrap_or(Tone::Dim)));
        let helpers = helpers.map(|helpers| Span::new(format!(" · {helpers}")).tone(Tone::Accent));
        line = line
            .extra(Text::rich(std::iter::once(status).chain(helpers).chain(rest)).size(Size::S).lines(1))
            .card(tone);
        line = line.below(figures(entry, env));
    }
    line.button(Button::icon_only("archive", env.tf("row.archive", &[("title", &title)])).ghost().on(Act::Page(PageAct::ArchiveOne(entry.key.clone()))))
    .menu(row_menu(entry, title, env))
}

fn empty_view(agents: &Agents, arranged: &Arranged, env: &Env) -> Node {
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

pub(crate) fn is_list(id: &str) -> bool {
    id.strip_prefix(LIST).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

fn build_list(agents: &Agents, arranged: &Arranged, width: u32, env: &Env) -> List {
    let total = arranged.rows.len();
    let name = match agents.screen.opened {
        0 | 1 => LIST.to_owned(),
        times => format!("{LIST}-{times}"),
    };
    let mut table = if total <= INLINE_ROWS {
        let rows: Vec<Row> = arranged
            .rows
            .iter()
            .map(|entry| draw_row(agents, entry, arranged.names_folder, width, env))
            .collect();
        List::of(name, rows)
    } else {
        list(name, to_u32(total))
    };
    table = table
        .name(env.t("page.list"))
        .empty(empty_view(agents, arranged, env));

    for group in &arranged.groups {
        table = table.group(group.id.as_str(), group.title.as_str(), group.count);
        if let Some(badge_text) = &group.badge {
            table = table.group_badge(&group.id, badge_text.as_str());
        }
    }

    table.peeks(Act::Page(PageAct::Peek))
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

    let entries = prepare(known, env.now_ms());
    let arranged = arrange(
        &entries,
        &agents.page,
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

    if let Some(peek_id) = &agents.screen.peek
        && let Some(entry) = entries.iter().find(|one| &one.id == peek_id)
    {
        blocks.push(peek_card(entry, env));
    }

    if arranged.rows.is_empty() {
        blocks.push(empty_view(agents, &arranged, env));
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
    let mut foot: Vec<Node> = Vec::new();
    for (key, count, light) in [("foot.need", arranged.counts[1], Light::Waiting), ("foot.run", arranged.counts[2], Light::Working), ("foot.done", arranged.counts[3], Light::Done)] {
        if count > 0 {
            let words = text(env.tf(key, &[("n", &count)])).size(Size::S);
            foot.push(row([Node::from(icon(light.icon()).tone(light.tone(true)).size(Size::S)), words.into()]).gap(Size::Xs).align(Align::Center).into());
        }
    }
    foot.push(more_menu(agents, &arranged, hidden, env).into());
    blocks.push(row(foot).gap(Size::M).align(Align::Center).foot().into());

    column(blocks).gap(Size::S).padded().into()
}

pub fn rows(agents: &Agents, list_id: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
    if !is_list(list_id) {
        return Vec::new();
    }
    let entries = prepare(agents.sent.as_deref().unwrap_or_default(), env.now_ms());
    let arranged = arrange(
        &entries,
        &agents.page,
        env,
    );
    let span = to.saturating_sub(from).min(ROWS_PER_ASK) as usize;
    let width = env.frame().width;
    arranged
        .rows
        .iter()
        .skip(from as usize)
        .take(span)
        .map(|entry| draw_row(agents, entry, arranged.names_folder, width, env))
        .collect()
}
