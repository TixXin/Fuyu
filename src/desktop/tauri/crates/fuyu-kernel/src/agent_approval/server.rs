use std::{
    io::{BufReader, ErrorKind},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    audience::Audience,
    compat::{claimed_elsewhere, user_home_dir},
    decision::{codex_reviews_its_own_approvals, permission_response, plan_response, question_reply, route, Activity, Agent, Decision, HookInput, Kind, ACTIVITY_PATH, PLAN_TOOL},
    hook_auth::{unix_seconds, ReplyKey, SeenNonces},
    http::{check_access, read_request, write_response, HttpError},
    question::extract_questions,
    queue::{ApprovalRequest, CloseReason, DecidedBy, Outcome, Queue, SubmittedBy},
    session_allow::session_allow_response,
};

const READ_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq)]
pub enum ApprovalEvent {
    Requested(ApprovalRequest),
    Closed {
        id: u64,
        reason: CloseReason,
        decision: Option<Decision>,
        decided_by: Option<DecidedBy>,
        request: Option<ApprovalRequest>,
    },
}

pub(super) type Notify = Arc<dyn Fn(ApprovalEvent) + Send + Sync>;

pub(super) struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
    enabled: AtomicBool,
    wait_limit: Duration,
    notify: Notify,
    audience: Arc<dyn Audience>,
    plaintext_seen: AtomicBool,
    on_plaintext: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reception {
    Off,
    Nobody,
    Open,
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn on_plaintext(&self, note: Box<dyn Fn() + Send + Sync>) {
        let _ = self.on_plaintext.set(note);
    }

    pub fn plaintext_seen(&self) -> bool {
        self.plaintext_seen.load(Ordering::SeqCst)
    }

    fn note_plaintext(&self) {
        if !self.plaintext_seen.swap(true, Ordering::SeqCst) {
            if let Some(note) = self.on_plaintext.get() {
                note();
            }
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        let shutting_down = self.queue().is_shutting_down();
        if shutting_down {
            false
        } else if self.audience.island_open() {
            self.enabled.load(Ordering::Relaxed)
        } else {
            self.audience.wanted()
        }
    }

    fn reception(&self, kind: Kind, plugins_can_decide: bool) -> Reception {
        if !self.is_enabled() {
            Reception::Off
        } else if self.attended(kind, plugins_can_decide) {
            Reception::Open
        } else {
            Reception::Nobody
        }
    }

    fn attended(&self, kind: Kind, plugins_can_decide: bool) -> bool {
        self.audience.island_open()
            || (plugins_can_decide && self.audience.wanted() && self.audience.others_can_answer(kind))
    }

    pub fn decide(&self, id: u64, outcome: Outcome) -> Result<(), String> {
        self.decide_typed(id, outcome).map_err(|error| error.to_string())
    }

    pub fn decide_typed(&self, id: u64, outcome: Outcome) -> Result<(), super::queue::DecideError> {
        self.queue().decide(id, outcome)?;
        self.changed.notify_all();
        Ok(())
    }

    pub fn pending(&self) -> Vec<ApprovalRequest> {
        self.queue().shown()
    }

    pub fn find_shown(&self, id: u64) -> Option<(ApprovalRequest, bool)> {
        self.queue().find_shown(id)
    }

    pub fn settle_elsewhere(&self, agent: Agent, activity: &Activity) -> Vec<u64> {
        let settled = self.queue().settle_elsewhere(agent, activity);
        if !settled.is_empty() {
            self.changed.notify_all();
        }
        settled
    }

    pub fn offer(&self, agent: Agent, input: HookInput) -> Option<ApprovalRequest> {
        (self.reception(Kind::Permission, agent != Agent::Cursor) == Reception::Open)
            .then(|| self.offer_from(agent, input, None))
            .flatten()
    }

    pub fn offer_from(&self, agent: Agent, input: HookInput, submitted_by: Option<SubmittedBy>) -> Option<ApprovalRequest> {
        if !self.is_enabled() {
            return None;
        }
        let (request, shown) = self.queue().push_from(agent, Kind::Permission, input, unix_millis(), submitted_by);
        if shown {
            (self.notify)(ApprovalEvent::Requested(request.clone()));
        }
        Some(request)
    }

    pub fn wait_for(&self, id: u64) -> (Option<Outcome>, CloseReason) {
        wait(self, None, id, Kind::Permission, true, Instant::now() + self.wait_limit)
    }

    pub fn close_elsewhere(&self, id: u64) {
        if self.queue().mark_elsewhere(id) {
            self.changed.notify_all();
        }
    }

    pub fn close(&self, id: u64, reason: CloseReason) {
        let removed = self.queue().remove(id);
        self.changed.notify_all();
        let (request, outcome, next) = match removed {
            Some((request, outcome, next)) => (Some(request), outcome, next),
            None => (None, None, None),
        };
        let plugin_decided = outcome.as_ref().is_some_and(|item| matches!(item.decided_by, DecidedBy::Plugin { .. }));
        let (decision, decided_by, closed_request) = match outcome {
            Some(item) => (Some(item.decision), Some(item.decided_by), if plugin_decided { request } else { None }),
            None => (None, None, None),
        };
        (self.notify)(ApprovalEvent::Closed { id, reason, decision, decided_by, request: closed_request });
        if let Some(next) = next {
            (self.notify)(ApprovalEvent::Requested(next));
        }
    }

    pub fn reopen(&self) {
        self.queue().reopen();
    }

    pub fn shut_down(&self) {
        self.queue().shut_down();
        self.changed.notify_all();
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        let mut queue = self.queue();
        while queue.len() > 0 && Instant::now() < deadline {
            queue = self
                .changed
                .wait_timeout(queue, POLL_INTERVAL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

pub(super) struct Listener {
    stopping: Arc<AtomicBool>,
    port: u16,
    thread: thread::JoinHandle<()>,
}

impl Listener {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn stop(self) {
        self.stopping.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        let _ = self.thread.join();
    }
}

#[cfg(test)]
pub(super) fn new_shared(wait_limit: Duration, notify: Notify) -> Arc<Shared> {
    new_shared_for(Arc::new(super::audience::IslandAlwaysOpen), wait_limit, notify)
}

pub(super) fn new_shared_for(audience: Arc<dyn Audience>, wait_limit: Duration, notify: Notify) -> Arc<Shared> {
    Arc::new(Shared {
        queue: Mutex::new(Queue::default()),
        changed: Condvar::new(),
        enabled: AtomicBool::new(false),
        wait_limit,
        notify,
        audience,
        plaintext_seen: AtomicBool::new(false),
        on_plaintext: OnceLock::new(),
    })
}

pub(super) fn serve(shared: &Arc<Shared>, preferred_port: u16, fallback: bool, token: &str) -> Result<Listener, String> {
    let listener = TcpListener::bind(("127.0.0.1", preferred_port))
        .or_else(|error| if fallback { TcpListener::bind(("127.0.0.1", 0)) } else { Err(error) })
        .map_err(|error| format!("Could not start the approval endpoint: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("The approval endpoint has no address: {error}"))?
        .port();
    let accepting = Arc::clone(shared);
    let token: Arc<str> = Arc::from(token);
    let stopping = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stopping);
    let seen = Arc::new(SeenNonces::default());
    let thread = thread::Builder::new()
        .name("agent-approval".into())
        .spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let shared = Arc::clone(&accepting);
                let token = Arc::clone(&token);
                let seen = Arc::clone(&seen);
                let _ = thread::Builder::new()
                    .name("agent-approval-request".into())
                    .spawn(move || handle(shared, stream, port, &token, &seen));
            }
        })
        .map_err(|error| format!("Could not start the approval endpoint thread: {error}"))?;
    Ok(Listener { stopping, port, thread })
}

#[cfg(test)]
pub(super) fn listen(preferred_port: u16, token: String, wait_limit: Duration, notify: Notify) -> Result<(Arc<Shared>, u16), String> {
    let shared = new_shared(wait_limit, notify);
    let port = serve(&shared, preferred_port, true, &token)?.port();
    Ok((shared, port))
}

fn handle(shared: Arc<Shared>, stream: TcpStream, port: u16, token: &str, seen: &SeenNonces) {
    let mut reply = None;
    let (status, body) = match answer(&shared, &stream, port, token, seen, &mut reply) {
        Ok(Some(body)) => (200, body),
        Ok(None) => return,
        Err(error) => (error.status, serde_json::json!({ "error": error.message }).to_string()),
    };
    let _ = stream.set_nonblocking(false);
    let _ = write_response(&mut &stream, status, &body, reply.as_ref());
}

fn answer(
    shared: &Arc<Shared>,
    stream: &TcpStream,
    port: u16,
    token: &str,
    seen: &SeenNonces,
    reply: &mut Option<ReplyKey>,
) -> Result<Option<String>, HttpError> {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let request = read_request(&mut BufReader::new(stream))?;
    if request.method != "POST" {
        return Err(HttpError { status: 405, message: "Only POST is accepted." });
    }
    let route = route(&request.path);
    if route.is_none() && request.path != ACTIVITY_PATH {
        return Err(HttpError { status: 404, message: "Unknown path." });
    }
    let access = check_access(&request, token, port, seen, unix_seconds())?;
    if access.plaintext {
        shared.note_plaintext();
    }
    *reply = access.reply;
    let remote_host = access.remote;
    let claude_route = route.is_none_or(|(agent, _)| agent == Agent::ClaudeCode);
    if claude_route && claimed_elsewhere(&request.body, user_home_dir().ok().as_deref()).is_some() {
        return Ok(Some("{}".to_string()));
    }
    let Some((agent, kind)) = route else {
        let activity = Activity::parse(&request.body).map_err(|message| HttpError { status: 400, message })?;
        if let Some(activity) = activity {
            shared.settle_elsewhere(Agent::ClaudeCode, &activity);
        }
        return Ok(Some("{}".to_string()));
    };
    let mut input = HookInput::parse_request(agent, kind, &request.body).map_err(|message| HttpError { status: 400, message })?;
    input.remote_host = remote_host;

    if agent == Agent::Cursor && kind == Kind::Permission {
        return Ok(Some(permission_response(agent, None, None, None)));
    }
    let question_elsewhere = match kind {
        Kind::Permission => input.is_question(),
        Kind::Question => !input.is_question(),
    };
    let questions = (kind == Kind::Question && !question_elsewhere)
        .then(|| extract_questions(agent, kind, &input.tool_input))
        .flatten();
    let plugins_can_decide = match kind {
        Kind::Permission => agent != Agent::Cursor,
        Kind::Question => questions.is_some(),
    };
    let reception = shared.reception(kind, plugins_can_decide);
    let hand_back = reception == Reception::Off
        || question_elsewhere
        || (agent == Agent::Codex && kind == Kind::Permission && codex_reviews_its_own_approvals(&input, &request.body));
    if hand_back {
        return Ok(Some("{}".to_string()));
    }
    if reception == Reception::Nobody {
        return Ok(Some(match kind {
            Kind::Permission => permission_response(agent, Some(Decision::Terminal), None, None),
            Kind::Question => question_reply(agent, None, &input.tool_input),
        }));
    }

    let suggestions = input.permission_suggestions.clone();
    let tool_input = input.tool_input.clone();
    let plan = agent == Agent::ClaudeCode && kind == Kind::Permission && input.tool_name == PLAN_TOOL;
    let (request, shown) = shared.queue().push_with_questions(agent, kind, input, unix_millis(), questions);
    if shown {
        (shared.notify)(ApprovalEvent::Requested(request.clone()));
    }
    let (outcome, reason) = wait(shared, Some(stream), request.id, kind, plugins_can_decide, Instant::now() + shared.wait_limit);
    shared.close(request.id, reason);
    if reason == CloseReason::Disconnected {
        return Ok(None);
    }
    let decision = outcome.as_ref().map(|outcome| outcome.decision);
    Ok(Some(match kind {
        Kind::Permission => {
            let message = outcome.as_ref().and_then(|outcome| outcome.message.as_deref());
            if decision == Some(Decision::AllowSession) {
                session_allow_response(request.session_allow.as_ref())
            } else if plan {
                plan_response(decision, message, &tool_input)
            } else {
                permission_response(agent, decision, message, suggestions.as_ref())
            }
        }
        Kind::Question => {
            let answers = outcome.as_ref().filter(|_| decision == Some(Decision::Answer)).and_then(|outcome| outcome.answers.as_ref());
            question_reply(agent, answers, &tool_input)
        }
    }))
}

fn wait(
    shared: &Shared,
    stream: Option<&TcpStream>,
    id: u64,
    kind: Kind,
    plugins_can_decide: bool,
    deadline: Instant,
) -> (Option<Outcome>, CloseReason) {
    loop {
        let attended = shared.attended(kind, plugins_can_decide);
        {
            let mut queue = shared.queue();
            if let Some(outcome) = queue.outcome(id) {
                let reason = if outcome.decision == Decision::Terminal { CloseReason::HandedBack } else { CloseReason::Decided };
                return (Some(outcome), reason);
            }
            if queue.answered_elsewhere(id) {
                return (None, CloseReason::AnsweredElsewhere);
            }
            if queue.is_shutting_down() {
                return (None, CloseReason::Shutdown);
            }
            if !attended {
                return (queue.hand_back(id), CloseReason::HandedBack);
            }
            let now = Instant::now();
            if now >= deadline {
                return (None, CloseReason::Timeout);
            }
            let _ = shared
                .changed
                .wait_timeout(queue, POLL_INTERVAL.min(deadline - now))
                .unwrap_or_else(PoisonError::into_inner);
        }
        if stream.is_some_and(hung_up) {
            return (None, CloseReason::Disconnected);
        }
    }
}

fn hung_up(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    let mut byte = [0u8; 1];
    let closed = match stream.peek(&mut byte) {
        Ok(0) => true,
        Ok(_) => false,
        Err(error) => error.kind() != ErrorKind::WouldBlock,
    };
    let _ = stream.set_nonblocking(false);
    closed
}

fn unix_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
