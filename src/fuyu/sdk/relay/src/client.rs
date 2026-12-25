use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::endpoint::Endpoint;
use crate::frame;
use crate::message::{ReplyHead, Request};
use crate::os::{self, Connect, Stream};

const PAUSE: Duration = Duration::from_millis(200);
const LOOK: Duration = Duration::from_millis(20);
const REPORT_WITHIN: Duration = Duration::from_secs(5);
const STEADY: Duration = Duration::from_secs(1);

/// How a request ended for the relay.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Answer(Vec<u8>),
    HandBack,
    /// No app is listening.
    NotListening,
    /// Something that is not the app listens in its place; nothing was sent to it.
    Stranger,
}

/// The relay's side: how long it waits in all, and how long it tries to reconnect.
#[derive(Debug, Clone)]
pub struct Client {
    pub endpoint: Endpoint,
    pub wait: Duration,
    pub reconnect: Duration,
}

enum Round {
    Reply(Option<Vec<u8>>),
    Broken,
    Late,
}

impl Client {
    pub fn new(endpoint: Endpoint) -> Self {
        Self { endpoint, wait: Duration::from_secs(140), reconnect: Duration::from_secs(10) }
    }

    /// Sends the request and, when it waits, returns what the user chose.
    pub fn send(&self, request: &Request) -> Outcome {
        let deadline = Instant::now() + if request.wait { self.wait } else { REPORT_WITHIN };
        let mut retry_until: Option<Instant> = None;
        loop {
            match os::connect(&self.endpoint) {
                Connect::Open(mut stream) => {
                    let opened = Instant::now();
                    match round(&mut stream, request, deadline) {
                        Round::Reply(answer) => {
                            stream.acknowledge();
                            return answer.map_or(Outcome::HandBack, Outcome::Answer);
                        }
                        Round::Late => return Outcome::HandBack,
                        Round::Broken => {
                            if opened.elapsed() >= STEADY {
                                retry_until = None;
                            }
                            retry_until.get_or_insert_with(|| Instant::now() + self.reconnect);
                        }
                    }
                }
                Connect::Nobody if retry_until.is_none() => return Outcome::NotListening,
                Connect::Stranger if retry_until.is_none() => return Outcome::Stranger,
                Connect::Nobody => {}
                Connect::Stranger => return Outcome::HandBack,
            }
            let now = Instant::now();
            if now >= deadline || retry_until.is_none_or(|until| now >= until) {
                return Outcome::HandBack;
            }
            sleep(PAUSE);
        }
    }
}

fn round(stream: &mut Stream, request: &Request, deadline: Instant) -> Round {
    if frame::write_request(stream, request).is_err() {
        return Round::Broken;
    }
    loop {
        match stream.ready() {
            Ok(true) => break,
            Ok(false) if Instant::now() >= deadline => return Round::Late,
            Ok(false) => sleep(LOOK),
            Err(_) => return Round::Broken,
        }
    }
    let Ok((head, body)) = stream.within(deadline.saturating_duration_since(Instant::now()).max(REPORT_WITHIN), frame::read) else {
        return Round::Broken;
    };
    match serde_json::from_slice::<ReplyHead>(&head) {
        Ok(head) if head.id == request.id => Round::Reply(head.answered.then_some(body)),
        _ => Round::Broken,
    }
}
