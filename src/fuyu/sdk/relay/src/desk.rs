use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::agents;
use crate::endpoint::Endpoint;
use crate::frame;
use crate::message::{ReplyHead, Request, VERSION};
use crate::os::{self, Stream};
use crate::pending::{Arrival, Card, Pending, Refusal};

const LOOK: Duration = Duration::from_millis(100);
const ACK: Duration = Duration::from_secs(2);
const SEND_WITHIN: Duration = Duration::from_secs(10);
const MOST_WAITING: usize = 64;

/// What the app learns from the relays.
#[derive(Debug)]
pub enum Event {
    /// A new request that waits for an answer.
    Card(Box<Card>),
    /// A report that needs no answer.
    Note(Box<Request>),
    /// The card of this id has no one waiting any more, or ran out of time.
    Closed(String),
}

/// What the user chose.
#[derive(Debug, Clone)]
pub enum Decision {
    Allow,
    /// With the reason the agent is told, or a plain one.
    Deny(Option<String>),
    /// Bytes printed to the agent's hook, for a caller that writes the agent's reply itself.
    Answer(Vec<u8>),
    /// The agent asks the user itself: what someone saw on a card is asked again, even by an
    /// agent that would have run it without asking.
    HandBack,
    /// The hook prints nothing, as if it were not installed: the agent follows its own rules.
    Silent,
}

/// The app's side of `fuyu relay`: it takes requests and binds each answer to one card.
#[derive(Debug, Clone)]
pub struct Desk {
    pending: Arc<Mutex<Pending>>,
    closing: Arc<AtomicBool>,
    arrived: Arc<Condvar>,
    held: Arc<AtomicUsize>,
}

struct Place<'a>(&'a AtomicUsize);

impl<'a> Place<'a> {
    fn take(held: &'a AtomicUsize) -> Option<Self> {
        if held.fetch_add(1, Ordering::SeqCst) < MOST_WAITING {
            return Some(Self(held));
        }
        held.fetch_sub(1, Ordering::SeqCst);
        None
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Desk {
    /// Starts listening for the relays of `endpoint`; fails when another program holds the name.
    pub fn open(endpoint: &Endpoint, patience: Duration) -> io::Result<(Desk, Receiver<Event>)> {
        let mut listener = os::Listener::bind(endpoint)?;
        let pending = Arc::new(Mutex::new(Pending::new(Some(&endpoint.home), patience)));
        let desk = Desk { pending, closing: Arc::default(), arrived: Arc::default(), held: Arc::default() };
        let (events, received) = channel();
        let accepting = desk.clone();
        let accept_events = events.clone();
        thread::Builder::new().name("relay-accept".to_owned()).spawn(move || {
            loop {
                let Ok(stream) = listener.accept() else {
                    thread::sleep(LOOK);
                    continue;
                };
                let desk = accepting.clone();
                let events = accept_events.clone();
                thread::Builder::new().name("relay-serve".to_owned()).spawn(move || desk.serve(stream, &events)).ok();
            }
        })?;
        let sweeping = desk.clone();
        thread::Builder::new().name("relay-sweep".to_owned()).spawn(move || {
            loop {
                sweeping.until_something_waits();
                thread::sleep(LOOK);
                let lapsed = sweeping.lock().lapsed(now_ms());
                for id in lapsed {
                    if events.send(Event::Closed(id)).is_err() {
                        return;
                    }
                }
            }
        })?;
        Ok((desk, received))
    }

    /// Answers the card `id`; `shown` is the digest of the content the user saw.
    pub fn decide(&self, id: &str, shown: &str, decision: Decision) -> Result<(), Refusal> {
        self.lock().decide(id, shown, decision, now_ms())
    }

    /// Call when the user quits: every waiting request goes back to its terminal at once,
    /// and later ones are not taken. Returns when they were told, or after `within`.
    ///
    /// Do not call it before a restart: the relays reconnect and their cards come back.
    pub fn hand_back_all(&self, within: Duration) {
        self.closing.store(true, Ordering::SeqCst);
        let mut told = self.lock().hand_back_all();
        let until = Instant::now() + within;
        while !told.is_empty() && Instant::now() < until {
            thread::sleep(LOOK / 4);
            let pending = self.lock();
            told.retain(|id| pending.unsent(id));
        }
    }

    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn until_something_waits(&self) {
        let mut pending = self.lock();
        while !pending.waiting() {
            pending = self.arrived.wait(pending).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn serve(&self, mut stream: Stream, events: &Sender<Event>) {
        let Ok(request) = stream.within(SEND_WITHIN, frame::read_request) else { return };
        if request.version != VERSION || (request.wait && self.closing.load(Ordering::SeqCst)) {
            reply(&mut stream, &request.id, None).ok();
            return;
        }
        if !request.wait {
            let id = request.id.clone();
            events.send(Event::Note(Box::new(request))).ok();
            reply(&mut stream, &id, None).ok();
            stream.wait_for_ack(ACK);
            return;
        }
        let Some(_place) = Place::take(&self.held) else {
            reply(&mut stream, &request.id, None).ok();
            stream.wait_for_ack(ACK);
            return;
        };
        let id = request.id.clone();
        let reading = agents::read(&request);
        let arrival = self.lock().arrive(&request, reading, now_ms());
        match arrival {
            Arrival::New(card) => {
                self.arrived.notify_all();
                if events.send(Event::Card(card)).is_err() {
                    return;
                }
            }
            Arrival::Again => {}
            Arrival::Answered(answer) => return self.hand_over(&mut stream, &id, answer),
            Arrival::Refused => {
                reply(&mut stream, &id, None).ok();
                stream.wait_for_ack(ACK);
                return;
            }
        }
        loop {
            let answer = self.lock().answer(&id);
            if let Some(answer) = answer {
                return self.hand_over(&mut stream, &id, answer);
            }
            if stream.closed() {
                self.lock().away(&id, now_ms());
                return;
            }
            thread::sleep(LOOK);
        }
    }

    fn hand_over(&self, stream: &mut Stream, id: &str, answer: Option<Vec<u8>>) {
        if reply(stream, id, answer.as_deref()).is_ok() && stream.wait_for_ack(ACK) {
            self.lock().delivered(id);
        }
    }
}

fn reply(out: &mut impl Write, id: &str, answer: Option<&[u8]>) -> io::Result<()> {
    let head = ReplyHead { id: id.to_owned(), answered: answer.is_some() };
    frame::write(out, &serde_json::to_vec(&head)?, answer.unwrap_or_default())
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}
