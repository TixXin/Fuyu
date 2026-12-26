pub mod caldav;
pub mod graph;
mod xml;

use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_planner::calendar::Event;
use fuyu_plugin::api::{Caller, Out, Parts, decode};
use fuyu_system_machine::secrets::Secrets;
use fuyu_system_net::net::{Chunk, Net, Part, Request};

use crate::ics::{Reader, Reading, Window};
use crate::link::host_of;
use crate::model::{CALDAV, GRAPH, ICS, Problem, Source, SubCalendar};

pub const MAX_ICS: u64 = 16 * 1024 * 1024;
pub const MAX_ANSWER: u64 = 8 * 1024 * 1024;
const AGENT: &str = concat!("Fuyu/", env!("CARGO_PKG_VERSION"));

#[derive(Clone)]
pub struct Services {
    pub net: Arc<dyn Net>,
    pub secrets: Arc<dyn Secrets>,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub source: Source,
    pub secret: Option<String>,
    pub window: Window,
    pub offset: i32,
}

impl std::fmt::Debug for Window {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}..{}", self.from, self.to)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Fetched {
    pub events: Vec<Event>,
    pub calendars: Vec<SubCalendar>,
    pub secret: Option<String>,
}

#[derive(Default)]
pub struct Answer {
    pub status: u16,
    pub url: String,
    pub bytes: u64,
}

pub struct Call<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub limit: u64,
    pub timeout_ms: u32,
}

impl<'a> Call<'a> {
    pub fn get(url: &'a str) -> Self {
        Call { method: "GET", url, headers: Vec::new(), body: String::new(), limit: MAX_ANSWER, timeout_ms: 15_000 }
    }
}

pub fn scrub(message: &str, secrets: &[&str]) -> String {
    let mut out = message.to_owned();
    for secret in secrets.iter().filter(|secret| secret.len() > 2) {
        out = out.replace(secret, "***");
    }
    let mut kept = String::with_capacity(out.len());
    for (index, word) in out.split(' ').enumerate() {
        if index > 0 {
            kept.push(' ');
        }
        if word.contains("://") {
            kept.push_str("***");
        } else {
            kept.push_str(word);
        }
    }
    crate::model::clipped(&kept, 200)
}

pub async fn stream(
    net: &Arc<dyn Net>,
    call: Call<'_>,
    secrets: &[&str],
    take: impl Fn(&str) + Send + Sync + 'static,
) -> Result<Answer, Problem> {
    let mut headers = vec![("User-Agent".to_owned(), AGENT.to_owned())];
    headers.extend(call.headers);
    let request = Request {
        method: call.method.to_owned(),
        url: call.url.to_owned(),
        headers,
        body: if call.body.is_empty() { Vec::new() } else { vec![Part::Text { text: call.body }] },
        total_timeout_ms: call.timeout_ms,
        ..Request::default()
    };
    let heard = Arc::new(Mutex::new(Answer::default()));
    let into = Arc::clone(&heard);
    let limit = call.limit;
    let give = move |part: Vec<u8>| {
        let Ok(chunk) = decode::<Chunk>(&part) else { return };
        let mut answer = into.lock().unwrap_or_else(PoisonError::into_inner);
        match chunk {
            Chunk::Head { status, url, .. } => (answer.status, answer.url) = (status, url),
            Chunk::Text { text } => {
                answer.bytes += text.len() as u64;
                if answer.bytes <= limit && answer.status / 100 == 2 {
                    take(&text);
                }
            }
            _ => {}
        }
    };
    net.request(Caller::default(), request, Out::new(Parts::new(Arc::new(give))))
        .await
        .map_err(|failure| Problem::with("calendar.network", scrub(&failure.message, secrets)))?;
    let answer = std::mem::take(&mut *heard.lock().unwrap_or_else(PoisonError::into_inner));
    if answer.bytes > limit {
        return Err(Problem::new("calendar.tooLarge"));
    }
    Ok(answer)
}

pub async fn text(net: &Arc<dyn Net>, call: Call<'_>, secrets: &[&str]) -> Result<(Answer, String), Problem> {
    let body = Arc::new(Mutex::new(String::new()));
    let into = Arc::clone(&body);
    let answer = stream(net, call, secrets, move |part| into.lock().unwrap_or_else(PoisonError::into_inner).push_str(part)).await?;
    let body = std::mem::take(&mut *body.lock().unwrap_or_else(PoisonError::into_inner));
    Ok((answer, body))
}

