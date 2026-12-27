use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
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
pub struct Desk(Arc<Workers>);

#[derive(Debug)]
struct Workers {
    service: Arc<Service>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

#[derive(Debug)]
struct Service {
    pending: Mutex<Pending>,
    closing: AtomicBool,
    stopped: Arc<AtomicBool>,
    arrived: Condvar,
    held: AtomicUsize,
}

impl Workers {
    fn shutdown(&self) {
        let mut threads = self.threads.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let _pending = self.service.lock();
            self.service.stopped.store(true, Ordering::Release);
            self.service.arrived.notify_all();
        }
        for handle in threads.drain(..) {
            handle.thread().unpark();
            join(handle);
        }
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn join(handle: JoinHandle<()>) {
    #[cfg(windows)]
    while !handle.is_finished() {
        os::interrupt(&handle);
        thread::sleep(Duration::from_millis(5));
    }
    let _ = handle.join();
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
        let service = Arc::new(Service {
            pending: Mutex::new(Pending::new(Some(&endpoint.home), patience)),
            closing: AtomicBool::default(),
            stopped: Arc::default(),
            arrived: Condvar::new(),
            held: AtomicUsize::default(),
        });
        #[cfg(target_os = "macos")]
        listener.stop_with(Arc::clone(&service.stopped))?;
        let desk = Desk(Arc::new(Workers { service: Arc::clone(&service), threads: Mutex::default() }));
        let (events, received) = channel();
        let accepting = Arc::clone(&service);
        let accept_events = events.clone();
        let accept = thread::Builder::new().name("relay-accept".to_owned()).spawn(move || {
            let mut handlers = Vec::<JoinHandle<()>>::new();
            while !accepting.stopped() {
                let Ok(stream) = listener.accept() else {
                    if !accepting.stopped() {
                        thread::park_timeout(LOOK);
                    }
                    continue;
                };
                if accepting.stopped() {
                    break;
                }
                for done in handlers.extract_if(.., |handle| handle.is_finished()) {
                    let _ = done.join();
                }
                let service = Arc::clone(&accepting);
                let events = accept_events.clone();
                let started = thread::Builder::new().name("relay-serve".to_owned())
                    .spawn(move || service.serve(stream, &events));
                if let Ok(handler) = started {
                    handlers.push(handler);
                }
            }
            #[cfg(any(windows, target_os = "macos"))]
            drop(listener);
            for handler in handlers {
                handler.thread().unpark();
                join(handler);
            }
        })?;
        desk.0.threads.lock().unwrap_or_else(PoisonError::into_inner).push(accept);
        let sweep = thread::Builder::new().name("relay-sweep".to_owned()).spawn(move || {
            while service.until_something_waits() {
                thread::park_timeout(LOOK);
                if service.stopped() {
                    break;
                }
                let lapsed = service.lock().lapsed(now_ms());
                for id in lapsed {
                    if events.send(Event::Closed(id)).is_err() {
                        return;
                    }
                }
            }
        })?;
        desk.0.threads.lock().unwrap_or_else(PoisonError::into_inner).push(sweep);
        Ok((desk, received))
    }

    /// 停止接收并回收线程。重启时保留待答记录，退出前可先调用 [`Desk::hand_back_all`]。
    pub fn shutdown(&self) {
        self.0.shutdown();
    }

    /// Answers the card `id`; `shown` is the digest of the content the user saw.
    pub fn decide(&self, id: &str, shown: &str, decision: Decision) -> Result<(), Refusal> {
        let service = &self.0.service;
        let mut pending = service.lock();
        if service.stopped() {
            return Err(Refusal::Away);
        }
        pending.decide(id, shown, decision, now_ms())
    }

    /// Call when the user quits: every waiting request goes back to its terminal at once,
    /// and later ones are not taken. Returns when they were told, or after `within`.
    ///
    /// Do not call it before a restart: the relays reconnect and their cards come back.
    pub fn hand_back_all(&self, within: Duration) {
        let service = &self.0.service;
        let mut told = {
            let mut pending = service.lock();
            if service.stopped() {
                return;
            }
            service.closing.store(true, Ordering::SeqCst);
            pending.hand_back_all()
        };
        service.arrived.notify_all();
        let until = Instant::now() + within;
        while !told.is_empty() && Instant::now() < until {
            thread::sleep(LOOK / 4);
            let pending = service.lock();
            told.retain(|id| pending.unsent(id));
        }
    }
}

impl Service {
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn until_something_waits(&self) -> bool {
        let mut pending = self.lock();
        while !self.stopped() && !pending.waiting() {
            pending = self.arrived.wait(pending).unwrap_or_else(PoisonError::into_inner);
        }
        !self.stopped()
    }

    fn serve(&self, mut stream: Stream, events: &Sender<Event>) {
        #[cfg(any(windows, target_os = "macos"))]
        stream.stop_with(Arc::clone(&self.stopped));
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
        let arrival = {
            let mut pending = self.lock();
            if self.stopped() || self.closing.load(Ordering::SeqCst) {
                Arrival::Refused
            } else {
                pending.arrive(&request, reading, now_ms())
            }
        };
        let connection = match arrival {
            Arrival::New(card, connection) => {
                self.arrived.notify_all();
                if events.send(Event::Card(card)).is_err() {
                    return;
                }
                connection
            }
            Arrival::Again(connection) => connection,
            Arrival::Answered(answer) => return self.hand_over(&mut stream, &id, answer),
            Arrival::Refused => {
                reply(&mut stream, &id, None).ok();
                stream.wait_for_ack(ACK);
                return;
            }
        };
        while !self.stopped() {
            let answer = self.lock().answer(&id);
            if let Some(answer) = answer {
                return self.hand_over(&mut stream, &id, answer);
            }
            if stream.closed() {
                self.lock().away(&id, connection, now_ms());
                return;
            }
            thread::park_timeout(LOOK);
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
