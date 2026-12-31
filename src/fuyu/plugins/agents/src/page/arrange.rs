use fuyu_contracts_agents::{Session, Status, agents::Key};
use fuyu_plugin::{Env, sort_few};
use fuyu_plugin::view::Tone;
use serde::{Deserialize, Serialize};

use crate::nest;
use crate::rules::{MOST_FILTERS, Rules, folder_key, folder_name};
use crate::{book, jump};

const ACTIVITY_LIMIT: usize = 140;
const TITLE_LIMIT: usize = 120;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViewMode {
    #[default]
    Focused,
    Split,
    Bento,
    Projects,
    Minimal,
}

impl ViewMode {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Focused, "focused"),
        (Self::Split, "split"),
        (Self::Bento, "bento"),
        (Self::Projects, "projects"),
        (Self::Minimal, "minimal"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Status,
    Recent,
    FirstSeen,
}

impl Sort {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Status, "status"),
        (Self::Recent, "recent"),
        (Self::FirstSeen, "firstSeen"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupBy {
    #[default]
    Computer,
    Project,
    Status,
    None,
}

impl GroupBy {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Computer, "computer"),
        (Self::Project, "project"),
        (Self::Status, "status"),
        (Self::None, "none"),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterTab {
    #[default]
    All,
    Need,
    Run,
    Done,
}

impl FilterTab {
    pub fn from_id(id: &str) -> Self {
        match id {
            "need" => Self::Need,
            "run" => Self::Run,
            "done" => Self::Done,
            _ => Self::All,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Need => "need",
            Self::Run => "run",
            Self::Done => "done",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Waiting,
    YourTurn,
    Failed,
    Working,
    Stale,
    Done,
    Idle,
    Ended,
}

impl Light {
    pub fn of(session: &Session) -> Self {
        if session.ended {
            return Self::Ended;
        }
        match session.status {
            Status::Waiting => Self::Waiting,
            Status::Failed => Self::Failed,
            Status::Working if session.stale => Self::Stale,
            Status::Working => Self::Working,
            Status::Done if session.your_turn => Self::YourTurn,
            Status::Done => Self::Done,
            Status::Idle => Self::Idle,
            _ => Self::Idle,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Waiting | Self::YourTurn => "hand",
            Self::Failed => "circle-x",
            Self::Working => "loader",
            Self::Stale => "clock",
            Self::Done => "circle-check",
            Self::Idle => "circle",
            Self::Ended => "circle-off",
        }
    }

    pub fn tone(self, unseen: bool) -> Tone {
        match self {
            Self::Waiting | Self::Stale => Tone::Warn,
            Self::Failed => Tone::Danger,
            Self::Working | Self::YourTurn => Tone::Accent,
            Self::Done if unseen => Tone::Good,
            Self::Done | Self::Idle | Self::Ended => Tone::Dim,
        }
    }

    pub fn status_key(self) -> &'static str {
        match self {
            Self::Waiting => "status.waiting",
            Self::YourTurn => "status.yourTurn",
            Self::Failed => "status.failed",
            Self::Working => "status.working",
            Self::Stale => "status.stale",
            Self::Done => "status.done",
            Self::Idle => "status.idle",
            Self::Ended => "status.ended",
        }
    }

    pub fn light_key(self) -> &'static str {
        match self {
            Self::Waiting => "light.waiting",
            Self::YourTurn => "light.yourTurn",
            Self::Failed => "light.failed",
            Self::Working => "light.working",
            Self::Stale => "light.stale",
            Self::Done => "light.done",
            Self::Idle => "light.idle",
            Self::Ended => "light.ended",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub view: ViewMode,
    pub sort: Sort,
    pub group: GroupBy,
    pub hide_finished: bool,
    pub muted_folders: Vec<String>,
}

impl Store {
    pub fn is_default_arrange(&self) -> bool {
        self.view == ViewMode::Focused
            && self.sort == Sort::Status
            && self.group == GroupBy::Computer
            && !self.hide_finished
    }

    pub fn reset_arrange(&mut self) {
        self.view = ViewMode::Focused;
        self.sort = Sort::Status;
        self.group = GroupBy::Computer;
        self.hide_finished = false;
    }

    pub fn mute_folder(&mut self, folder: &str) -> Option<String> {
        let key = folder_key(folder);
        if key.replace(['*', '/'], "").is_empty() {
            return None;
        }
        self.muted_folders.retain(|existing| *existing != key);
        self.muted_folders.push(key.clone());
        let spare = self.muted_folders.len().saturating_sub(MOST_FILTERS);
        self.muted_folders.drain(..spare);
        Some(key)
    }

    pub fn mutes(&self, folder: &str) -> bool {
        let folder = folder_key(folder);
        !folder.is_empty()
            && self.muted_folders.iter().any(|muted| folder == *muted || folder.starts_with(&format!("{muted}/")))
    }

    pub fn unmute_folder(&mut self, key: &str) {
        self.muted_folders.retain(|existing| existing != key);
    }

    pub fn rules_with(&self, mut rules: Rules) -> Rules {
        for folder in &self.muted_folders {
            if rules.folders.len() >= MOST_FILTERS {
                break;
            }
            if !rules.folders.contains(folder) {
                rules.folders.push(folder.clone());
            }
        }
        rules
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub key: Key,
    pub session: Session,
    pub title: String,
    pub folder: String,
    pub agent_label: String,
    pub activity: String,
    pub activity_is_prompt: bool,
    pub light: Light,
    pub search_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupSpec {
    pub id: String,
    pub title: String,
    pub count: u32,
    pub badge: Option<String>,
}

pub struct Arranged {
    pub rows: Vec<Entry>,
    pub groups: Vec<GroupSpec>,
    pub counts: [usize; 4],
    pub total_listed: usize,
    pub hidden_finished: usize,
    pub hide_project_in_row: bool,
}

pub fn one_line(raw: &str, most: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(most).collect()
}

pub fn is_urgent(session: &Session) -> bool {
    (!session.ended && (matches!(session.status, Status::Waiting | Status::Failed) || (session.status == Status::Done && session.your_turn)))
        || (session.ended && session.status == Status::Failed && session.unseen)
}

pub fn is_running(session: &Session) -> bool {
    !session.ended && session.status == Status::Working
}

pub fn is_active_or_unseen(session: &Session) -> bool {
    is_urgent(session) || is_running(session) || session.unseen
}

fn status_rank(session: &Session) -> u8 {
    if !session.ended && session.status == Status::Waiting {
        0
    } else if is_urgent(session) {
        1
    } else if is_running(session) && !session.stale {
        2
    } else if is_running(session) {
        3
    } else if session.unseen && !session.ended {
        4
    } else if !session.ended {
        5
    } else {
        6
    }
}

fn status_bucket(session: &Session) -> usize {
    if is_urgent(session) {
        0
    } else if is_running(session) {
        1
    } else if session.unseen {
        2
    } else {
        3
    }
}

fn first_seen_ms(session: &Session) -> u64 {
    if session.started_ms > 0 {
        session.started_ms
    } else {
        session.updated_ms
    }
}

impl Entry {
    pub fn from_session(session: Session) -> Self {
        let id = book::name(&session);
        let key = Key::new(session.agent.clone(), session.id.clone());
        let folder = folder_name(&session.folder).to_owned();
        let agent_label = jump::agent_name(&session).to_owned();
        let raw_title = jump::shown_title(&session).trim();
        let title = if !raw_title.is_empty() {
            one_line(raw_title, TITLE_LIMIT)
        } else if !agent_label.is_empty() {
            one_line(&agent_label, TITLE_LIMIT)
        } else {
            String::new()
        };
        let answered = session.status == Status::Done && !session.last_reply.trim().is_empty();
        let detail = one_line(if answered { &session.last_reply } else { &session.detail }, ACTIVITY_LIMIT);
        let (activity, activity_is_prompt) = if !detail.is_empty() {
            (detail, false)
        } else {
            let prompt = one_line(&session.last_prompt, ACTIVITY_LIMIT);
            let has_prompt = !prompt.is_empty();
            (prompt, has_prompt)
        };
        let light = Light::of(&session);
        let search_text = [
            title.as_str(),
            session.folder.as_str(),
            folder.as_str(),
            agent_label.as_str(),
            session.agent.as_str(),
            session.id.as_str(),
            session.detail.as_str(),
            session.last_prompt.as_str(),
            session.last_reply.as_str(),
        ]
        .join(" ")
        .to_lowercase();
        Self {
            id,
            key,
            session,
            title,
            folder,
            agent_label,
            activity,
            activity_is_prompt,
            light,
            search_text,
        }
    }

}

pub fn prepare(sessions: &[Session]) -> Vec<Entry> {
    sessions
        .iter()
        .filter(|session| session.listed)
        .cloned()
        .map(Entry::from_session)
        .collect()
}

fn matches_query(entry: &Entry, words: &[String], env: &Env) -> bool {
    if words.is_empty() {
        return true;
    }
    let status = env.t(entry.light.status_key()).to_lowercase();
    let light = env.t(entry.light.light_key()).to_lowercase();
    words.iter().all(|word| {
        entry.search_text.contains(word.as_str())
            || status.contains(word.as_str())
            || light.contains(word.as_str())
    })
}

fn matches_tab(entry: &Entry, tab: FilterTab) -> bool {
    match tab {
        FilterTab::All => true,
        FilterTab::Need => is_urgent(&entry.session),
        FilterTab::Run => is_running(&entry.session),
        FilterTab::Done => !is_urgent(&entry.session) && !is_running(&entry.session),
    }
}

fn sort_entries(entries: &mut [&Entry], sort: Sort) {
    sort_few(entries, |left, right| right.session.pinned.cmp(&left.session.pinned).then_with(|| match sort {
        Sort::Status => status_rank(&left.session)
            .cmp(&status_rank(&right.session))
            .then_with(|| right.session.updated_ms.cmp(&left.session.updated_ms))
            .then_with(|| left.id.cmp(&right.id)),
        Sort::Recent => right
            .session
            .updated_ms
            .cmp(&left.session.updated_ms)
            .then_with(|| left.id.cmp(&right.id)),
        Sort::FirstSeen => first_seen_ms(&right.session)
            .cmp(&first_seen_ms(&left.session))
            .then_with(|| right.session.updated_ms.cmp(&left.session.updated_ms))
            .then_with(|| left.id.cmp(&right.id)),
    }));
}

fn to_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn group_by_projects(
    sorted: Vec<Entry>,
    with_active_badge: bool,
    env: &Env,
) -> (Vec<Entry>, Vec<GroupSpec>) {
    let mut buckets: Vec<(String, String, Vec<Entry>)> = Vec::new();
    for entry in sorted {
        let project = if entry.folder.is_empty() {
            env.t("section.noProject").to_owned()
        } else {
            entry.folder.clone()
        };
        let key = if entry.session.remote {
            format!("remote:{}", project.to_lowercase())
        } else {
            format!("local:{}", project.to_lowercase())
        };
        let title = if entry.session.remote {
            format!("{project} · {}", env.t("row.remote"))
        } else {
            project
        };
        if let Some((_, _, members)) = buckets.iter_mut().find(|(known, _, _)| *known == key) {
            members.push(entry);
        } else {
            buckets.push((key, title, vec![entry]));
        }
    }
    let mut rows = Vec::new();
    let mut groups = Vec::new();
    for (index, (_, title, members)) in buckets.into_iter().enumerate() {
        let total = members.len();
        let active = members
            .iter()
            .filter(|one| is_urgent(&one.session) || is_running(&one.session))
            .count();
        let badge = (with_active_badge && active > 0).then(|| {
            env.tf(
                "section.projectActive",
                &[("total", &total), ("active", &active)],
            )
        });
        groups.push(GroupSpec {
            id: format!("proj-{index}"),
            title,
            count: to_u32(total),
            badge,
        });
        rows.extend(members);
    }
    (rows, groups)
}

fn group_by_status(sorted: Vec<Entry>, env: &Env) -> (Vec<Entry>, Vec<GroupSpec>) {
    let mut buckets: [Vec<Entry>; 4] = Default::default();
    for entry in sorted {
        buckets[status_bucket(&entry.session)].push(entry);
    }
    let labels = [
        ("status-need", "section.need"),
        ("status-run", "section.run"),
        ("status-review", "section.review"),
        ("status-done", "section.done"),
    ];
    let mut rows = Vec::new();
    let mut groups = Vec::new();
    for (bucket, (id, key)) in buckets.into_iter().zip(labels) {
        if bucket.is_empty() {
            continue;
        }
        groups.push(GroupSpec {
            id: id.to_owned(),
            title: env.t(key).to_owned(),
            count: to_u32(bucket.len()),
            badge: None,
        });
        rows.extend(bucket);
    }
    (rows, groups)
}

fn group_by_computer(sorted: Vec<Entry>, env: &Env) -> (Vec<Entry>, Vec<GroupSpec>) {
    let has_remote = sorted.iter().any(|entry| entry.session.remote);
    if !has_remote {
        return (sorted, Vec::new());
    }
    let (mut local, mut remote) = (Vec::new(), Vec::new());
    for entry in sorted {
        if entry.session.remote {
            remote.push(entry);
        } else {
            local.push(entry);
        }
    }
    let mut rows = Vec::with_capacity(local.len() + remote.len());
    let mut groups = Vec::new();
    if !local.is_empty() {
        groups.push(GroupSpec {
            id: "comp-local".to_owned(),
            title: env.t("section.thisComputer").to_owned(),
            count: to_u32(local.len()),
            badge: None,
        });
        rows.extend(local);
    }
    if !remote.is_empty() {
        groups.push(GroupSpec {
            id: "comp-remote".to_owned(),
            title: env.t("section.remote").to_owned(),
            count: to_u32(remote.len()),
            badge: None,
        });
        rows.extend(remote);
    }
    (rows, groups)
}

pub fn arrange(
    entries: &[Entry],
    store: &Store,
    filter: FilterTab,
    query: &str,
    env: &Env,
) -> Arranged {
    let total_listed = entries.len();
    let mut hidden_finished = 0;
    let visible: Vec<&Entry> = entries
        .iter()
        .filter(|entry| {
            if store.hide_finished && !is_active_or_unseen(&entry.session) {
                hidden_finished += 1;
                return false;
            }
            true
        })
        .collect();

    let words: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|word| !word.is_empty())
        .collect();

    let searched: Vec<&Entry> = visible
        .into_iter()
        .filter(|entry| matches_query(entry, &words, env))
        .collect();

    let need_count = searched
        .iter()
        .filter(|entry| is_urgent(&entry.session))
        .count();
    let run_count = searched
        .iter()
        .filter(|entry| is_running(&entry.session))
        .count();
    let all_count = searched.len();
    let done_count = all_count.saturating_sub(need_count + run_count);
    let counts = [all_count, need_count, run_count, done_count];

    let mut found: Vec<&Entry> = searched
        .into_iter()
        .filter(|entry| matches_tab(entry, filter))
        .collect();
    sort_entries(&mut found, store.sort);
    let sessions: Vec<&Session> = found.iter().map(|entry| &entry.session).collect();
    let parents = nest::parents(&sessions, &vec![true; sessions.len()]);
    let filtered: Vec<Entry> = nest::order(&parents).into_iter().map(|at| found[at].clone()).collect();

    let effective_group = if store.view == ViewMode::Projects {
        GroupBy::Project
    } else {
        store.group
    };

    let (rows, groups) = match effective_group {
        GroupBy::Project => group_by_projects(filtered, store.view == ViewMode::Projects, env),
        GroupBy::Status => group_by_status(filtered, env),
        GroupBy::Computer => group_by_computer(filtered, env),
        GroupBy::None => (filtered, Vec::new()),
    };

    let hide_project_in_row = matches!(effective_group, GroupBy::Project) && !groups.is_empty();

    Arranged {
        rows,
        groups,
        counts,
        total_listed,
        hidden_finished,
        hide_project_in_row,
    }
}

pub fn next_waiting(entries: &[Entry], last: Option<&str>) -> Option<Entry> {
    let mut waiting: Vec<&Entry> = entries
        .iter()
        .filter(|entry| {
            !entry.session.ended && is_urgent(&entry.session)
        })
        .collect();
    if waiting.is_empty() {
        return None;
    }
    sort_few(&mut waiting, |left, right| {
        left.session
            .updated_ms
            .cmp(&right.session.updated_ms)
            .then_with(|| left.id.cmp(&right.id))
    });
    let next_index = last
        .and_then(|key| waiting.iter().position(|entry| entry.id == key))
        .map_or(0, |index| (index + 1) % waiting.len());
    Some(waiting[next_index].clone())
}
