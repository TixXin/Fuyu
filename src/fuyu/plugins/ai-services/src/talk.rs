use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use fuyu_contracts_ai::ai::Piece;
use fuyu_contracts_ai::codes;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out, Parts, decode};
use fuyu_system_base::blob::Blob;
use fuyu_system_base::timer::{Timer, Wait as Sleep};
use fuyu_system_machine::secrets::Secrets;
use fuyu_system_net::net::{Chunk, Net, Receive, Request, SecretHeader};

use crate::address::Address;
use crate::answer::{Answer, Step, whole};
use crate::choices::{Choices, Pick};
use crate::conversation::{Turn, body, weigh};
use crate::keys;
use crate::providers::Provider;
use crate::refusal::refused;
use crate::trouble::Trouble;

const CONNECT_MS: u32 = 10_000;
const REASON_MS: u64 = 5_000;
const MAX_REASON: usize = 64 * 1024;
const MAX_BODY: usize = 8 * 1024 * 1024;

#[derive(Clone)]
pub struct Host {
    pub net: Arc<dyn Net>,
    pub secrets: Arc<dyn Secrets>,
    pub blobs: Arc<dyn Blob>,
    pub timer: Arc<dyn Timer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Whole,
    Conversation,
}

pub struct Target {
    pub address: Address,
    pub model: String,
    pub effort: Option<&'static str>,
    key: Option<SecretHeader>,
}

pub async fn target(host: &Host, provider: &Provider, choices: &Choices, pick: &Pick) -> Result<Target, Trouble> {
    let address = provider.address(&choices.custom_base_url).map_err(Trouble::new)?;
    let model = provider.model(pick.model.as_deref()).map_err(Trouble::new)?;
    let key = keys::for_address(&*host.secrets, provider, &address).await?;
    Ok(Target { address, model, effort: pick.effort.sent(), key })
}

struct Heard {
    out: Option<Out<Piece>>,
    status: Option<u16>,
    streamed: bool,
    body: String,
    answer: Answer,
    trouble: Option<Trouble>,
    enough: bool,
}

impl Heard {
    fn new(out: Option<Out<Piece>>) -> Self {
        Self {
            out,
            status: None,
            streamed: false,
            body: String::new(),
            answer: Answer::default(),
            trouble: None,
            enough: false,
        }
    }

    fn welcome(&self) -> bool {
        self.status.is_some_and(|status| (200..300).contains(&status))
    }

    fn take(&mut self, chunk: Chunk) {
        if self.enough {
            return;
        }
        match chunk {
            Chunk::Head { status, headers, .. } => {
                self.status = Some(status);
                let kind = headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("content-type"));
                let streamed = kind.is_some_and(|(_, value)| value.trim_start().to_ascii_lowercase().starts_with("text/event-stream"));
                self.streamed = streamed && self.out.is_some() && self.welcome();
            }
            Chunk::Line { line, .. } if self.streamed => self.line(&line),
            Chunk::Line { line, .. } => self.keep(&line, "\n"),
            Chunk::Text { text, .. } => self.keep(&text, ""),
            Chunk::Bytes { .. } | Chunk::End { .. } => {}
            _ => {},
        }
    }

    fn line(&mut self, line: &str) {
        match self.answer.line(line) {
            Ok(Step::Text(text)) => {
                if let Some(out) = &self.out {
                    let _ = out.send(&Piece::text(text));
                }
            }
            Ok(Step::Nothing) => {}
            Ok(Step::Over) => self.enough = true,
            Err(trouble) => {
                self.trouble = Some(trouble);
                self.enough = true;
            }
        }
    }

    fn keep(&mut self, text: &str, end: &str) {
        self.body.push_str(text);
        self.body.push_str(end);
        self.enough = self.body.len() >= if self.welcome() { MAX_BODY } else { MAX_REASON };
    }

    fn body(&self, sent: Result<(), Failure>) -> Result<&str, Trouble> {
        match (self.status, sent) {
            (Some(status), _) if !self.welcome() => Err(refused(status, &self.body)),
            (Some(_), Ok(())) if self.enough && !self.streamed => Err(Trouble::new(codes::UNREADABLE)),
            (Some(_), Ok(())) => Ok(&self.body),
            (None, Ok(())) => Err(Trouble::new(codes::INTERRUPTED)),
            (_, Err(failure)) => Err(unsent(&failure, self.status.is_some())),
        }
    }

    fn finish(&mut self, sent: Result<(), Failure>) -> Result<(), Trouble> {
        if let Some(trouble) = self.trouble.take() {
            return Err(trouble);
        }
        if self.streamed && self.answer.is_complete() {
            return self.answer.finish().map(drop);
        }
        let text = self.body(sent)?;
        if self.streamed {
            return self.answer.finish().map(drop);
        }
        let text = whole(text)?;
        if let Some(out) = &self.out {
            let _ = out.send(&Piece::text(text));
        }
        Ok(())
    }
}

