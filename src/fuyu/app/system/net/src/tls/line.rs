use std::{
    io::{self, ErrorKind},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use fuyu_system_base::Failure;
use fuyu_system_base::{Bytes, Error};
use fuyu_system_net::tls::{Got, MAX_READ, Read};
use tokio::{
    io::{AsyncReadExt, ReadHalf, WriteHalf},
    sync::{Mutex as Turns, watch},
};
use tokio_rustls::client::TlsStream;

use super::reach::Plain;

const PIECE: usize = 16 * 1024;

pub type Stream = TlsStream<Plain>;

pub struct Incoming {
    half: ReadHalf<Stream>,
    held: Vec<u8>,
    ended: bool,
}

impl Incoming {
    pub async fn more(&mut self) -> Result<(), Failure> {
        if self.ended {
            return Ok(());
        }
        self.held.reserve(PIECE);
        match self.half.read_buf(&mut self.held).await {
            Ok(0) => self.ended = true,
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => self.ended = true,
            Err(error) => return Err(broke(&error)),
        }
        Ok(())
    }

    pub async fn piece(&mut self, most: u64) -> Result<Vec<u8>, Failure> {
        if self.held.is_empty() {
            self.more().await?;
        }
        if self.held.is_empty() {
            return Err(Error::gone("the server closed the connection").into());
        }
        let most = usize::try_from(most).unwrap_or(usize::MAX);
        Ok(self.held.drain(..self.held.len().min(most)).collect())
    }

    pub fn ready(&self, wish: &Read) -> Option<Result<usize, Failure>> {
        let most = match wish.most {
            0 => MAX_READ,
            most => most.min(MAX_READ),
        } as usize;
        let here = self.held.len().min(most);
        if !wish.line {
            return (here > 0 || self.ended).then_some(Ok(here));
        }
        let end = self.held[..here].iter().position(|byte| *byte == b'\n');
        match end {
            Some(end) => Some(Ok(end + 1)),
            None if here == most => Some(Err(Error::failed("the line is too long").into())),
            None => self.ended.then_some(Ok(here)),
        }
    }

    pub fn take(&mut self, length: usize) -> Got {
        let data = self.held.drain(..length).collect();
        Got {
            data: Bytes(data),
            end: self.ended && self.held.is_empty(),
        }
    }
}

pub fn broke(error: &io::Error) -> Failure {
    Error::gone(format!("the connection broke: {error}")).into()
}

pub struct Halves {
    pub incoming: Arc<Turns<Incoming>>,
    pub outgoing: Arc<Turns<WriteHalf<Stream>>>,
}

pub struct Line {
    pub owner: String,
    pub closed: watch::Sender<bool>,
    halves: OnceLock<Halves>,
    reading: AtomicBool,
    used: Mutex<Instant>,
}

impl Line {
    pub fn new(owner: &str) -> Self {
        Self {
            owner: owner.to_owned(),
            closed: watch::Sender::new(false),
            halves: OnceLock::new(),
            reading: AtomicBool::new(false),
            used: Mutex::new(Instant::now()),
        }
    }

    pub fn fill(&self, stream: Stream) {
        let (incoming, outgoing) = tokio::io::split(stream);
        let halves = Halves {
            incoming: Arc::new(Turns::new(Incoming {
                half: incoming,
                held: Vec::new(),
                ended: false,
            })),
            outgoing: Arc::new(Turns::new(outgoing)),
        };
        let _ = self.halves.set(halves);
        self.touch();
    }

    pub fn halves(&self) -> Option<&Halves> {
        self.halves.get()
    }

    pub fn touch(&self) {
        *self.used.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    pub fn unused(&self) -> Duration {
        let idle = self.halves.get().is_some() && !self.reading.load(Ordering::SeqCst);
        let used = *self.used.lock().unwrap_or_else(PoisonError::into_inner);
        if idle { used.elapsed() } else { Duration::ZERO }
    }

    pub fn turn(self: &Arc<Self>) -> Result<Turn, Failure> {
        if self.reading.swap(true, Ordering::SeqCst) {
            return Err(Error::busy("the connection is being read already").into());
        }
        self.touch();
        Ok(Turn(Arc::clone(self)))
    }
}

pub struct Turn(Arc<Line>);

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.touch();
        self.0.reading.store(false, Ordering::SeqCst);
    }
}
