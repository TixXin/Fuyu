use std::{
    cmp::Reverse,
    collections::{HashMap, VecDeque},
    future::{poll_fn, Future},
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::Poll,
    time::Duration,
};

use tokio::time::{sleep_until, Instant};

use super::config::{MirrorMode, Source, DIRECT};
use super::{current_settings, Failure, FailureKind};

pub const SILENT: Duration = Duration::from_secs(2);
pub const MAX_RACING: usize = 3;
pub const CLAIM_BYTES: usize = 64 * 1024;
pub const WATCH: Duration = Duration::from_secs(15);
pub const SLOW_BYTES: u64 = 100 * 1024;
pub const PATIENT: Duration = Duration::from_secs(6);
pub const PAUSED: Duration = Duration::from_secs(5);

struct Board {
    last_move: Instant,
    holder: Option<usize>,
    missing: Vec<usize>,
    begun: HashMap<usize, (Instant, u64)>,
    watched: (Instant, u64),
    stays: bool,
}

fn per_second(bytes: u64, elapsed: Duration) -> u64 {
    bytes.saturating_mul(1000) / u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX).max(1)
}

#[derive(Clone)]
pub struct Lane {
    id: usize,
    board: Arc<Mutex<Board>>,
}

impl Lane {
    pub fn solo() -> Self {
        Self { id: 0, board: new_board() }
    }

    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn moved(&self) {
        let now = Instant::now();
        let mut board = self.board();
        board.begun.entry(self.id).or_insert((now, 0));
        board.last_move = now;
    }

    pub fn received(&self, bytes: usize) {
        let now = Instant::now();
        let mut board = self.board();
        if board.holder == Some(self.id) {
            board.watched.1 += bytes as u64;
            board.last_move = now;
            return;
        }
        let (since, total) = board.begun.entry(self.id).or_insert((now, 0));
        *total += bytes as u64;
        let waited = now - *since;
        if waited < SILENT || per_second(*total, waited) >= SLOW_BYTES {
            board.last_move = now;
        }
    }

    pub fn stay(&self) {
        self.board().stays = true;
    }

    pub fn missing(&self) {
        self.board().missing.push(self.id);
    }

    pub async fn claim(&self) {
        let granted = {
            let mut board = self.board();
            if board.holder.is_none() {
                board.holder = Some(self.id);
                board.watched = (Instant::now(), 0);
            }
            board.holder == Some(self.id)
        };
        if !granted {
            std::future::pending::<()>().await;
        }
    }
}

fn new_board() -> Arc<Mutex<Board>> {
    let now = Instant::now();
    Arc::new(Mutex::new(Board { last_move: now, holder: None, missing: Vec::new(), begun: HashMap::new(), watched: (now, 0), stays: false }))
}

struct Entry {
    source: Source,
    index: usize,
    again: bool,
}

struct Line {
    queue: VecDeque<Entry>,
    slow: Vec<(u64, Entry)>,
    settled: bool,
}

impl Line {
    fn next(&mut self, bring_back_slow: bool) -> Option<Entry> {
        if bring_back_slow && self.queue.is_empty() && !self.slow.is_empty() {
            self.settled = true;
            self.slow.sort_by_key(|(speed, _)| Reverse(*speed));
            self.queue.extend(self.slow.drain(..).map(|(_, entry)| Entry { again: false, ..entry }));
        }
        self.queue.pop_front()
    }

    fn direct_first(&mut self) {
        if let Some(entry) = self.queue.iter().position(|entry| entry.source.name == DIRECT).and_then(|at| self.queue.remove(at)) {
            self.queue.push_front(entry);
        }
    }
}

struct Running<Fut> {
    entry: Entry,
    lane: Lane,
    work: Pin<Box<Fut>>,
}

enum Event<R> {
    Ended(usize, R),
    Claimed(usize),
    Watched(usize),
    Silent,
}

pub fn hedging() -> bool {
    let settings = current_settings();
    settings.enabled && settings.mode == MirrorMode::Auto
}

