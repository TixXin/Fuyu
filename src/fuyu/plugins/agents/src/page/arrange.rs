use fuyu_contracts_agents::{Session, Status, agents::Key};
use fuyu_plugin::{Env, sort_few};
use fuyu_plugin::view::Tone;
use serde::{Deserialize, Serialize};

use crate::nest;
use crate::rules::{MOST_FILTERS, Rules, folder_key, folder_name};
use crate::{book, jump};

const ACTIVITY_LIMIT: usize = 140;
const TITLE_LIMIT: usize = 120;
const LEFT_ASIDE_MS: u64 = 24 * 3_600_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViewMode {
    #[default]
    #[serde(alias = "split", alias = "bento")]
    Focused,
    Projects,
    Minimal,
}

impl ViewMode {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Focused, "focused"),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Waiting,
    YourTurn,
    Failed,
    Working,
    Stale,
    Later,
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
            Self::Waiting | Self::YourTurn | Self::Later => "hand",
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
            Self::Waiting | Self::YourTurn | Self::Stale => Tone::Warn,
            Self::Failed => Tone::Danger,
            Self::Working => Tone::Accent,
            Self::Done if unseen => Tone::Good,
            Self::Later | Self::Done | Self::Idle | Self::Ended => Tone::Dim,
        }
    }

    pub fn status_key(self) -> &'static str {
        match self {
            Self::Waiting => "status.waiting",
            Self::YourTurn | Self::Later => "status.yourTurn",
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
            Self::YourTurn | Self::Later => "light.yourTurn",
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
    pub hide_finished: bool,
    pub muted_folders: Vec<String>,
}

impl Store {
    pub fn is_default_arrange(&self) -> bool {
        self.view == ViewMode::Focused
            && self.sort == Sort::Status
            && !self.hide_finished
    }

    pub fn reset_arrange(&mut self) {
        self.view = ViewMode::Focused;
        self.sort = Sort::Status;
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
    pub names_folder: bool,
    pub folder: String,
    pub agent_label: String,
    pub activity: String,
    pub activity_is_prompt: bool,
    pub light: Light,
    pub helpers: Vec<Entry>,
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
    pub names_folder: bool,
    pub projects: usize,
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

pub fn is_helper(session: &Session) -> bool {
    !session.parent_id.is_empty() && session.turn_ms == 0 && session.link.is_empty()
}

pub(crate) fn status_rank(session: &Session) -> u8 {
    if !session.ended && session.status == Status::Waiting {
        0
    } else if is_urgent(session) {
        1
    } else if is_running(session) && !session.stale {
        2
    } else if is_running(session) {
        3
    } else if !session.ended {
        4
    } else {
        5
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
    pub fn is_big(&self) -> bool {
        status_bucket(&self.session) < 2
    }

    pub fn is_active(&self) -> bool {
        is_urgent(&self.session) || is_running(&self.session) || self.helpers_at_work() > 0
    }

    pub fn is_finished(&self) -> bool {
        !self.is_active() && self.light != Light::Later
    }

    pub fn helpers_at_work(&self) -> usize {
        self.helpers.iter().filter(|helper| helper.light == Light::Working).count()
    }

    fn is_left_aside(&self, now: u64) -> bool {
        self.light == Light::YourTurn && now.saturating_sub(self.session.updated_ms) >= LEFT_ASIDE_MS
    }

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
        Self {
            id,
            key,
            session,
            title,
            names_folder: false,
            folder,
            agent_label,
            activity,
            activity_is_prompt,
            light,
            helpers: Vec::new(),
        }
    }
}

pub fn prepare(sessions: &[Session], now: u64) -> Vec<Entry> {
    let listed: Vec<&Session> = sessions.iter().filter(|session| session.listed).collect();
    let parents = nest::parents(&listed, &vec![true; listed.len()]);
    let folds: Vec<bool> = listed
        .iter()
        .zip(&parents)
        .map(|(one, parent)| parent.is_some() && is_helper(one) && !one.pinned && !is_urgent(one))
        .collect();
    let holder = |mut at: usize| {
        while folds[at] {
            at = parents[at].unwrap_or(at);
        }
        at
    };
    let mut made: Vec<Option<Entry>> = listed.iter().map(|one| Some(Entry::from_session((*one).clone()))).collect();
    for at in (0..made.len()).filter(|at| folds[*at]) {
        let helper = made[at].take();
        if let Some(entry) = &mut made[holder(at)] {
            entry.helpers.extend(helper);
        }
    }
    let mut entries: Vec<Entry> = made.into_iter().flatten().collect();
    for entry in &mut entries {
        sort_few(&mut entry.helpers, |left, right| {
            let key = |one: &Entry| (one.light != Light::Working, std::cmp::Reverse(one.session.updated_ms));
            key(left).cmp(&key(right)).then_with(|| left.id.cmp(&right.id))
        });
        if entry.is_left_aside(now) {
            entry.light = Light::Later;
            (entry.session.your_turn, entry.session.unseen) = (false, false);
        }
    }
    entries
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
            .filter(|one| one.is_active())
            .count();
        let badge = (active > 0).then(|| {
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

fn tell_apart(rows: &mut [Entry]) {
    let alike: Vec<usize> = (0..rows.len())
        .filter(|&at| {
            let row = &rows[at];
            !row.title.is_empty() && !row.folder.is_empty() && row.session.parent_id.is_empty()
                && rows.iter().any(|other| other.title == row.title && other.folder != row.folder && other.session.parent_id.is_empty())
        })
        .collect();
    for at in alike {
        let row = &mut rows[at];
        row.title = format!("{} · {}", row.folder, row.title);
        row.names_folder = true;
    }
}

pub fn arrange(
    entries: &[Entry],
    store: &Store,
    env: &Env,
) -> Arranged {
    let total_listed = entries.len();
    let mut hidden_finished = 0;
    let mut found: Vec<&Entry> = entries
        .iter()
        .filter(|entry| {
            if store.hide_finished && entry.is_finished() && !entry.session.unseen {
                hidden_finished += 1;
                return false;
            }
            true
        })
        .collect();

    let need_count = found
        .iter()
        .filter(|entry| is_urgent(&entry.session))
        .count();
    let run_count = found
        .iter()
        .filter(|entry| entry.light == Light::Working)
        .count();
    let all_count = found.len();
    let done_count = found.iter().filter(|entry| entry.is_finished()).count();
    let counts = [all_count, need_count, run_count, done_count];

    sort_entries(&mut found, store.sort);
    let sessions: Vec<&Session> = found.iter().map(|entry| &entry.session).collect();
    let parents: Vec<Option<usize>> = nest::parents(&sessions, &vec![true; sessions.len()])
        .into_iter()
        .enumerate()
        .map(|(at, parent)| parent.filter(|&parent| store.sort != Sort::Status || status_rank(sessions[at]) >= status_rank(sessions[parent])))
        .collect();
    let filtered: Vec<Entry> = nest::order(&parents).into_iter().map(|at| found[at].clone()).collect();

    let (mut rows, groups) = if store.view == ViewMode::Projects { group_by_projects(filtered, env) } else { (filtered, Vec::new()) };

    let projects = rows.iter().enumerate().filter(|(at, row)| rows[..*at].iter().all(|known| known.folder != row.folder)).count();
    let groups = if projects > 1 { groups } else { Vec::new() };
    let names_folder = groups.is_empty() && rows.iter().any(|row| row.folder != rows[0].folder);
    if names_folder {
        tell_apart(&mut rows);
    }

    Arranged {
        rows,
        groups,
        counts,
        total_listed,
        hidden_finished,
        names_folder,
        projects,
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
