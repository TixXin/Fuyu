use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use futures_util::{SinkExt, StreamExt, stream::SplitSink, stream::SplitStream};
use fuyu_system_base::Bytes;
use fuyu_system_net::links::Happened;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::watch,
    time::{Instant, MissedTickBehavior, interval_at, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Error as Broken, Message, Utf8Bytes,
        error::CapacityError,
        protocol::{CloseFrame, WebSocketConfig, frame::coding::CloseCode},
    },
};

use super::book::{Book, Bye, Ends, Frame, Until, lock};

const SLOW: Duration = Duration::from_secs(30);
const GOODBYE: Duration = Duration::from_secs(1);
const LAST_WORDS: Duration = Duration::from_millis(500);
const LONGEST_REASON: usize = 100;
const MESSAGES: f64 = 200.0;
const BYTES: f64 = 8.0 * 1024.0 * 1024.0;
const STRANGER: f64 = 20.0;

type Sending<S> = SplitSink<WebSocketStream<S>, Message>;
type Coming<S> = SplitStream<WebSocketStream<S>>;

pub fn config(max_bytes: usize) -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(16 * 1024)
        .write_buffer_size(0)
        .max_message_size(Some(max_bytes))
        .max_frame_size(Some(max_bytes))
}

pub struct Manner {
    pub ping: Duration,
    pub says: String,
    pub strange: bool,
}

struct Pace {
    room: f64,
    at: Instant,
}

impl Pace {
    fn new(now: Instant) -> Self {
        Self { room: 2.0, at: now }
    }

    fn take(&mut self, now: Instant, bytes: usize, strange: bool) -> Duration {
        let passed = now.duration_since(self.at).as_secs_f64();
        self.at = now;
        let cost = (1.0 / MESSAGES).max(bytes as f64 / BYTES);
        let cost = if strange { cost * STRANGER } else { cost };
        self.room = (self.room + passed).min(2.0) - cost;
        Duration::from_secs_f64((-self.room).max(0.0))
    }
}

pub struct Talk {
    pub book: Arc<Book>,
    pub owner: String,
    pub manner: Manner,
    pub ends: Ends,
}

#[derive(Default)]
struct Life {
    heard: AtomicBool,
    telling: AtomicBool,
}

enum Over {
    Said(Bye),
    Broken,
}

impl Talk {
    pub async fn run<S>(self, stream: WebSocketStream<S>, first: Happened)
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let Self {
            book,
            owner,
            manner,
            ends,
        } = self;
        let id = ends.id;
        let (mut sending, mut coming) = stream.split();
        let life = Life::default();
        let bye = Arc::clone(&ends.bye);
        let over = {
            let read = async {
                book.tell(&owner, &first).await;
                let strange = || manner.strange && !ends.kept.load(Ordering::SeqCst);
                read(&mut coming, &book, &owner, id, &life, strange).await
            };
            let write = write(&mut sending, ends.out, ends.until, &manner, &life);
            let (mut read, mut write) = (std::pin::pin!(read), std::pin::pin!(write));
            tokio::select! {
                over = &mut read => over,
                over = &mut write => match over {
                    Some(bye) => Over::Said(bye),
                    None if book.is_open(id) => {
                        let left = timeout(LAST_WORDS, &mut read).await;
                        left.unwrap_or(Over::Broken)
                    }
                    None => Over::Said(lock(&bye).clone()),
                },
            }
        };
        book.finished(id);
        if let Over::Said(bye) = over {
            let _ = timeout(GOODBYE, part(&mut sending, &mut coming, &bye)).await;
        }
    }
}

