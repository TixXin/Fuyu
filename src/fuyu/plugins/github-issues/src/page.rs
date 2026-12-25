use fuyu_plugin::view::{
    Align, Button, Clock, EmptyKind, List, SendWhen, Size, Span, Tone, badge, button, column, empty, icon, input, list, row, row_item,
    text, time_text,
};
use fuyu_plugin::{Env, Node, Row};

use crate::fetch::Problem;
use crate::model::{FILTER_THRESHOLD, Issue, MAX_REPOS};
use crate::{Act, Group, Issues};

pub const LIST: &str = "issues";
pub const ADD: &str = "repo";
pub const FILTER: &str = "filter";

enum Line<'a> {
    Note(&'a str, String, Tone),
    Issue(&'a str, &'a Issue),
    Toggle(&'a str, usize, bool),
}

fn shown<'a>(group: &'a Group, issues: &'a Issues, env: &Env) -> Vec<&'a Issue> {
    let pulls: bool = env.setting("includePulls");
    let wanted = issues.filter.trim().to_lowercase();
    group
        .issues
        .iter()
        .filter(|issue| pulls || !issue.pull)
        .filter(|issue| {
            wanted.is_empty() || issue.title.to_lowercase().contains(&wanted) || format!("#{}", issue.number).contains(&wanted)
        })
        .collect()
}

pub fn problem_text(problem: &Problem, env: &Env) -> String {
    match problem {
        Problem::Missing => env.t("problem.missing").to_owned(),
        Problem::Rate => env.t("problem.rate").to_owned(),
        Problem::Other(why) => env.tf("problem.failed", &[("why", why)]),
    }
}

fn lines<'a>(issues: &'a Issues, env: &Env) -> Vec<(&'a str, String, Vec<Line<'a>>)> {
    let per_repo = env.setting::<usize>("perRepo").max(1);
    let filtering = !issues.filter.trim().is_empty();
    issues
        .repos
        .iter()
        .map(|repo| {
            let mut lines = Vec::new();
            let mut badge = String::new();
            match issues.group(repo) {
                None => lines.push(Line::Note(repo, env.t("group.loading").to_owned(), Tone::Dim)),
                Some(group) => {
                    if let Some(problem) = &group.problem {
                        lines.push(Line::Note(repo, problem_text(problem, env), Tone::Warn));
                    }
                    let all = shown(group, issues, env);
                    if group.loaded && (group.problem.is_none() || !all.is_empty()) {
                        badge = format!("{}{}", all.len(), if group.more { "+" } else { "" });
                    }
                    let open = filtering || issues.expanded.contains(repo);
                    let take = if open { all.len() } else { per_repo.min(all.len()) };
                    lines.extend(all.iter().take(take).map(|issue| Line::Issue(repo, issue)));
                    if !filtering && all.len() > per_repo {
                        lines.push(Line::Toggle(repo, all.len() - per_repo, open));
                    }
                    if all.is_empty() && group.problem.is_none() {
                        let key = match (group.loaded, filtering) {
                            (false, _) => "group.loading",
                            (true, true) => "group.unmatched",
                            (true, false) => "group.none",
                        };
                        lines.push(Line::Note(repo, env.t(key).to_owned(), Tone::Dim));
                    }
                }
            }
            (repo.as_str(), badge, lines)
        })
        .collect()
}

fn draw(line: &Line<'_>, env: &Env) -> Row {
    match line {
        Line::Note(repo, words, tone) => {
            let mut note = row_item(format!("{repo}!note"), "");
            note.title = vec![Span::new(words.as_str()).tone(*tone)];
            note
        }
        Line::Toggle(repo, hidden, open) => {
            let label = if *open { env.t("group.less").to_owned() } else { env.tf("group.more", &[("n", hidden)]) };
            let mut toggle = row_item(format!("{repo}!more"), "").on(Act::More((*repo).to_owned()));
            toggle.title = vec![Span::new(label).tone(Tone::Accent)];
            toggle
        }
        Line::Issue(repo, issue) => {
            let (symbol, tone) = if issue.pull { ("git-pull-request", Tone::Accent) } else { ("circle-dot", Tone::Good) };
            let mut item = row_item(format!("{repo}#{}", issue.number), issue.title.as_str())
                .lead(icon(symbol).tone(tone))
                .meta(text(format!("#{}", issue.number)).tone(Tone::Dim))
                .on(Act::Open(issue.url.clone()));
            if issue.pull {
                item = item.meta(badge("PR"));
            }
            if let Some(at) = issue.updated_ms.filter(|_| env.setting("showUpdated")) {
                item = item.meta(time_text(Clock::Ago(at)).tone(Tone::Dim));
            }
            if env.setting("showAuthor") && !issue.author.is_empty() {
                item = item.meta(text(issue.author.as_str()).tone(Tone::Dim));
            }
            if env.setting("showComments") && issue.comments > 0 {
                item = item.trail(icon("message-square").size(Size::S)).trail(text(issue.comments.to_string()).tone(Tone::Dim));
            }
            item
        }
    }
}