pub async fn race<T, E, F, Fut>(
    sources: Vec<Source>,
    hedge: bool,
    fatal: impl Fn(&E) -> bool,
    attempt: F,
) -> Result<(T, &'static str), Vec<(&'static str, E)>>
where
    F: Fn(Source, Lane) -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let queue = sources.into_iter().enumerate().map(|(index, source)| Entry { source, index, again: false }).collect();
    let mut line = Line { queue, slow: Vec::new(), settled: false };
    let board = new_board();
    let mut running: Vec<Running<Fut>> = Vec::new();
    let mut failures: Vec<(usize, &'static str, E)> = Vec::new();
    let mut held: Option<(T, &'static str)> = None;
    let mut launched = 0;
    let mut launch = |line: &mut Line, running: &mut Vec<Running<Fut>>, waited: bool| {
        if running.len() >= MAX_RACING {
            return;
        }
        let Some(entry) = line.next(waited || running.is_empty()) else { return };
        let lane = Lane { id: launched, board: board.clone() };
        launched += 1;
        lane.board().last_move = Instant::now();
        let work = Box::pin(attempt(entry.source.clone(), lane.clone()));
        running.push(Running { entry, lane, work });
    };
    let lock = || board.lock().unwrap_or_else(PoisonError::into_inner);
    let mut silence = Box::pin(sleep_until(Instant::now() + SILENT));
    let mut watch = Box::pin(sleep_until(Instant::now() + WATCH));

    launch(&mut line, &mut running, false);
    while !running.is_empty() {
        let event = poll_fn(|cx| {
            for (at, one) in running.iter_mut().enumerate() {
                if let Poll::Ready(result) = one.work.as_mut().poll(cx) {
                    return Poll::Ready(Event::Ended(at, result));
                }
            }
            let (holder, last_move, watched_from, stays) = {
                let board = lock();
                (board.holder, board.last_move, board.watched.0, board.stays)
            };
            if let Some(holder) = holder {
                return match running.iter().position(|one| one.lane.id == holder) {
                    Some(at) if running.len() > 1 => Poll::Ready(Event::Claimed(at)),
                    Some(at) if hedge && !line.settled && !stays => {
                        watch.as_mut().reset(watched_from + WATCH);
                        watch.as_mut().poll(cx).map(|()| Event::Watched(at))
                    }
                    _ => Poll::Pending,
                };
            }
            if !hedge || (line.queue.is_empty() && line.slow.is_empty()) {
                return Poll::Pending;
            }
            let patience = if line.slow.is_empty() || line.settled { SILENT } else { PATIENT };
            silence.as_mut().reset(last_move + patience);
            silence.as_mut().poll(cx).map(|()| Event::Silent)
        })
        .await;
        match event {
            Event::Silent => {
                lock().last_move = Instant::now();
                launch(&mut line, &mut running, true);
            }
            Event::Watched(at) => {
                let now = Instant::now();
                let ((since, bytes), last_move) = {
                    let mut board = lock();
                    (std::mem::replace(&mut board.watched, (now, 0)), board.last_move)
                };
                let speed = per_second(bytes, last_move.saturating_duration_since(since));
                if speed >= SLOW_BYTES || now - last_move >= PAUSED {
                    continue;
                }
                if line.queue.is_empty() {
                    line.settled = true;
                    if line.slow.iter().all(|(other, _)| *other <= speed) {
                        continue;
                    }
                }
                line.slow.push((speed, running.swap_remove(at).entry));
                lock().holder = None;
                line.direct_first();
                launch(&mut line, &mut running, false);
            }
            Event::Claimed(at) => {
                let holder = running.swap_remove(at);
                let mut others: Vec<Entry> = running.drain(..).map(|one| one.entry).filter(|entry| !entry.again || entry.source.name == DIRECT).collect();
                others.sort_by_key(|entry| entry.index);
                line.queue.extend(others.into_iter().map(|entry| Entry { again: true, ..entry }));
                running.push(holder);
            }
            Event::Ended(at, result) => {
                let ended = running.swap_remove(at);
                let name = ended.entry.source.name;
                let direct_running = running.iter().any(|one| one.entry.source.name == DIRECT);
                match result {
                    Ok(value) => {
                        let missing = lock().missing.contains(&ended.lane.id);
                        if !(missing && name != DIRECT && direct_running) {
                            return Ok((value, name));
                        }
                        held.get_or_insert((value, name));
                    }
                    Err(error) => {
                        let stop = fatal(&error);
                        failures.push((ended.entry.index, name, error));
                        if stop {
                            break;
                        }
                        let mut board = lock();
                        if board.holder == Some(ended.lane.id) {
                            board.holder = None;
                        }
                        drop(board);
                        if name == DIRECT {
                            if let Some(found) = held.take() {
                                return Ok(found);
                            }
                        }
                    }
                }
                if lock().holder.is_none() {
                    launch(&mut line, &mut running, false);
                }
            }
        }
    }
    failures.sort_by_key(|(index, ..)| *index);
    Err(failures.into_iter().map(|(_, name, error)| (name, error)).collect())
}

pub struct Head {
    pub chunks: Vec<Vec<u8>>,
    pub whole: bool,
}

pub async fn claim_body(response: &mut reqwest::Response, lane: &Lane) -> Result<Head, reqwest::Error> {
    let mut chunks = Vec::new();
    let mut length = 0;
    while length <= CLAIM_BYTES {
        let Some(chunk) = response.chunk().await? else {
            return Ok(Head { chunks, whole: true });
        };
        lane.received(chunk.len());
        length += chunk.len();
        chunks.push(chunk.to_vec());
    }
    lane.claim().await;
    Ok(Head { chunks, whole: false })
}

pub async fn fetch_alone(client: &reqwest::Client, url: &str, limit: u64, lane: &Lane) -> Result<Vec<u8>, Failure> {
    let too_large = || Failure::new(FailureKind::TooLarge, format!("larger than {limit} bytes"));
    let failed = |error: reqwest::Error| Failure::from_reqwest(&error);
    lane.stay();
    let mut response = client.get(url).send().await.map_err(failed)?;
    lane.moved();
    if !response.status().is_success() {
        return Err(Failure::new(FailureKind::Status, format!("answered {}", response.status())));
    }
    if response.content_length().is_some_and(|length| length > limit) {
        return Err(too_large());
    }
    let mut bytes = claim_body(&mut response, lane).await.map_err(failed)?.chunks.concat();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        lane.received(chunk.len());
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > limit {
            return Err(too_large());
        }
    }
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "race_tests.rs"]
mod tests;