async fn read<S>(
    coming: &mut Coming<S>,
    book: &Book,
    owner: &str,
    id: u64,
    life: &Life,
    strange: impl Fn() -> bool,
) -> Over
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut pace = Pace::new(Instant::now());
    loop {
        let got = coming.next().await;
        life.heard.store(true, Ordering::SeqCst);
        let incoming = match got {
            Some(Ok(Message::Text(text))) => {
                let text = text.to_string();
                (!text.is_empty()).then(|| (text.len(), Happened::message(id, text)))
            }
            Some(Ok(Message::Binary(data))) => {
                let bytes = data.to_vec();
                Some((bytes.len(), Happened::binary(id, Bytes::new(bytes))))
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => None,
            Some(Ok(Message::Close(_))) => {
                let _ = timeout(GOODBYE, coming.next()).await;
                return Over::Broken;
            }
            None => return Over::Broken,
            Some(Err(Broken::Capacity(CapacityError::MessageTooLong { .. }))) => {
                return Over::Said(Bye::new(1009, "message too big"));
            }
            Some(Err(Broken::Utf8(_))) => return Over::Said(Bye::new(1007, "invalid utf-8")),
            Some(Err(Broken::Protocol(_))) => return Over::Said(Bye::new(1002, "protocol error")),
            Some(Err(_)) => return Over::Broken,
        };
        life.telling.store(true, Ordering::SeqCst);
        let size = incoming.as_ref().map_or(0, |(size, _)| *size);
        let wait = pace.take(Instant::now(), size, strange());
        if let Some((_, happened)) = incoming {
            book.tell(owner, &happened).await;
        }
        if !wait.is_zero() {
            sleep(wait).await;
        }
        life.heard.store(true, Ordering::SeqCst);
        life.telling.store(false, Ordering::SeqCst);
    }
}

async fn write<S>(
    sending: &mut Sending<S>,
    mut out: tokio::sync::mpsc::Receiver<Frame>,
    mut until: watch::Receiver<Until>,
    manner: &Manner,
    life: &Life,
) -> Option<Bye>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut tick = interval_at(Instant::now() + manner.ping, manner.ping);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    life.heard.store(true, Ordering::SeqCst);
    let mut following = true;
    loop {
        let held = until.borrow_and_update().clone();
        let over = async {
            match held {
                Some((at, reason)) => {
                    sleep_until(at).await;
                    reason
                }
                None => std::future::pending().await,
            }
        };
        let messages = tokio::select! {
            frame = out.recv() => match frame? {
                Frame::Text(text) => vec![Message::Text(Utf8Bytes::from(text))],
                Frame::Binary(data) => vec![Message::Binary(data.into())],
            },
            _ = tick.tick() => {
                let alive = life.heard.swap(false, Ordering::SeqCst);
                if !alive && !life.telling.load(Ordering::SeqCst) {
                    return Some(Bye::new(1001, "heartbeat timeout"));
                }
                let mut messages = vec![Message::Ping(Default::default())];
                if !manner.says.is_empty() {
                    messages.push(Message::Text(Utf8Bytes::from(&manner.says)));
                }
                messages
            }
            changed = until.changed(), if following => {
                following = changed.is_ok();
                continue;
            }
            reason = over => return Some(Bye::new(4408, &reason)),
        };
        for message in messages {
            match timeout(SLOW, sending.send(message)).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return None,
                Err(_) => return Some(Bye::new(1008, "too slow")),
            }
        }
    }
}

async fn part<S>(sending: &mut Sending<S>, coming: &mut Coming<S>, bye: &Bye)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let cut = bye.reason.floor_char_boundary(LONGEST_REASON);
    let frame = CloseFrame {
        code: CloseCode::from(bye.code),
        reason: Utf8Bytes::from(&bye.reason[..cut]),
    };
    if sending.send(Message::Close(Some(frame))).await.is_ok() {
        while let Some(Ok(_)) = coming.next().await {}
    }
    let _ = sending.close().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strangers_get_a_twentieth_of_the_pace() {
        let mut now = Instant::now();
        let mut pace = Pace::new(now);
        let mut free = |now, bytes, strange| {
            let takes = std::iter::from_fn(|| Some(pace.take(now, bytes, strange)));
            takes.take_while(Duration::is_zero).count()
        };
        assert!((19..=21).contains(&free(now, 10, true)));
        now += Duration::from_secs(60);
        assert!((399..=401).contains(&free(now, 10, false)));
        now += Duration::from_secs(60);
        assert!((63..=65).contains(&free(now, 256 * 1024, false)));
        now += Duration::from_secs(60);
        assert!((2..=4).contains(&free(now, 256 * 1024, true)));
    }
}
