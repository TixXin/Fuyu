use super::{
    fetch::read_source,
    ics::CalendarEvent,
    snapshot::{is_holiday_source, window, window_for, CalendarSnapshot, SourceProblem, REFRESH_AFTER},
    sources,
};
use crate::integration_health::HealthTracker;
use fuyu_base::user_error::UserError;
use chrono::{DateTime, Local, Utc};
use sources::{CalendarSource, SourceKind};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(40);
const STUCK_AFTER: Duration = Duration::from_secs(10 * 60);
const HOLIDAY_MAX_BACKOFF_MS: i64 = 6 * 60 * 60_000;

struct Cached {
    snapshot: CalendarSnapshot,
    at_ms: i64,
    sources: Vec<CalendarSource>,
}

struct Kept {
    source: CalendarSource,
    events: Vec<CalendarEvent>,
}

struct Round {
    started: Instant,
    done: Mutex<Option<CalendarSnapshot>>,
    ready: Condvar,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);
static ROUND: Mutex<Option<Arc<Round>>> = Mutex::new(None);
static KEPT: Mutex<BTreeMap<String, Kept>> = Mutex::new(BTreeMap::new());
static SYNCED: Mutex<BTreeMap<String, i64>> = Mutex::new(BTreeMap::new());
static HEALTH: Mutex<BTreeMap<String, HealthTracker>> = Mutex::new(BTreeMap::new());
static LAST_ATTEMPT: Mutex<BTreeMap<String, i64>> = Mutex::new(BTreeMap::new());
static LAST_PROBLEM: Mutex<BTreeMap<String, UserError>> = Mutex::new(BTreeMap::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn refresh_due(last_ms: i64, now_ms: i64) -> bool {
    !(0..REFRESH_AFTER.as_millis() as i64).contains(&now_ms.saturating_sub(last_ms))
}

pub fn holiday_backoff_ms(consecutive_failures: u32) -> i64 {
    if consecutive_failures == 0 {
        return 0;
    }
    let base = REFRESH_AFTER.as_millis() as i64;
    let shift = consecutive_failures.saturating_sub(1).min(5);
    base.saturating_mul(1_i64 << shift).min(HOLIDAY_MAX_BACKOFF_MS)
}

fn in_holiday_backoff(source: &CalendarSource, failures: u32, last_attempt_ms: Option<i64>, now_ms: i64) -> bool {
    if !is_holiday_source(source) || failures == 0 {
        return false;
    }
    let Some(last) = last_attempt_ms else {
        return false;
    };
    let elapsed = now_ms.saturating_sub(last);
    elapsed >= 0 && elapsed < holiday_backoff_ms(failures)
}

pub async fn read_events(dir: &Path, refresh: bool) -> Result<CalendarSnapshot, UserError> {
    let sources = sources::read(dir)?;
    if sources.is_empty() {
        return Ok(CalendarSnapshot::default());
    }
    if !refresh {
        if let Some(cached) = lock(&CACHE).as_ref().filter(|cached| cached.sources == sources && !refresh_due(cached.at_ms, Utc::now().timestamp_millis())) {
            return Ok(with_sync(cached.snapshot.clone()));
        }
    }
    let round = start(dir.to_path_buf(), sources.clone(), refresh);
    let finished = tokio::task::spawn_blocking(move || wait(&round, WAIT)).await.ok().flatten();
    Ok(with_sync(finished.unwrap_or_else(|| pending(&sources))))
}

fn start(dir: PathBuf, sources: Vec<CalendarSource>, retry: bool) -> Arc<Round> {
    let mut current = lock(&ROUND);
    if let Some(round) = current.as_ref().filter(|round| round.started.elapsed() < STUCK_AFTER) {
        return round.clone();
    }
    let round = Arc::new(Round { started: Instant::now(), done: Mutex::new(None), ready: Condvar::new() });
    *current = Some(round.clone());
    let shared = round.clone();
    tokio::spawn(async move {
        let mut sources = sources;
        let (snapshot, changed, skipped) = read_all(&mut sources, retry).await;
        let sources = if changed { save_discovered(&dir, &sources).unwrap_or(sources) } else { sources };
        let at_ms = Utc::now().timestamp_millis();
        remember_with_skipped(&snapshot, &sources, at_ms, &skipped);
        let published = with_sync(snapshot.clone());
        *lock(&CACHE) = Some(Cached { snapshot: snapshot.clone(), at_ms, sources: sources.clone() });
        super::host::snapshot_updated(&published, &sources);
        let mut current = lock(&ROUND);
        if current.as_ref().is_some_and(|round| Arc::ptr_eq(round, &shared)) {
            *current = None;
        }
        drop(current);
        *lock(&shared.done) = Some(snapshot);
        shared.ready.notify_all();
    });
    round
}

fn wait(round: &Round, limit: Duration) -> Option<CalendarSnapshot> {
    let done = lock(&round.done);
    let (done, _) = round.ready.wait_timeout_while(done, limit, |done| done.is_none()).unwrap_or_else(PoisonError::into_inner);
    done.clone()
}

fn save_discovered(dir: &Path, read: &[CalendarSource]) -> Option<Vec<CalendarSource>> {
    sources::change(dir, |saved| {
        for source in saved.iter_mut() {
            if let Some(found) = read.iter().find(|found| found.id == source.id) {
                source.calendars.clone_from(&found.calendars);
            }
        }
        Ok(saved.clone())
    })
    .ok()
}

fn remember_status_into(
    synced: &mut BTreeMap<String, i64>,
    health: &mut BTreeMap<String, HealthTracker>,
    snapshot: &CalendarSnapshot,
    sources: &[CalendarSource],
    at: i64,
    skipped: &HashSet<String>,
) {
    synced.retain(|id, _| sources.iter().any(|source| &source.id == id));
    health.retain(|id, _| sources.iter().any(|source| &source.id == id));
    for source in sources {
        if skipped.contains(&source.id) {
            continue;
        }
        let tracker = health.entry(source.id.clone()).or_default();
        if let Some(problem) = snapshot.problems.iter().find(|problem| problem.source_id == source.id) {
            if problem.message.code() != "calendar.syncing" {
                tracker.record_user_error(at, &problem.message);
            }
        } else {
            synced.insert(source.id.clone(), at);
            tracker.record_success(at);
        }
    }
}

#[cfg(test)]
fn remember_into(
    synced: &mut BTreeMap<String, i64>,
    health: &mut BTreeMap<String, HealthTracker>,
    snapshot: &CalendarSnapshot,
    sources: &[CalendarSource],
    at: i64,
) {
    let skipped = HashSet::new();
    remember_status_into(synced, health, snapshot, sources, at, &skipped);
}

fn remember_with_skipped(snapshot: &CalendarSnapshot, sources: &[CalendarSource], at: i64, skipped: &HashSet<String>) {
    {
        let mut synced = lock(&SYNCED);
        let mut health = lock(&HEALTH);
        remember_status_into(&mut synced, &mut health, snapshot, sources, at, skipped);
    }
    {
        let mut attempts = lock(&LAST_ATTEMPT);
        attempts.retain(|id, _| sources.iter().any(|source| &source.id == id));
        for source in sources {
            if !skipped.contains(&source.id) {
                attempts.insert(source.id.clone(), at);
            }
        }
    }
    let mut problems = lock(&LAST_PROBLEM);
    problems.retain(|id, _| sources.iter().any(|source| &source.id == id));
    for source in sources {
        if skipped.contains(&source.id) {
            continue;
        }
        if let Some(problem) = snapshot.problems.iter().find(|problem| problem.source_id == source.id) {
            if problem.message.code() != "calendar.syncing" {
                problems.insert(source.id.clone(), problem.message.clone());
            }
        } else {
            problems.remove(&source.id);
        }
    }
}

#[cfg(test)]
fn remember(snapshot: &CalendarSnapshot, sources: &[CalendarSource], at: i64) {
    let skipped = HashSet::new();
    remember_with_skipped(snapshot, sources, at, &skipped);
}

fn with_sync(mut snapshot: CalendarSnapshot) -> CalendarSnapshot {
    snapshot.synced = lock(&SYNCED).clone();
    snapshot.health = lock(&HEALTH)
        .iter()
        .map(|(id, tracker)| (id.clone(), tracker.snapshot()))
        .collect();
    snapshot.refresh_every_ms = REFRESH_AFTER.as_millis() as i64;
    snapshot
}

fn pending(sources: &[CalendarSource]) -> CalendarSnapshot {
    if let Some(cached) = lock(&CACHE).as_ref() {
        return CalendarSnapshot { source_count: sources.len(), ..cached.snapshot.clone() };
    }
    syncing(sources)
}

fn syncing(sources: &[CalendarSource]) -> CalendarSnapshot {
    let (from, to) = window(Local::now());
    CalendarSnapshot {
        problems: sources
            .iter()
            .map(|source| SourceProblem {
                source_id: source.id.clone(),
                message: UserError::new("calendar.syncing", "Still syncing; this calendar is slow to answer."),
            })
            .collect(),
        from_ms: from.timestamp_millis(),
        to_ms: to.timestamp_millis(),
        source_count: sources.len(),
        ..CalendarSnapshot::default()
    }
}

async fn secret_of(id: &str, retry: bool) -> Result<Option<String>, UserError> {
    let id = id.to_string();
    tokio::task::spawn_blocking(move || sources::read_secret(&id, retry))
        .await
        .unwrap_or_else(|error| Err(UserError::new("internal", "Something went wrong inside the island.").detail(error)))
}

async fn read_one(source: CalendarSource, retry: bool) -> Result<(Vec<CalendarEvent>, Vec<sources::SubCalendar>), UserError> {
    match secret_of(&source.id, retry).await? {
        Some(secret) => {
            let (from, to) = window_for(&source, Local::now());
            read_source(&source, &secret, from, to).await
        }
        None => Err(UserError::new("calendar.secretMissing", "The saved password or link is missing; remove this calendar and add it again.")),
    }
}

fn same_place(kept: &CalendarSource, source: &CalendarSource) -> bool {
    kept.kind == source.kind && kept.url == source.url && kept.host == source.host && kept.username == source.username
}

fn events_to_show(
    kept: &mut BTreeMap<String, Kept>,
    source: &CalendarSource,
    read: Option<Vec<CalendarEvent>>,
    (from, to): (DateTime<Utc>, DateTime<Utc>),
) -> Vec<CalendarEvent> {
    if let Some(events) = read {
        kept.insert(source.id.clone(), Kept { source: source.clone(), events: events.clone() });
        return events;
    }
    let (from, to) = (from.timestamp_millis(), to.timestamp_millis());
    let in_range = |event: &&CalendarEvent| event.end_ms.max(event.start_ms + 1) > from && event.start_ms < to;
    kept.get(&source.id)
        .filter(|kept| same_place(&kept.source, source))
        .map(|kept| kept.events.iter().filter(in_range).cloned().collect())
        .unwrap_or_default()
}

async fn read_all(sources: &mut [CalendarSource], retry: bool) -> (CalendarSnapshot, bool, HashSet<String>) {
    let now_ms = Utc::now().timestamp_millis();
    let (from, to) = window(Local::now());
    let mut snapshot = CalendarSnapshot {
        fetched_at: now_ms,
        from_ms: from.timestamp_millis(),
        to_ms: to.timestamp_millis(),
        source_count: sources.len(),
        ..CalendarSnapshot::default()
    };
    let mut skipped = HashSet::new();
    let mut tasks = Vec::with_capacity(sources.len());
    for source in sources.iter() {
        let deferred = if !retry && is_holiday_source(source) {
            let failures = lock(&HEALTH).get(&source.id).map(|tracker| tracker.snapshot().consecutive_failures).unwrap_or(0);
            let last_attempt = lock(&LAST_ATTEMPT).get(&source.id).copied();
            if in_holiday_backoff(source, failures, last_attempt, now_ms) {
                lock(&LAST_PROBLEM).get(&source.id).cloned()
            } else {
                None
            }
        } else {
            None
        };
        if let Some(problem) = deferred {
            skipped.insert(source.id.clone());
            tasks.push(Err(problem));
        } else {
            tasks.push(Ok(tokio::spawn(read_one(source.clone(), retry))));
        }
    }
    let mut changed = false;
    lock(&KEPT).retain(|id, _| sources.iter().any(|source| &source.id == id));
    for (source, task) in sources.iter_mut().zip(tasks) {
        let range = window_for(source, Local::now());
        let result = match task {
            Ok(handle) => handle.await.unwrap_or_else(|error| Err(UserError::new("internal", "Something went wrong inside the island.").detail(error))),
            Err(problem) => Err(problem),
        };
        match result {
            Ok((events, calendars)) => {
                if matches!(source.kind, SourceKind::Caldav | SourceKind::MicrosoftGraph) && !calendars.is_empty() && source.calendars != calendars {
                    source.calendars = calendars;
                    changed = true;
                }
                for sub in &source.calendars {
                    if let Some(color) = &sub.color {
                        snapshot.calendar_colors.entry(sub.name.clone()).or_insert_with(|| color.clone());
                    }
                }
                snapshot.events.extend(events_to_show(&mut lock(&KEPT), source, Some(events), range));
            }
            Err(message) => {
                snapshot.events.extend(events_to_show(&mut lock(&KEPT), source, None, range));
                for sub in &source.calendars {
                    if let Some(color) = &sub.color {
                        snapshot.calendar_colors.entry(sub.name.clone()).or_insert_with(|| color.clone());
                    }
                }
                snapshot.problems.push(SourceProblem { source_id: source.id.clone(), message });
            }
        }
    }
    snapshot.events.sort_by(|a, b| (a.start_ms, &a.uid).cmp(&(b.start_ms, &b.uid)));
    snapshot.events.dedup_by(|a, b| a.uid == b.uid && a.start_ms == b.start_ms);
    snapshot.fetched_at = Utc::now().timestamp_millis();
    (snapshot, changed, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(id: &str) -> CalendarSource {
        CalendarSource { id: id.into(), kind: SourceKind::Ics, name: id.into(), url: String::new(), host: "h".into(), username: String::new(), calendars: Vec::new() }
    }

    #[test]
    fn a_slow_first_sync_still_counts_every_calendar() {
        let shown = syncing(&[source("a"), source("b")]);
        assert_eq!(shown.source_count, 2);
        assert!(shown.problems.iter().all(|problem| problem.message.code() == "calendar.syncing"));
        assert!(shown.to_ms > shown.from_ms);
    }

    fn event(uid: &str, start_ms: i64) -> CalendarEvent {
        CalendarEvent {
            uid: uid.into(),
            title: uid.into(),
            start_ms,
            end_ms: start_ms + 1_000,
            all_day: false,
            location: None,
            meeting_link: None,
            calendar: String::new(),
            declined: false,
            free: false,
        }
    }

    #[test]
    fn a_calendar_that_cannot_be_read_keeps_the_meetings_it_had() {
        let at = |ms: i64| DateTime::<Utc>::from_timestamp_millis(ms).unwrap();
        let range = (at(10_000), at(90_000));
        let mut kept = BTreeMap::new();
        let read = vec![event("gone", 1_000), event("next", 50_000)];
        assert_eq!(events_to_show(&mut kept, &source("a"), Some(read.clone()), range), read);
        assert_eq!(events_to_show(&mut kept, &source("a"), None, range), [event("next", 50_000)]);
        assert_eq!(events_to_show(&mut kept, &source("b"), None, range), []);
        let moved = CalendarSource { host: "elsewhere".into(), ..source("a") };
        assert_eq!(events_to_show(&mut kept, &moved, None, range), []);
        assert_eq!(events_to_show(&mut kept, &source("a"), Some(Vec::new()), range), []);
        assert_eq!(events_to_show(&mut kept, &source("a"), None, range), []);
    }

    #[test]
    fn a_read_is_too_old_after_fifteen_minutes_on_the_wall_clock_or_when_the_clock_went_back() {
        let every = REFRESH_AFTER.as_millis() as i64;
        assert!(!refresh_due(1_000, 1_000));
        assert!(!refresh_due(1_000, 999 + every));
        assert!(refresh_due(1_000, 1_000 + every));
        assert!(refresh_due(1_000, 1_000 + 8 * 3_600_000));
        assert!(refresh_due(5 * 3_600_000, 1_000));
    }

    #[test]
    fn a_round_that_never_ends_lets_the_caller_go() {
        let round = Round { started: Instant::now(), done: Mutex::new(None), ready: Condvar::new() };
        assert!(wait(&round, Duration::from_millis(10)).is_none());
        *lock(&round.done) = Some(CalendarSnapshot { source_count: 1, ..CalendarSnapshot::default() });
        assert_eq!(wait(&round, Duration::from_millis(10)).map(|snapshot| snapshot.source_count), Some(1));
    }

    #[test]
    fn only_calendars_read_without_a_problem_get_a_new_sync_time() {
        let snapshot = CalendarSnapshot {
            problems: vec![SourceProblem { source_id: "sync-b".into(), message: UserError::new("calendar.unreachable", "x") }],
            ..CalendarSnapshot::default()
        };
        remember(&snapshot, &[source("sync-a"), source("sync-b")], 7);
        let synced = lock(&SYNCED).clone();
        assert_eq!((synced.get("sync-a"), synced.get("sync-b")), (Some(&7), None));
    }

    #[test]
    fn health_tracker_records_consecutive_failures_and_resets_on_recovery() {
        let cal = source("health-cal");
        let mut synced = BTreeMap::new();
        let mut health = BTreeMap::new();
        let ok = CalendarSnapshot::default();
        remember_into(&mut synced, &mut health, &ok, std::slice::from_ref(&cal), 100);
        let h0 = health.get("health-cal").unwrap().snapshot();
        assert_eq!(h0.status, crate::integration_health::IntegrationHealthStatus::Ok);
        assert_eq!(h0.last_success_at, Some(100));
        assert_eq!(h0.consecutive_failures, 0);

        let fail1 = CalendarSnapshot {
            problems: vec![SourceProblem { source_id: "health-cal".into(), message: UserError::new("calendar.rateLimited", "429") }],
            ..CalendarSnapshot::default()
        };
        remember_into(&mut synced, &mut health, &fail1, std::slice::from_ref(&cal), 200);
        remember_into(&mut synced, &mut health, &fail1, std::slice::from_ref(&cal), 300);
        let h1 = health.get("health-cal").unwrap().snapshot();
        assert_eq!(h1.status, crate::integration_health::IntegrationHealthStatus::RateLimited);
        assert_eq!(h1.last_success_at, Some(100));
        assert_eq!(h1.first_failure_at, Some(200));
        assert_eq!(h1.consecutive_failures, 2);
        assert_eq!(h1.error_code.as_deref(), Some("calendar.rateLimited"));

        let slow = CalendarSnapshot {
            problems: vec![SourceProblem { source_id: "health-cal".into(), message: UserError::new("calendar.syncing", "slow") }],
            ..CalendarSnapshot::default()
        };
        remember_into(&mut synced, &mut health, &slow, std::slice::from_ref(&cal), 350);
        assert_eq!(health.get("health-cal").unwrap().snapshot().consecutive_failures, 2);

        let recovered = CalendarSnapshot::default();
        remember_into(&mut synced, &mut health, &recovered, std::slice::from_ref(&cal), 500);
        let h2 = health.get("health-cal").unwrap().snapshot();
        assert_eq!(h2.status, crate::integration_health::IntegrationHealthStatus::Ok);
        assert_eq!(h2.last_success_at, Some(500));
        assert_eq!(h2.consecutive_failures, 0);
        assert_eq!(h2.first_failure_at, None);
    }
}
