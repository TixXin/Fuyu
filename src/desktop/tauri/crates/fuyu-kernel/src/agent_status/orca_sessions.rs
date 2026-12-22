use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
    path::Path,
    thread,
};

use serde_json::Value;

use crate::system::power_mode::{self, PowerMode, PowerRuntimeState};

use super::{
    env, orca, scan_hub, session_host, session_memory, session_process, session_records,
    sessions::AgentSessionSummary,
    snapshot::current_unix_millis,
    title::{shorten, tab_shows_title},
    window_focus::app_name,
};

const MAX_ENTRIES: usize = 200;
const MAX_TITLE_CHARS: usize = 80;
const MAX_REPLY_CHARS: usize = 200;
const MAX_FOLDER_CHARS: usize = 1024;
const MAX_FAILURES: u32 = 3;
const FROM_ORCA: &str = "orca";
const SAME_MOMENT_MS: i64 = 2 * 60 * 1000;
const STUCK_AFTER_MS: i64 = 60 * 1000;
const FAILED_EVERY_MS: i64 = 5 * 60 * 1000;
const LONGEST_TURN_MS: i64 = 6 * 60 * 60 * 1000;
const QUIET_AFTER_MS: i64 = 30 * 60 * 1000;
const LEFT_WAITING_AFTER_MS: i64 = 60 * 60 * 1000;
const UNREAD_AFTER_MS: i64 = 2 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Chat,
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrcaSession {
    pub id: String,
    pub kind: Kind,
    pub provider: &'static str,
    pub phase: &'static str,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub reply: Option<String>,
    pub updated_at: i64,
    pub pane: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Place {
    chat: Option<String>,
    pane: Option<String>,
    other_app: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Card {
    session_id: String,
    certain: bool,
}

#[derive(Debug, Default)]
struct Known {
    cards: HashMap<String, Card>,
    apart: HashMap<String, HashSet<String>>,
    unread: HashSet<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Closed,
    Failed,
    Read { exe: String, sessions: Vec<OrcaSession> },
}

#[derive(Debug, Default)]
struct State {
    sessions: Vec<OrcaSession>,
    exe: Option<String>,
    own_ids: HashSet<String>,
    hidden: HashSet<String>,
    cards: HashMap<String, Card>,
    apart: HashMap<String, HashSet<String>>,
    doubted_since: HashMap<String, i64>,
    busy_alone_since: HashMap<String, i64>,
    read_at: i64,
    busy: bool,
    reading: bool,
    started_at: Option<i64>,
    failures: u32,
    epoch: u64,
}

#[cfg(not(test))]
fn with_state<T>(run: impl FnOnce(&mut State) -> T) -> T {
    use std::sync::{Mutex, PoisonError};
    static STATE: Mutex<Option<State>> = Mutex::new(None);
    run(STATE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(State::default))
}

#[cfg(test)]
thread_local! {
    static TEST_STATE: std::cell::RefCell<Option<State>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn with_state<T>(run: impl FnOnce(&mut State) -> T) -> T {
    TEST_STATE.with_borrow_mut(|state| run(state.get_or_insert_with(State::default)))
}

#[cfg(test)]
pub fn pretend_orca_lists(agents: &str, now: i64) {
    let sessions = parse(agents, now).unwrap_or_default();
    with_state(|state| *state = State { sessions, started_at: Some(now), ..State::default() });
}

fn refresh_every_ms(busy: bool, failures: u32, power: PowerRuntimeState) -> i64 {
    if failures >= MAX_FAILURES {
        return FAILED_EVERY_MS;
    }
    match (power.active, power.mode, busy) {
        (true, _, true) => 10_000,
        (true, _, false) => 20_000,
        (false, PowerMode::Saver, true) => 45_000,
        (false, PowerMode::Saver, false) => 180_000,
        (false, _, true) => 20_000,
        (false, _, false) => 60_000,
    }
}

impl State {
    fn switch_off(&mut self) {
        *self = Self { epoch: self.epoch + 1, ..Self::default() };
    }

    fn claim_read(&mut self, now: i64, power: PowerRuntimeState) -> Option<u64> {
        let since = self.started_at.map(|started| now.saturating_sub(started));
        let due = since.is_none_or(|since| !(0..refresh_every_ms(self.busy, self.failures, power)).contains(&since));
        let free = !self.reading || since.is_none_or(|since| !(0..STUCK_AFTER_MS).contains(&since));
        if !due || !free {
            return None;
        }
        self.reading = true;
        self.started_at = Some(now);
        self.epoch += 1;
        Some(self.epoch)
    }

    fn finish(&mut self, epoch: u64, outcome: Outcome) -> bool {
        if epoch != self.epoch {
            return false;
        }
        self.reading = false;
        let (exe, sessions) = match outcome {
            Outcome::Read { exe, sessions } => {
                self.failures = 0;
                (Some(exe), sessions)
            }
            Outcome::Closed => {
                self.failures = 0;
                (None, Vec::new())
            }
            Outcome::Failed => {
                self.failures = self.failures.saturating_add(1);
                if self.failures < MAX_FAILURES {
                    return false;
                }
                (None, Vec::new())
            }
        };
        self.exe = exe;
        let ids: HashSet<&str> = sessions.iter().map(|session| session.id.as_str()).collect();
        self.own_ids.retain(|id| ids.contains(id.as_str()));
        self.hidden.retain(|id| ids.contains(id.as_str()));
        self.cards.retain(|id, _| ids.contains(id.as_str()));
        self.apart.retain(|id, _| ids.contains(id.as_str()));
        self.doubted_since.retain(|id, _| ids.contains(id.as_str()));
        self.busy_alone_since.retain(|id, _| ids.contains(id.as_str()));
        self.read_at = self.started_at.unwrap_or_default();
        self.busy &= sessions.iter().any(|session| is_active(session.phase));
        let shown = |session: &&OrcaSession| !self.hidden.contains(&session.id);
        let changed = !self.sessions.iter().filter(shown).eq(sessions.iter().filter(shown));
        self.sessions = sessions;
        changed
    }

    fn drop_disproved_guesses(&mut self, own: &[AgentSessionSummary], now: i64) {
        for entry in &self.sessions {
            let guess = self.cards.get(&entry.id).filter(|card| !card.certain);
            let Some(session) = guess.and_then(|card| own.iter().find(|session| session.session_id == card.session_id)) else {
                continue;
            };
            if !contradicts(entry, session) {
                self.doubted_since.remove(&entry.id);
                continue;
            }
            let since = *self.doubted_since.entry(entry.id.clone()).or_insert(now);
            if self.read_at > since + SAME_MOMENT_MS {
                self.doubted_since.remove(&entry.id);
                self.cards.remove(&entry.id);
                self.apart.entry(entry.id.clone()).or_default().insert(session.session_id.clone());
            }
        }
    }

    fn known(&self, now: i64) -> Known {
        let unread = self.busy_alone_since.iter().filter(|(_, since)| now - **since > UNREAD_AFTER_MS).map(|(id, _)| id.clone()).collect();
        Known { cards: self.cards.clone(), apart: self.apart.clone(), unread }
    }
}

#[cfg(test)]
fn switched_on() -> bool {
    with_state(|state| state.started_at.is_some())
}

#[cfg(not(test))]
fn switched_on() -> bool {
    !cfg!(feature = "test-support")
        && env::agent_switched_on()
        && crate::settings::try_global()
            .is_some_and(|hub| hub.settings().read::<crate::background::BackgroundSettings>().agent_orca_sessions)
}

fn read_orca() -> Outcome {
    let Some(exe) = orca::running_exe() else {
        return Outcome::Closed;
    };
    match orca::list_agents(Path::new(&exe)).and_then(|list| parse(&list, current_unix_millis())) {
        Some(sessions) => Outcome::Read { exe, sessions },
        None => Outcome::Failed,
    }
}

fn read_in_background(epoch: u64) {
    let started = thread::Builder::new().name("orca-sessions".into()).spawn(move || {
        let outcome = read_orca();
        let changed = with_state(|state| state.finish(epoch, outcome));
        if changed {
            scan_hub::clear();
            env::wake_notices();
            env::notify_host_changed();
        }
    });
    if started.is_err() {
        with_state(|state| state.finish(epoch, Outcome::Failed));
    }
}

fn clean(text: &str, max_chars: usize) -> Option<String> {
    let plain: String = text
        .chars()
        .filter(|c| c.is_whitespace() || !(c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')))
        .collect();
    shorten(&plain, max_chars)
}

fn folder(worktree_id: &str) -> Option<String> {
    let (_, path) = worktree_id.split_once("::")?;
    let bytes = path.as_bytes();
    let absolute = path.starts_with('/') || path.starts_with(r"\\") || (bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':');
    (absolute && path.chars().count() <= MAX_FOLDER_CHARS && !path.chars().any(char::is_control)).then(|| path.to_string())
}

fn is_pane_key(key: &str) -> bool {
    (1..=256).contains(&key.len()) && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
}

fn parse_entry(entry: &Value, now: i64) -> Option<OrcaSession> {
    if entry["hostId"].as_str().is_some_and(|host| host != "local") {
        return None;
    }
    let kind = match entry["kind"].as_str()? {
        "chat" => Kind::Chat,
        "terminal" => Kind::Terminal,
        _ => return None,
    };
    let phase = match entry["state"].as_str()? {
        "working" => "running",
        "blocked" | "waiting" => "waiting",
        "done" => "completed",
        _ => return None,
    };
    Some(OrcaSession {
        id: entry["orcaSessionId"].as_str().filter(|id| orca::is_chat_id(id))?.to_string(),
        kind,
        provider: orca::provider_for_agent(entry["agent"].as_str()?)?,
        phase,
        cwd: entry["worktreeId"].as_str().and_then(folder),
        title: entry["title"].as_str().and_then(|title| clean(title, MAX_TITLE_CHARS)),
        reply: entry["lastAssistantMessage"].as_str().and_then(|reply| clean(reply, MAX_REPLY_CHARS)),
        updated_at: entry["updatedAt"].as_i64().filter(|at| *at > 0)?.min(now),
        pane: entry["paneKey"].as_str().filter(|key| is_pane_key(key)).map(str::to_string),
    })
}

fn parse(list: &str, now: i64) -> Option<Vec<OrcaSession>> {
    let payload: Value = serde_json::from_str(list).ok()?;
    if payload["ok"] != true {
        return None;
    }
    let mut newest: HashMap<String, OrcaSession> = HashMap::new();
    for session in payload["result"]["agents"].as_array()?.iter().filter_map(|entry| parse_entry(entry, now)) {
        match newest.get(&session.id) {
            Some(known) if known.updated_at >= session.updated_at => {}
            _ => {
                newest.insert(session.id.clone(), session);
            }
        }
    }
    let mut sessions: Vec<OrcaSession> = newest.into_values().collect();
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
    sessions.truncate(MAX_ENTRIES);
    Some(sessions)
}

fn normalized(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn is_active(phase: &str) -> bool {
    matches!(phase, "running" | "waiting")
}

fn may_share_folder(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    let folders = entry.cwd.as_deref().map(normalized).zip(session.cwd.as_deref().map(normalized));
    folders.is_none_or(|(orca, own)| orca == own || own.starts_with(&format!("{orca}/")))
}

fn same_folder(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    entry.cwd.as_deref().map(normalized).zip(session.cwd.as_deref().map(normalized)).is_some_and(|(orca, own)| orca == own)
}

fn same_title(entry: &OrcaSession, session: &AgentSessionSummary) -> Option<bool> {
    let (orca, own) = entry.title.as_deref().zip(session.title.as_deref())?;
    Some(tab_shows_title(orca, own) || tab_shows_title(own, orca))
}

fn same_reply(entry: &OrcaSession, session: &AgentSessionSummary) -> Option<bool> {
    let (orca, own) = entry.reply.as_deref().zip(session.last_message.as_deref())?;
    (orca::reply_says_enough(orca) && orca::reply_says_enough(own)).then(|| orca::reply_snippet_matches(orca, own))
}

fn same_text(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    may_share_folder(entry, session) && (same_title(entry, session) == Some(true) || same_reply(entry, session) == Some(true))
}

fn other_text(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    same_title(entry, session) == Some(false) && same_reply(entry, session) == Some(false)
}

fn same_moment(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    (entry.updated_at - session.updated_at).abs() <= SAME_MOMENT_MS
}

fn has_ended(session: &AgentSessionSummary) -> bool {
    matches!(session.phase, "completed" | "failed")
}

fn same_time(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    same_moment(entry, session) || (is_active(entry.phase) && is_active(session.phase))
}

fn stopped_together(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    !is_active(entry.phase) && has_ended(session) && same_moment(entry, session)
}

fn contradicts(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    let moved_on = session.updated_at > entry.updated_at || has_ended(session);
    let waits_alone = entry.phase == "waiting" && !same_moment(entry, session) && moved_on;
    let stopped_with_other_text = entry.phase != "running" && !is_active(session.phase) && other_text(entry, session);
    waits_alone || stopped_with_other_text
}

fn same_agent(entry: &OrcaSession, session: &AgentSessionSummary) -> bool {
    session.remote_host.is_none() && session.provider == entry.provider
}

fn runs_in(entry: &OrcaSession, place: &Place) -> bool {
    place.chat.as_deref() == Some(entry.id.as_str()) || (entry.pane.is_some() && place.pane == entry.pane)
}

fn runs_elsewhere(entry: &OrcaSession, place: &Place) -> bool {
    !runs_in(entry, place) && (place.other_app || place.chat.is_some() || (entry.pane.is_some() && place.pane.is_some()))
}

fn certain_card<'a>(
    entry: &OrcaSession,
    sessions: &[AgentSessionSummary],
    before: Option<&Card>,
    place_of: &dyn Fn(usize) -> &'a Place,
) -> Option<usize> {
    let find = |same: &dyn Fn(usize, &AgentSessionSummary) -> bool| {
        sessions.iter().enumerate().find(|(index, session)| same_agent(entry, session) && same(*index, session)).map(|(index, _)| index)
    };
    sessions
        .iter()
        .position(|session| session.session_id == entry.id)
        .or_else(|| find(&|_, session| before.is_some_and(|card| card.certain && card.session_id == session.session_id)))
        .or_else(|| find(&|_, session| same_text(entry, session)))
        .or_else(|| find(&|index, _| runs_in(entry, place_of(index))))
}

type Fits<'a> = &'a dyn Fn(&OrcaSession, &AgentSessionSummary) -> bool;

fn own_cards<'a>(
    entries: &[&OrcaSession],
    sessions: &[AgentSessionSummary],
    known: &Known,
    place_of: &dyn Fn(usize) -> &'a Place,
) -> Vec<Option<(usize, bool)>> {
    let mut cards: Vec<Option<(usize, bool)>> =
        entries.iter().map(|entry| certain_card(entry, sessions, known.cards.get(&entry.id), place_of).map(|index| (index, true))).collect();
    let mut taken: HashSet<usize> = cards.iter().flatten().map(|(index, _)| *index).collect();
    let may_guess = |entry: &OrcaSession, session: &AgentSessionSummary| {
        let apart = known.apart.get(&entry.id).is_some_and(|sessions| sessions.contains(&session.session_id));
        let may_join = !known.unread.contains(&entry.id) || stopped_together(entry, session);
        !apart && may_join && same_time(entry, session) && !contradicts(entry, session)
    };
    let guesses: [Fits; 3] = [
        &|entry, session| known.cards.get(&entry.id).is_some_and(|card| card.session_id == session.session_id),
        &|entry, session| same_folder(entry, session) && may_guess(entry, session),
        &|entry, session| may_share_folder(entry, session) && may_guess(entry, session) && !other_text(entry, session),
    ];
    for fits in guesses {
        for (entry, card) in entries.iter().zip(cards.iter_mut()).filter(|(_, card)| card.is_none()) {
            let closest = sessions
                .iter()
                .enumerate()
                .filter(|(index, session)| {
                    !taken.contains(index) && same_agent(entry, session) && fits(entry, session) && !runs_elsewhere(entry, place_of(*index))
                })
                .min_by_key(|(_, session)| (entry.updated_at - session.updated_at).abs());
            if let Some((index, _)) = closest {
                taken.insert(index);
                *card = Some((index, false));
            }
        }
    }
    cards
}

fn is_recent(entry: &OrcaSession, now: i64, window_ms: i64) -> bool {
    let kept_ms = if entry.phase == "running" { LONGEST_TURN_MS } else { window_ms };
    now - entry.updated_at <= kept_ms
}

fn phase_now(entry: &OrcaSession, now: i64) -> &'static str {
    if entry.phase == "running" && now - entry.updated_at >= QUIET_AFTER_MS {
        return "stale";
    }
    entry.phase
}

fn still_busy(entry: &OrcaSession, now: i64) -> bool {
    match phase_now(entry, now) {
        "running" => true,
        "waiting" => now - entry.updated_at < LEFT_WAITING_AFTER_MS,
        _ => false,
    }
}

pub fn keeps_busy(phase: &str, session_id: &str, now: i64) -> bool {
    phase == "running" || (phase == "waiting" && listed(session_id).is_none_or(|entry| still_busy(&entry, now)))
}

pub fn any_busy(sessions: &[AgentSessionSummary], now: i64) -> bool {
    sessions.iter().any(|session| keeps_busy(session.phase, &session.session_id, now))
}

fn summary(entry: &OrcaSession, exe: Option<&str>, now: i64) -> AgentSessionSummary {
    AgentSessionSummary {
        provider: entry.provider,
        session_id: entry.id.clone(),
        cwd: entry.cwd.clone(),
        title: entry.title.clone(),
        title_source: Some(FROM_ORCA),
        model: None,
        effort: None,
        phase: phase_now(entry, now),
        last_message: entry.reply.clone(),
        reply_marker: None,
        reply_asks: false,
        updated_at: entry.updated_at,
        host: Some(session_host::orca_host(exe)),
        turn_started_at: None,
        last_prompt: None,
        current_tool: None,
        permission_mode: None,
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: None,
        closed: false,
        remote_host: None,
        context_tokens: None,
        context_percent: None,
        parent_id: None,
        failure_reason: None,
    }
}

fn place_of_process(pid: u32) -> Place {
    Place { chat: orca::chat_of_process(pid), pane: orca::pane_of_process(pid).filter(|pane| is_pane_key(pane)), other_app: false }
}

pub fn unlisted(home_dir: &Path, app_dir: &Path, sessions: &[AgentSessionSummary], now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    let on = switched_on();
    let (claimed, entries, exe, known) = with_state(|state| {
        if !on {
            if state.started_at.is_some() {
                state.switch_off();
            }
            return (None, Vec::new(), None, Known::default());
        }
        let claimed = state.claim_read(now, power_mode::runtime_state());
        state.drop_disproved_guesses(sessions, now);
        let known = state.known(now);
        (claimed, state.sessions.clone(), state.exe.clone(), known)
    });
    if let Some(epoch) = claimed {
        read_in_background(epoch);
    }
    if entries.is_empty() {
        return Vec::new();
    }
    let running: OnceCell<HashMap<String, u32>> = OnceCell::new();
    let places: Vec<OnceCell<Place>> = sessions.iter().map(|_| OnceCell::new()).collect();
    let find_place = |session: &AgentSessionSummary| {
        let record = session_records::read(app_dir, &session.session_id);
        let recorded_chat = record.as_ref().and_then(session_records::SessionRecord::orca_chat);
        let seen = session_memory::get(Some(app_dir), &session.session_id);
        let pid = record
            .as_ref()
            .and_then(session_records::SessionRecord::live_pid)
            .or_else(|| {
                (session.provider == super::claude_code::PROVIDER)
                    .then(|| running.get_or_init(|| session_process::running_sessions(home_dir)).get(&session.session_id).copied())
                    .flatten()
            });
        let place = pid.map(place_of_process).unwrap_or_default();
        let host = seen.as_ref().filter(|_| pid.is_some()).and_then(|seen| seen.host_exe.as_deref()).map(app_name);
        let chat = place.chat.or(recorded_chat).or_else(|| seen.and_then(|seen| seen.orca_chat));
        let other_app = chat.is_none() && place.pane.is_none() && host.is_some_and(|app| app != orca::ORCA_APP);
        Place { chat, pane: place.pane, other_app }
    };
    let place_of = |index: usize| places[index].get_or_init(|| find_place(&sessions[index]));
    let mut missing = Vec::new();
    let mut hidden = Vec::new();
    let mut matched = Vec::new();
    let mut unmatched = Vec::new();
    let recent: Vec<&OrcaSession> = entries.iter().filter(|entry| is_recent(entry, now, window_ms)).collect();
    let found = own_cards(&recent, sessions, &known, &place_of);
    for (entry, card) in recent.into_iter().zip(found) {
        if let Some((index, certain)) = card {
            matched.push((entry.id.clone(), Card { session_id: sessions[index].session_id.clone(), certain }));
        } else {
            unmatched.push(entry);
        }
        if card.is_some() || orca::has_chat_record(app_dir, &entry.id) {
            hidden.push(entry.id.clone());
        } else {
            missing.push(entry);
        }
    }
    with_state(|state| {
        state.busy = missing.iter().any(|entry| still_busy(entry, now));
        for entry in &missing {
            state.hidden.remove(&entry.id);
            if is_active(entry.phase) {
                state.busy_alone_since.entry(entry.id.clone()).or_insert(now);
            }
        }
        for entry in unmatched {
            let taken = state.cards.get(&entry.id).map(|card| card.session_id.clone());
            if let Some(session_id) = taken.filter(|id| sessions.iter().any(|session| session.session_id == *id)) {
                state.cards.remove(&entry.id);
                state.doubted_since.remove(&entry.id);
                state.apart.entry(entry.id.clone()).or_default().insert(session_id);
            }
        }
        for (id, _) in &matched {
            state.busy_alone_since.remove(id);
        }
        state.hidden.extend(hidden);
        state.own_ids.extend(matched.iter().filter(|(id, card)| *id == card.session_id).map(|(id, _)| id.clone()));
        state.cards.extend(matched);
    });
    missing.into_iter().map(|entry| summary(entry, exe.as_deref(), now)).collect()
}

pub fn is_from_orca(session: &AgentSessionSummary) -> bool {
    session.title_source == Some(FROM_ORCA)
}

pub fn listed(session_id: &str) -> Option<OrcaSession> {
    with_state(|state| state.sessions.iter().find(|session| session.id == session_id && !state.own_ids.contains(session_id)).cloned())
}

#[cfg(test)]
#[path = "orca_sessions_tests.rs"]
mod tests;