fn unsent(failure: &Failure, answered: bool) -> Trouble {
    Trouble::new(match failure.code.as_str() {
        "timeout" => codes::NET_TIMEOUT,
        "failed" => codes::INTERRUPTED,
        Failure::NOT_FOUND => codes::NO_KEY,
        _ if answered => codes::INTERRUPTED,
        _ => codes::UNREACHABLE,
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn send(host: &Host, request: Request, heard: &Arc<Mutex<Heard>>) -> Result<(), Failure> {
    let into = Arc::clone(heard);
    let out = Out::new(Parts::new(Arc::new(move |part: Vec<u8>| {
        if let Ok(chunk) = decode::<Chunk>(&part) {
            lock(&into).take(chunk);
        }
    })));
    let mut call = host.net.request(Caller::default(), request, out);
    let mut patience: Option<BoxFuture<'_, Result<(), Failure>>> = None;
    poll_fn(|context| {
        if let Poll::Ready(result) = call.as_mut().poll(context) {
            return Poll::Ready(result);
        }
        let (enough, refused) = {
            let heard = lock(heard);
            (heard.enough, heard.status.is_some() && !heard.welcome())
        };
        if enough {
            return Poll::Ready(Ok(()));
        }
        if refused {
            let wait = patience.get_or_insert_with(|| host.timer.wait(Caller::default(), Sleep::new(REASON_MS)));
            if wait.as_mut().poll(context).is_ready() {
                return Poll::Ready(Ok(()));
            }
        }
        Poll::Pending
    })
    .await
}

fn question(target: &Target, turns: &[Turn], wait: Wait, streams: bool) -> Request {
    let total = match wait {
        Wait::Whole => 120_000,
        Wait::Conversation => 300_000,
    };
    let silence = if target.address.local { 120_000 } else { 30_000 };
    Request::new(target.address.completions())
        .with_method("POST".to_owned())
        .with_headers(vec![("content-type".to_owned(), "application/json".to_owned())])
        .with_secret_headers(target.key.iter().cloned().collect())
        .with_body(body(&target.model, target.effort, streams, turns))
        .with_receive(if streams { Receive::Lines } else { Receive::Text })
        .with_connect_timeout_ms(CONNECT_MS)
        .with_idle_timeout_ms(if streams { silence } else { total })
        .with_total_timeout_ms(total)
}

pub async fn stream(host: &Host, target: &Target, turns: &[Turn], wait: Wait, out: Out<Piece>) -> Result<(), Trouble> {
    weigh(&*host.blobs, turns).await?;
    let heard = Arc::new(Mutex::new(Heard::new(Some(out))));
    let sent = send(host, question(target, turns, wait, true), &heard).await;
    let finished = lock(&heard).finish(sent);
    match finished {
        Err(trouble) => Err(keys::clean(&*host.secrets, target.key.as_ref(), trouble).await),
        Ok(()) => Ok(()),
    }
}

pub async fn once(host: &Host, target: &Target, turns: &[Turn]) -> Result<String, Trouble> {
    let request = question(target, turns, Wait::Whole, false);
    match fetch(host, request).await.and_then(|body| whole(&body)) {
        Err(trouble) => Err(keys::clean(&*host.secrets, target.key.as_ref(), trouble).await),
        answered => answered,
    }
}

pub async fn get(host: &Host, url: String, key: Option<&SecretHeader>, connect_ms: u32, total_ms: u32) -> Result<String, Trouble> {
    let request = Request::new(url)
        .with_method("GET".to_owned())
        .with_secret_headers(key.into_iter().cloned().collect())
        .with_connect_timeout_ms(connect_ms)
        .with_idle_timeout_ms(total_ms)
        .with_total_timeout_ms(total_ms);
    fetch(host, request).await
}

async fn fetch(host: &Host, request: Request) -> Result<String, Trouble> {
    let heard = Arc::new(Mutex::new(Heard::new(None)));
    let sent = send(host, request, &heard).await;
    let heard = lock(&heard);
    heard.body(sent).map(str::to_owned)
}
