use std::{
    collections::VecDeque,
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

struct Board {
    last_move: Instant,
    holder: Option<usize>,
    missing: Vec<usize>,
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
        self.board().last_move = Instant::now();
    }

    pub fn missing(&self) {
        self.board().missing.push(self.id);
    }

    pub async fn claim(&self) {
        let granted = *self.board().holder.get_or_insert(self.id) == self.id;
        if !granted {
            std::future::pending::<()>().await;
        }
    }
}

fn new_board() -> Arc<Mutex<Board>> {
    Arc::new(Mutex::new(Board { last_move: Instant::now(), holder: None, missing: Vec::new() }))
}

struct Entry {
    source: Source,
    index: usize,
    again: bool,
}

struct Running<Fut> {
    entry: Entry,
    lane: Lane,
    work: Pin<Box<Fut>>,
}

enum Event<R> {
    Ended(usize, R),
    Claimed(usize),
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
    let mut queue: VecDeque<Entry> =
        sources.into_iter().enumerate().map(|(index, source)| Entry { source, index, again: false }).collect();
    let board = new_board();
    let mut running: Vec<Running<Fut>> = Vec::new();
    let mut failures: Vec<(usize, &'static str, E)> = Vec::new();
    let mut held: Option<(T, &'static str)> = None;
    let mut launched = 0;
    let mut launch = |queue: &mut VecDeque<Entry>, running: &mut Vec<Running<Fut>>| {
        if running.len() >= MAX_RACING {
            return;
        }
        let Some(entry) = queue.pop_front() else { return };
        let lane = Lane { id: launched, board: board.clone() };
        launched += 1;
        lane.moved();
        let work = Box::pin(attempt(entry.source.clone(), lane.clone()));
        running.push(Running { entry, lane, work });
    };
    let lock = || board.lock().unwrap_or_else(PoisonError::into_inner);
    let mut silence = Box::pin(sleep_until(Instant::now() + SILENT));

    launch(&mut queue, &mut running);
    while !running.is_empty() {
        let event = poll_fn(|cx| {
            for (at, one) in running.iter_mut().enumerate() {
                if let Poll::Ready(result) = one.work.as_mut().poll(cx) {
                    return Poll::Ready(Event::Ended(at, result));
                }
            }
            let (holder, last_move) = {
                let board = lock();
                (board.holder, board.last_move)
            };
            if let Some(holder) = holder {
                return match running.iter().position(|one| one.lane.id == holder) {
                    Some(at) if running.len() > 1 => Poll::Ready(Event::Claimed(at)),
                    _ => Poll::Pending,
                };
            }
            if !hedge || queue.is_empty() {
                return Poll::Pending;
            }
            silence.as_mut().reset(last_move + SILENT);
            silence.as_mut().poll(cx).map(|()| Event::Silent)
        })
        .await;
        match event {
            Event::Silent => {
                lock().last_move = Instant::now();
                launch(&mut queue, &mut running);
            }
            Event::Claimed(at) => {
                let holder = running.swap_remove(at);
                let mut others: Vec<Entry> = running.drain(..).map(|one| one.entry).filter(|entry| !entry.again || entry.source.name == DIRECT).collect();
                others.sort_by_key(|entry| entry.index);
                queue.extend(others.into_iter().map(|entry| Entry { again: true, ..entry }));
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
                    launch(&mut queue, &mut running);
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
        lane.moved();
        length += chunk.len();
        chunks.push(chunk.to_vec());
    }
    lane.claim().await;
    Ok(Head { chunks, whole: false })
}

pub async fn fetch_alone(client: &reqwest::Client, url: &str, limit: u64, lane: &Lane) -> Result<Vec<u8>, Failure> {
    let too_large = || Failure::new(FailureKind::TooLarge, format!("larger than {limit} bytes"));
    let failed = |error: reqwest::Error| Failure::from_reqwest(&error);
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
