mod fetch;
mod session;
mod smtp;
mod talk;
mod words;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_plugin::api::Caller;
use fuyu_system_net::tls::Close;

use crate::address::{account_key, server_address};
use crate::backend::{
    AccountEndpoint, AttachmentRequest, BackendBodyReply, BackendFailure, BackendSyncReply,
    BodyRequest, InlineRequest, MarkSeenRequest, ReplyHeadersRequest, SearchUnseenRequest,
    SmtpSendRequest, StoreSeenBatchRequest, SyncRequest,
};
use crate::imap::server_supports_idle;
use crate::services::{Charset, Pacer, Timer, Tls};
use session::{Said, Session, Stop, numbered, untagged};
use talk::{ANSWER_MS, Talk};

const QUIET_MS: u32 = 60_000;
const MAX_REMARKS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waited {
    Changed,
    Quiet,
    Refused,
    Broken,
}

#[derive(Default)]
struct Mailbox {
    round: u32,
    spare: Option<Session>,
    open: Vec<u64>,
    exists: Option<u32>,
    idle_refused: bool,
}

pub struct Wire {
    tls: Arc<dyn Tls>,
    timer: Arc<dyn Timer>,
    charset: Arc<dyn Charset>,
    boxes: Mutex<BTreeMap<String, Mailbox>>,
}

struct Borrowed {
    session: Session,
    round: u32,
    fresh: bool,
}

macro_rules! in_inbox {
    ($wire:expr, $endpoint:expr, |$session:ident| $work:expr) => {{
        loop {
            let mut borrowed = $wire.borrow($endpoint).await?;
            let $session = &mut borrowed.session;
            let done = $work.await;
            let again = !borrowed.fresh && matches!(done, Err(Stop::Broken(_)));
            let whole = !matches!(done, Err(Stop::Broken(_)));
            $wire.give_back(&$endpoint.email, borrowed, whole).await;
            match done {
                _ if again => {}
                Ok(done) => break Ok(done),
                Err(Stop::Refused(why) | Stop::Broken(why)) => break Err(why),
            }
        }
    }};
}

impl Wire {
    pub fn new(tls: Arc<dyn Tls>, timer: Arc<dyn Timer>, charset: Arc<dyn Charset>) -> Self {
        Self {
            tls,
            timer,
            charset,
            boxes: Mutex::default(),
        }
    }

    fn boxes(&self) -> MutexGuard<'_, BTreeMap<String, Mailbox>> {
        self.boxes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_box<T>(&self, email: &str, work: impl FnOnce(&mut Mailbox) -> T) -> T {
        work(self.boxes().entry(account_key(email)).or_default())
    }

    fn pacer(&self) -> Pacer {
        Pacer::new(self.timer.clone())
    }

    async fn borrow(&self, endpoint: &AccountEndpoint) -> Result<Borrowed, BackendFailure> {
        let (round, spare) = self.with_box(&endpoint.email, |held| (held.round, held.spare.take()));
        if let Some(session) = spare {
            if session.secret == endpoint.secret && session.server == endpoint.imap_server {
                return Ok(Borrowed {
                    session,
                    round,
                    fresh: false,
                });
            }
            self.drop_session(&endpoint.email, session).await;
        }
        let (host, port) = server_address(&endpoint.imap_server);
        let talk = Talk::open(self.tls.clone(), host, port, endpoint.proxy.is_some()).await;
        let talk = talk.map_err(BackendFailure::Classified)?;
        let id = talk.id;
        self.with_box(&endpoint.email, |held| held.open.push(id));
        match Session::sign_in(talk, endpoint).await {
            Ok(session) => Ok(Borrowed {
                session,
                round,
                fresh: true,
            }),
            Err(why) => {
                self.with_box(&endpoint.email, |held| held.open.retain(|open| *open != id));
                Err(why)
            }
        }
    }

    async fn drop_session(&self, email: &str, session: Session) {
        let id = session.talk.id;
        self.with_box(email, |held| held.open.retain(|open| *open != id));
        session.talk.close().await;
    }

    async fn give_back(&self, email: &str, borrowed: Borrowed, whole: bool) {
        let session = borrowed.session;
        let extra = self.with_box(email, |held| {
            if whole && held.round == borrowed.round && held.spare.is_none() {
                held.spare = Some(session);
                None
            } else {
                Some(session)
            }
        });
        if let Some(session) = extra {
            self.drop_session(email, session).await;
        }
    }

    pub fn hang_up(&self, email: &str) -> impl Future<Output = ()> + use<> {
        let ids = self.with_box(email, |held| {
            let round = held.round.wrapping_add(1);
            let old = std::mem::take(held);
            held.round = round;
            old.open
        });
        let tls = self.tls.clone();
        async move {
            for id in ids {
                let _ = tls.close(Caller::default(), Close::new(id)).await;
            }
        }
    }

    pub async fn sync(&self, request: SyncRequest) -> Result<BackendSyncReply, BackendFailure> {
        let email = &request.endpoint.email;
        let (mut reply, exists) = in_inbox!(self, &request.endpoint, |session| {
            fetch::sync(session, self, &request)
        })?;
        reply.idle_rejected = self.with_box(email, |held| {
            held.exists = Some(exists);
            held.idle_refused
        });
        Ok(reply)
    }