pub fn rows(issues: &Issues, env: &Env, from: u32, to: u32) -> Vec<Row> {
    lines(issues, env)
        .iter()
        .flat_map(|(_, _, lines)| lines)
        .skip(from as usize)
        .take(to.saturating_sub(from) as usize)
        .map(|line| draw(line, env))
        .collect()
}

fn add_box(issues: &Issues, env: &Env) -> Vec<Node> {
    let full = issues.repos.len() >= MAX_REPOS;
    let label = env.t(if issues.checking { "repo.checking" } else { "repo.add" });
    let field = input(ADD, env.t("repo.input"))
        .value(issues.draft.as_str())
        .placeholder(env.t("repo.hint"))
        .on(Act::Draft)
        .submit(Act::Add);
    let mut blocks = vec![row([Node::from(field), button(label).busy(issues.checking).disabled(full).on(Act::Add).into()]).into()];
    if full {
        blocks.push(text(env.t("repo.full")).tone(Tone::Dim).into());
    }
    if !issues.add_problem.is_empty() {
        blocks.push(text(issues.add_problem.as_str()).tone(Tone::Warn).into());
    }
    blocks
}

pub fn page(issues: &Issues, env: &Env) -> Node {
    if issues.repos.is_empty() {
        let open_settings = button(env.t("page.openSettings")).icon("settings").primary().on(Act::Settings);
        let blank = empty(env.t("page.empty"))
            .kind(EmptyKind::Nothing)
            .icon("circle-dot")
            .hint(env.t("page.setupHint"))
            .action(open_settings);
        let mut blocks: Vec<Node> = vec![blank.into(), row([button(env.t("repo.load")).on(Act::Sample)]).into()];
        blocks.extend(add_box(issues, env));
        return column(blocks).gap(Size::M).into();
    }
    let loaded: Vec<&Group> = issues.repos.iter().filter_map(|repo| issues.group(repo)).filter(|group| group.loaded).collect();
    let pulls: bool = env.setting("includePulls");
    let total: usize = loaded.iter().map(|group| group.issues.iter().filter(|issue| pulls || !issue.pull).count()).sum();
    let show_filter = total > FILTER_THRESHOLD || !issues.filter.is_empty();
    let left: Node = if show_filter {
        input(FILTER, env.t("page.filter"))
            .placeholder(env.t("page.filter"))
            .value(issues.filter.as_str())
            .send(SendWhen::Every)
            .on(Act::Filter)
            .into()
    } else {
        let words = if loaded.is_empty() { String::new() } else { env.tf("page.total", &[("n", &total)]) };
        text(words).tone(Tone::Dim).grow().into()
    };
    let again = env.t(if issues.loading() { "page.refreshing" } else { "page.refresh" });
    let refresh = Button::icon_only("refresh-cw", again).busy(issues.loading()).on(Act::Refresh);
    let open_settings = Button::icon_only("settings", env.t("page.settings")).on(Act::Settings);
    let mut blocks: Vec<Node> = vec![row([left, refresh.into(), open_settings.into()]).align(Align::Center).gap(Size::S).into()];
    if issues.sample {
        let change = button(env.t("page.changeRepo")).icon("settings").on(Act::Settings);
        let notice = row([Node::from(text(env.t("page.sample")).tone(Tone::Dim).grow()), change.into()])
            .align(Align::Center)
            .gap(Size::S);
        blocks.push(notice.into());
        blocks.extend(add_box(issues, env));
    }
    let groups = lines(issues, env);
    let count: usize = groups.iter().map(|(_, _, lines)| lines.len()).sum();
    let mut table = list(LIST, u32::try_from(count).unwrap_or(u32::MAX)).name(env.t("page.list"));
    if show_filter {
        table = table.keys_from(FILTER);
    }
    for (repo, badge, lines) in groups {
        table = table.group(repo, repo, u32::try_from(lines.len()).unwrap_or(u32::MAX)).group_badge(repo, badge);
    }
    blocks.push(table.into());
    column(blocks).gap(Size::S).into()
}

pub fn settings(issues: &Issues, env: &Env) -> Node {
    let mut blocks = add_box(issues, env);
    let repos = issues.repos.iter().map(|repo| {
        let remove = Button::icon_only("x", env.tf("repo.remove", &[("repo", repo)])).on(Act::Remove(repo.clone()));
        row_item(repo.as_str(), repo.as_str()).trail(remove)
    });
    let nothing = empty(env.t("page.empty"))
        .kind(EmptyKind::Nothing)
        .hint(env.t("page.setupHint"))
        .action(button(env.t("repo.load")).on(Act::Sample));
    blocks.push(List::of("repos", repos).name(env.t("repo.list")).empty(nothing).into());
    column(blocks).gap(Size::S).into()
}