pub fn refused(status: u16, gone: &str) -> Problem {
    match status {
        401 | 403 | 404 => Problem::new(gone),
        429 => Problem::new("calendar.rateLimited"),
        status => Problem::with("calendar.status", status.to_string()),
    }
}

pub fn ics_url(written: &str) -> Result<String, Problem> {
    let written = written.trim();
    let url = match written.get(..9) {
        Some(scheme) if scheme.eq_ignore_ascii_case("webcal://") => format!("https://{}", &written[9..]),
        _ => written.to_owned(),
    };
    match url.get(..8) {
        Some(scheme) if scheme.eq_ignore_ascii_case("https://") && !host_of(&url).is_empty() && !url.contains(char::is_whitespace) => Ok(url),
        _ if url.contains("://") => Err(Problem::new("calendar.linkScheme")),
        _ => Err(Problem::new("calendar.link")),
    }
}

async fn ics(services: &Services, task: &Task, link: &str) -> Result<Fetched, Problem> {
    let url = ics_url(link)?;
    let reading = Reading { window: task.window, offset: task.offset, accounts: Vec::new() };
    let reader = Arc::new(Mutex::new(Some(Reader::new(reading))));
    let head = Arc::new(Mutex::new(String::new()));
    let (into, seen) = (Arc::clone(&reader), Arc::clone(&head));
    let call = Call { limit: MAX_ICS, timeout_ms: 25_000, ..Call::get(&url) };
    let answer = stream(&services.net, call, &[link, &url], move |part| {
        let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.len() < 16 {
            seen.extend(part.chars().take(16));
        }
        if let Some(reader) = into.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            reader.push(part);
        }
    })
    .await?;
    if answer.status / 100 != 2 {
        return Err(refused(answer.status, "calendar.linkExpired"));
    }
    let taken = reader.lock().unwrap_or_else(PoisonError::into_inner).take();
    let parsed = taken.map(Reader::finish).ok_or_else(|| Problem::new("calendar.notIcs"))?;
    if !parsed.is_calendar {
        let packed = head.lock().unwrap_or_else(PoisonError::into_inner).starts_with('\u{1f}');
        return Err(Problem::new(if packed { "calendar.corrupt" } else { "calendar.notIcs" }));
    }
    let source = &task.source;
    let custom = !source.name.is_empty() && source.name != source.host;
    let name = if custom { source.name.clone() } else { parsed.name.unwrap_or_else(|| source.name.clone()) };
    let mut events = parsed.events;
    events.iter_mut().for_each(|event| event.calendar.clone_from(&name));
    Ok(Fetched { events, calendars: Vec::new(), secret: None })
}

async fn secret_of(services: &Services, task: &Task) -> Result<String, Problem> {
    if let Some(secret) = &task.secret {
        return Ok(secret.clone());
    }
    let get = fuyu_system_machine::secrets::Get { name: task.source.id.clone(), plugin: None };
    services.secrets.get(Caller::default(), get).await.map(|secret| secret.value).map_err(|failure| {
        if failure.code == "not-found" {
            Problem::new("calendar.secretMissing")
        } else {
            Problem::with("calendar.secretUnreadable", scrub(&failure.message, &[]))
        }
    })
}

pub async fn source(services: &Services, task: &Task, secret: &str, now: i64) -> Result<Fetched, Problem> {
    match task.source.kind.as_str() {
        ICS => ics(services, task, secret).await,
        CALDAV => caldav::read(services, task, secret).await,
        GRAPH => graph::read(services, task, secret, now).await,
        other => Err(Problem::with("calendar.kind", other)),
    }
}

pub async fn read(services: Services, task: Task, now: i64) -> (Result<Fetched, Problem>, Option<String>) {
    match secret_of(&services, &task).await {
        Ok(secret) => {
            let fetched = source(&services, &task, &secret, now).await;
            let kept = fetched.as_ref().ok().and_then(|fetched| fetched.secret.clone()).unwrap_or(secret);
            (fetched, Some(kept))
        }
        Err(problem) => (Err(problem), None),
    }
}