    pub async fn body(&self, request: BodyRequest) -> Result<BackendBodyReply, BackendFailure> {
        in_inbox!(self, &request.endpoint, |session| {
            fetch::body(session, self, request.uid_validity, request.uid)
        })
    }

    pub async fn inline(&self, request: InlineRequest) -> Result<(String, u64), BackendFailure> {
        in_inbox!(self, &request.endpoint, |session| {
            fetch::part(session, self, request.uid_validity, request.uid, &request.part)
        })
    }

    pub async fn attachment(&self, request: AttachmentRequest) -> Result<u64, BackendFailure> {
        let part = in_inbox!(self, &request.endpoint, |session| {
            fetch::part(session, self, request.uid_validity, request.uid, &request.part)
        });
        part.map(|(_, blob)| blob)
    }

    pub async fn headers(&self, request: ReplyHeadersRequest) -> Result<String, BackendFailure> {
        in_inbox!(self, &request.endpoint, |session| {
            fetch::headers(session, self, request.uid_validity, request.uid)
        })
    }

    pub async fn mark_seen(&self, request: MarkSeenRequest) -> Result<(), BackendFailure> {
        let uids = [request.uid];
        in_inbox!(self, &request.endpoint, |session| {
            fetch::mark_seen(session, request.uid_validity, &uids)
        })
    }

    pub async fn mark_batch(&self, request: StoreSeenBatchRequest) -> Result<(), BackendFailure> {
        in_inbox!(self, &request.endpoint, |session| {
            fetch::mark_seen(session, request.uid_validity, &request.uids)
        })
    }

    pub async fn unseen(&self, request: SearchUnseenRequest) -> Result<Vec<u32>, BackendFailure> {
        in_inbox!(self, &request.endpoint, |session| {
            fetch::unseen(session, request.uid_validity)
        })
    }

    pub async fn send(&self, request: SmtpSendRequest) -> Result<(), BackendFailure> {
        let proxied = request.endpoint.proxy.is_some();
        let (host, port) = (&request.smtp_host, request.smtp_port);
        let talk = Talk::open(self.tls.clone(), host, port, proxied).await;
        let talk = talk.map_err(BackendFailure::Classified)?;
        let now = self.timer.now(Caller::default(), ()).await;
        smtp::send(talk, &request, now.map_or(0, |now| now.unix_ms)).await
    }

    pub async fn text(&self, charset: &str, data: Vec<u8>) -> String {
        words::read(&self.charset, charset, data).await
    }

    pub async fn wait_for_news(&self, endpoint: &AccountEndpoint) -> Waited {
        let Ok(mut borrowed) = self.borrow(endpoint).await else {
            return Waited::Broken;
        };
        let known = self.with_box(&endpoint.email, |held| held.exists);
        let waited = idle(&mut borrowed.session, known).await;
        let whole = !matches!(waited, Err(Stop::Broken(_)));
        self.give_back(&endpoint.email, borrowed, whole).await;
        match waited {
            Ok(waited) => waited,
            Err(Stop::Broken(_)) => Waited::Broken,
            Err(Stop::Refused(_)) => {
                self.with_box(&endpoint.email, |held| held.idle_refused = true);
                Waited::Refused
            }
        }
    }
}

async fn idle(session: &mut Session, known: Option<u32>) -> Said<Waited> {
    if !server_supports_idle(&session.capabilities) {
        return session::refuse("error.sync");
    }
    let exists = session.open_inbox(false, None).await?.exists;
    if known.is_some_and(|known| known != exists) {
        return Ok(Waited::Changed);
    }
    let tag = session.next_tag();
    session.say(&format!("{tag} IDLE\r\n")).await?;
    let mut waited = Waited::Quiet;
    let mut started = false;
    for _ in 0..MAX_REMARKS {
        let wait = if started { QUIET_MS } else { ANSWER_MS };
        let line = match session.hear(wait).await {
            Ok(line) => line,
            Err(failure) if started && failure.code == "timeout" => break,
            Err(failure) => return Err(session.broken(&failure)),
        };
        if let Some(answer) = session.answer(&tag, "IDLE", &line) {
            return answer.map(|()| waited);
        }
        if untagged(&line, "BYE").is_some() {
            return Ok(Waited::Broken);
        }
        started |= line.starts_with(b"+");
        let news = match numbered(&line) {
            Some((count, word, _)) if word == "EXISTS" => count != exists,
            Some((_, word, _)) => matches!(word.as_str(), "EXPUNGE" | "FETCH"),
            None => false,
        };
        if news {
            waited = Waited::Changed;
            if started {
                break;
            }
        }
    }
    session.say("DONE\r\n").await?;
    loop {
        let line = session.hear(ANSWER_MS).await;
        let line = line.map_err(|failure| session.broken(&failure))?;
        if let Some(answer) = session.answer(&tag, "IDLE", &line) {
            return answer.map(|()| waited);
        }
        if matches!(numbered(&line), Some((_, word, _)) if word == "EXISTS" || word == "EXPUNGE") {
            waited = Waited::Changed;
        }
    }
}
