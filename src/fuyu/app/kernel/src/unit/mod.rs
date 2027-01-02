mod banner_close;
mod body_press;
mod cleanup;
mod drive;
mod escape_press;
mod heard;
mod hover_press;
mod line_expiry;
mod option_commit;
mod option_wait;
mod pace;
mod page_press;
mod parts;
mod phase;
mod pump;
mod render_owner;
mod settings_action;
mod settings_press;
mod trail_press;
mod trail_time;
mod visibility;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, Weak, atomic::AtomicBool},
};

use fuyu_api::{Failure, Frame, Parts, Surface, UserAct};
use serde_json::{Value, value::RawValue};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{Duration, Instant},
};

use crate::{
    InstallError,
    cause::{Cause, Causes},
    hub::{Key, Receipt},
    news::News,
    package::Package,
    roster::Why,
    runner::{Ending, Hears, Refusal, Running},
    shared::{Shared, UnitHandle},
    system::Steps,
    trail::{Did, Trail},
};
pub(crate) use banner_close::BannerRecipient;
pub(crate) use option_commit::{BoundOptions, OptionCommits};
pub(crate) use option_wait::{OptionCaller, OptionRequest};
use pace::Pace;
pub use drive::{DriveSource, DriveWriter};
pub use page_press::PagePress;
pub(crate) use render_owner::RenderOwner;
pub(crate) use settings_action::SettingsAction;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Off { why: Option<Why> },
    NotNeeded,
    Idle,
    Starting,
    Running,
    Waiting { why: String },
    Updating,
    Broken { why: String },
}

impl Status {
    pub const NODE_UNAVAILABLE: &str = "要先下载 Node / Download Node first";
}

pub(crate) struct Incoming {
    pub ticket: u64,
    pub service: String,
    pub method: String,
    pub body: Vec<u8>,
    pub cause: Cause,
    pub parts: Parts,
    pub reply: oneshot::Sender<Result<Vec<u8>, Failure>>,
    pub since: Instant,
}

#[derive(Clone)]
pub(crate) enum Question {
    Render {
        owner: RenderOwner,
        surface: Surface,
        frame: Frame,
        widget: Option<Box<fuyu_api::WidgetContext>>,
    },
    Rows {
        owner: RenderOwner,
        surface: Surface,
        list: String,
        from: u32,
        to: u32,
    },
    SettingsAction(Arc<SettingsAction>),
    SettingsOptions(Arc<BoundOptions>),
    Command {
        command: String,
        input: Option<Value>,
        cause: Cause,
        intent: Option<crate::opening::Intent>,
    },
}

pub(crate) struct Ask {
    pub ticket: u64,
    pub question: Question,
    pub reply: oneshot::Sender<Result<Vec<u8>, Failure>>,
    pub since: Instant,
}

pub(crate) type State = Option<Box<RawValue>>;
type Told<T> = oneshot::Sender<T>;

pub(crate) enum Msg {
    Call(Incoming),
    CancelCall(u64),
    Ask(Ask),
    Drive { name: String, value: f64, final_value: bool },
    Act {
        surface: Surface,
        act: UserAct,
        seal: String,
        origin: Option<ActOrigin>,
    },
    TrailPress(trail_press::TrailPress, Told<crate::AnswerOutcome>),
    HoverPress(hover_press::HoverPress, Told<crate::AnswerOutcome>),
    BodyPress(body_press::BodyPress, UserAct),
    BannerAnswer(crate::board::PendingAnswer),
    BannerNotice(banner_close::BannerNotice),
    LineExpired(crate::board::LineExpiry),
    CheckedDrive(drive::Input),
    Visible {
        surface: Surface,
        visible: bool,
    },
    VisibleFor(visibility::Visibility, Told<Status>),
    Delivery {
        surface: Surface,
        revision: u64,
        state: fuyu_api::DeliveryState,
    },
    Closed {
        surface: Surface,
        why: fuyu_api::Closed,
    },
    Settings(BTreeMap<String, Value>),
    Language,
    Nudge,
    Reply {
        alive: watch::Receiver<()>,
        id: u64,
        result: Result<Vec<u8>, Failure>,
    },
    ReplyPart {
        alive: watch::Receiver<()>,
        space: parts::Space,
        id: u64,
        body: Vec<u8>,
    },
    Room {
        run: u64,
    },
    Launched {
        run: u64,
    },
    Answer {
        run: u64,
        bytes: Vec<u8>,
        last: bool,
        consumed: Option<Box<dyn FnOnce() + Send>>,
    },
    Log(String),
    MemoryPressure(u64),
    Ended {
        run: u64,
        ending: Ending,
    },
    On {
        package: Arc<Package>,
        start: bool,
    },
    Off {
        why: Option<Why>,
        done: Told<Result<(), String>>,
    },
    Released(Told<Result<(), String>>),
    Rest {
        patience: Option<Duration>,
        done: Told<State>,
    },
    CancelBackground,
    Close {
        done: Told<State>,
    },
    Try {
        package: Arc<Package>,
        source: Option<crate::Source>,
        state: State,
        forgets: bool,
        done: Told<Result<(), InstallError>>,
    },
    Accept {
        target: Box<crate::install::Target>,
        done: Told<Result<(), String>>,
    },
    Back {
        package: Option<Arc<Package>>,
        state: State,
        restore: Option<(Status, bool)>,
        done: Told<()>,
    },
    Saved(bool),
    Quit,
}

pub(crate) struct ActOrigin {
    owner: Weak<Package>,
    pressed: Option<Instant>,
    window: Option<WindowBinding>,
}

enum WindowBinding {
    Native(crate::WindowSource),
    Page(Weak<page_press::Source>),
    Escape(Arc<escape_press::Source>),
}

impl ActOrigin {
    pub fn window(owner: &Arc<Package>, source: crate::WindowSource) -> Self {
        Self { owner: Arc::downgrade(owner), pressed: None, window: Some(WindowBinding::Native(source)) }
    }
}

enum Queued {
    Call(Incoming),
    Ask(Ask),
    User(Surface, UserAct, body_press::Press, Option<ActOrigin>),
    BannerNotice(banner_close::BannerNotice),
    LineExpired(crate::board::LineExpiry),
    CheckedDrive(drive::Input),
    Raw((String, Option<parts::Space>)),
}

struct Outgoing {
    task: JoinHandle<()>,
    _alive: watch::Sender<()>,
}

impl Outgoing {
    fn abort(&self) {
        self.task.abort();
    }
}

impl std::future::IntoFuture for Outgoing {
    type Output = Result<(), tokio::task::JoinError>;
    type IntoFuture = JoinHandle<()>;

    fn into_future(self) -> Self::IntoFuture {
        self.task
    }
}

enum Waiting {
    Start,
    Stop,
    FirstLook,
    Call {
        ticket: u64,
        reply: Told<Result<Vec<u8>, Failure>>,
        parts: Parts,
    },
    Ask {
        ticket: u64,
        reply: Told<Result<Vec<u8>, Failure>>,
        options: Option<Arc<BoundOptions>>,
    },
}

enum After {
    Idle,
    Afresh,
    Off { why: Option<Why>, done: Told<Result<(), String>> },
    Rest { done: Told<State> },
}

enum Phase {
    Off,
    Idle,
    Pausing { until: Option<Instant> },
    Launching,
    Starting { by: Instant },
    Running,
    Stopping { by: Instant, then: After },
    Resting,
}

struct Turn {
    events: Vec<Receipt>,
}

struct Beginning {
    cancel: Told<()>,
    task: JoinHandle<Result<Arc<dyn Running>, Refusal>>,
}

pub(crate) struct Unit {
    id: Arc<str>,
    shared: Arc<Shared>,
    tx: mpsc::UnboundedSender<Msg>,
    status: Arc<Mutex<Status>>,
    package: Option<Arc<Package>>,
    phase: Phase,
    run: u64,
    next: u64,
    copy: Option<Arc<dyn Running>>,
    beginning: Option<Beginning>,
    releases: Option<Steps>,
    retry: Option<(Instant, Option<Why>)>,
    queue: VecDeque<Queued>,
    waiting: HashMap<u64, Waiting>,
    outgoing: HashMap<u64, Outgoing>,
    parts: parts::Budget,
    watches: HashMap<u64, Key>,
    causes: Causes,
    turn: Option<Turn>,
    news: bool,
    visible: BTreeSet<Surface>,
    settings: BTreeMap<String, Value>,
    state: State,
    memory: State,
    memory_before: Option<State>,
    unsaved: Unsaved,
    faults: VecDeque<Instant>,
    tape: Option<PathBuf>,
    failed_launches: usize,
    busy_at: Instant,
    unopened: bool,
    pace: Pace,
    slowed: Arc<AtomicBool>,
    rest: Option<(Option<Instant>, Told<State>)>,
    closing: bool,
    trial: Option<Told<Result<(), InstallError>>>,
    look_by: Option<Instant>,
    held: Option<heard::Held>,
    crashed: bool,
    recovering_loss: bool,
    user_at: Option<Instant>,
    asked_at: HashMap<String, Instant>,
    afresh: Afresh,
    language: String,
    reword: Option<Instant>,
    trail_deadline: Option<crate::board::TrailDeadline>,
}

#[derive(Default)]
struct Unsaved {
    too_large: bool,
    on_disk: bool,
    told: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Afresh {
    Unasked,
    Wanted,
    Done,
}

const FRESH: Duration = Duration::from_secs(1);

fn is_fresh(at: Instant) -> bool {
    at.elapsed() <= FRESH
}

struct Ears {
    plugin: Arc<str>,
    trail: Trail,
    tx: mpsc::UnboundedSender<Msg>,
    run: u64,
}

impl Hears for Ears {
    fn answer(&self, bytes: Vec<u8>, last: bool) {
        let _ = self.tx.send(Msg::Answer {
            run: self.run,
            bytes,
            last,
            consumed: None,
        });
    }

    fn answer_with_receipt(&self, bytes: Vec<u8>, last: bool, consumed: Box<dyn FnOnce() + Send>) {
        let _ = self.tx.send(Msg::Answer {
            run: self.run,
            bytes,
            last,
            consumed: Some(consumed),
        });
    }

    fn memory_pressure(&self) {
        let _ = self.tx.send(Msg::MemoryPressure(self.run));
    }

    fn log(&self, line: String) {
        let _ = self.tx.send(Msg::Log(line));
    }

    fn opened(&self, path: String) {
        let (did, path) = Did::outside(&path);
        self.trail.note(&self.plugin, did, path);
    }

    fn ended(&self, ending: Ending) {
        let _ = self.tx.send(Msg::Ended {
            run: self.run,
            ending,
        });
    }
}

fn not_ready(id: &str, why: &str) -> Failure {
    Failure::new(Failure::NOT_READY, format!("{id} {why}"))
}

impl Unit {
    pub fn spawn(id: Arc<str>, shared: &Arc<Shared>) -> UnitHandle {
        let (tx, rx) = mpsc::unbounded_channel();
        let status = Arc::new(Mutex::new(Status::Off { why: None }));
        let slowed = Arc::new(AtomicBool::new(false));
        let unit = UnitSeed {
            id,
            shared: Arc::clone(shared),
            tx: tx.clone(),
            status: Arc::clone(&status),
            slowed: Arc::clone(&slowed),
        };
        let task = tokio::spawn(unit.live(rx));
        UnitHandle {
            tx,
            status,
            slowed,
            gate: Arc::default(),
            task: Arc::new(Mutex::new(Some(task))),
        }
    }

    fn new(seed: &UnitSeed) -> Self {
        seed.shared.board.connect_banners(&seed.shared);
        Self {
            id: Arc::clone(&seed.id),
            shared: Arc::clone(&seed.shared),
            tx: seed.tx.clone(),
            status: Arc::clone(&seed.status),
            package: None,
            phase: Phase::Off,
            run: 0,
            next: 0,
            copy: None,
            beginning: None,
            releases: None,
            retry: None,
            queue: VecDeque::new(),
            waiting: HashMap::new(),
            outgoing: HashMap::new(),
            parts: parts::Budget::new(seed.shared.limits.queued),
            watches: HashMap::new(),
            causes: Causes::default(),
            turn: None,
            news: false,
            visible: BTreeSet::new(),
            settings: BTreeMap::new(),
            state: None,
            memory: None,
            memory_before: None,
            unsaved: Unsaved::default(),
            faults: VecDeque::new(),
            tape: None,
            failed_launches: 0,
            busy_at: Instant::now(),
            unopened: true,
            pace: Pace::new(Instant::now()),
            slowed: Arc::clone(&seed.slowed),
            rest: None,
            closing: seed.shared.closing.load(std::sync::atomic::Ordering::SeqCst),
            trial: None,
            look_by: None,
            held: None,
            crashed: false,
            recovering_loss: false,
            user_at: None,
            asked_at: HashMap::new(),
            afresh: Afresh::Unasked,
            language: String::new(),
            reword: None,
            trail_deadline: None,
        }
    }

    pub(super) fn is_closing(&self) -> bool {
        self.closing || self.shared.closing.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn show(&self, status: Status) {
        self.show_with(status, false);
    }

    pub(super) fn show_with(&self, status: Status, suspended: bool) {
        let changed = self.shared.publish_status(&self.id, &self.status, &status, suspended);
        if changed {
            if let Some(package) = &self.package {
                self.shared.services_changed(&package.manifest.provides);
            }
            self.shared.tell(News::Status {
                plugin: Arc::clone(&self.id),
                status,
            });
        }
    }

    fn log(&self, line: impl Into<String>) {
        self.shared.tell(News::Log {
            plugin: Arc::clone(&self.id),
            line: line.into(),
        });
    }

    fn number(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    async fn hear(&mut self, msg: Msg) {
        match msg {
            Msg::Call(incoming) => self.called(incoming),
            Msg::CancelCall(ticket) => self.call_cancelled(ticket),
            Msg::Ask(ask) => {
                if matches!(&ask.question, Question::Command { cause, intent: None, .. } if cause.is_by_user()) {
                    self.user_at = Some(Instant::now());
                    self.unopened = false;
                }
                self.asked(ask);
            }
            Msg::CheckedDrive(input) => self.receive_drive(input),
            Msg::Drive { name, value, final_value } => {
                if matches!(self.phase, Phase::Running) {
                    self.say(&fuyu_api::Inbound::Drive { name, value, final_value });
                }
            }
            Msg::Act { surface, act, seal, origin: Some(origin) } if origin.is_bound_press(&surface) => {
                if self.owns_press(&surface, &origin) {
                    self.user(surface, act, seal, Some(origin));
                }
            }
            Msg::Act { surface, act, seal, origin: Some(origin) } if origin.is_unbound_page(&surface) => {
                self.hear_page(surface, act, seal, origin);
            }
            Msg::Act { surface, act, seal, origin } => {
                self.user_at = Some(Instant::now());
                self.unopened = false;
                self.user(surface, act, seal, origin);
            }
            Msg::TrailPress(press, reply) => {
                let _ = reply.send(self.enqueue_trail(press));
            }
            Msg::HoverPress(press, reply) => {
                let _ = reply.send(self.enqueue_hover(press));
            }
            Msg::BodyPress(press, act) => self.enqueue_body(press, act),
            Msg::BannerAnswer(pending) => {
                let (claim, reply) = pending.receive();
                let outcome = self.enqueue_answer(claim);
                reply.send_replace(outcome);
            }
            Msg::Delivery { surface, revision, state } => {
                if !matches!(self.phase, Phase::Off) {
                    self.say(&fuyu_api::Inbound::Delivery { surface, revision, state });
                    if matches!(self.phase, Phase::Idle) {
                        self.launch();
                    }
                }
            }
            Msg::LineExpired(expiry) => self.enqueue_line_expiry(expiry),
            Msg::BannerNotice(notice) => self.enqueue_banner_notice(notice),
            Msg::Closed { surface, why: fuyu_api::Closed::Expired } if surface.point == fuyu_api::Point::Line => {}
            Msg::Closed { surface, why } => {
                let message = fuyu_api::Inbound::Closed { surface, why };
                match self.phase {
                    Phase::Off => {}
                    Phase::Idle if why != fuyu_api::Closed::Dismissed => {}
                    Phase::Idle => {
                        self.say(&message);
                        self.launch();
                    }
                    _ => self.say(&message),
                }
            }
            Msg::Visible { surface, visible } => {
                if self.mark_visible(&surface, visible) {
                    self.look(surface, visible);
                }
            }
            Msg::VisibleFor(change, reply) => self.receive_visibility(change, reply),
            Msg::Settings(settings) => {
                self.cancel_options(|request| request.dependencies_changed(&settings));
                self.settings.clone_from(&settings);
                if self.copy.is_some() {
                    self.say(&fuyu_api::Inbound::Settings { values: settings });
                }
            }
            Msg::Language => self.reword(),
            Msg::Nudge => {
                self.news = true;
                if matches!(self.phase, Phase::Idle) && self.has_news() {
                    self.launch();
                }
            }
            Msg::Reply { alive, id, result } if alive.has_changed().is_ok() => self.replied(id, result),
            Msg::ReplyPart { alive, id, body, space } if alive.has_changed().is_ok() => {
                self.part(id, body, space)
            }
            Msg::Room { run } => self.room(run),
            Msg::Launched { run } => self.launched(run).await,
            Msg::Answer { run, bytes, last, consumed } => {
                if run == self.run {
                    self.heard(&bytes, last).await;
                }
                if let Some(consumed) = consumed {
                    consumed();
                }
            }
            Msg::Log(line) => self.log(line),
            Msg::MemoryPressure(run) => {
                if run == self.run && self.open() && self.calm() && self.visible.is_empty() {
                    self.stop(After::Idle);
                }
            }
            Msg::Ended { run, ending } if run == self.run => self.fell(ending).await,
            Msg::Reply { .. } | Msg::ReplyPart { .. } | Msg::Ended { .. } => {}
            Msg::On { package, start } => self.turn_on(package, start),
            Msg::Off { why, done } => self.turn_off(why, done).await,
            Msg::Released(done) => {
                let result = match self.retry.take() {
                    Some((_, why)) => self.release(why).await,
                    None => Ok(()),
                };
                let result = match result {
                    Ok(()) => self.shared.finish_cleanup(&self.id).await.map(drop),
                    Err(error) => Err(error),
                };
                let _ = done.send(result);
            }
            Msg::Rest { patience, done } => self.rest(patience, done),
            Msg::CancelBackground => {
                self.rest.take_if(|(by, _)| by.is_none());
            }
            Msg::Close { done } => {
                self.closing = true;
                self.rest(Some(Duration::ZERO), done);
            }
            Msg::Try {
                package,
                source,
                state,
                forgets,
                done,
            } => self.try_out(package, source, state, forgets, done),
            Msg::Accept { target, done } => {
                let result = if self.is_closing() || self.held.is_none() {
                    Err("it stopped just after it was started".into())
                } else {
                    let committed = self.shared.commit(&self.id, &target).map(drop);
                    if committed.is_ok() {
                        self.discard_replaced_renders();
                        self.discard_replaced_settings_actions();
                        self.discard_replaced_options();
                        self.discard_replaced_hovers();
                        self.accept();
                    }
                    committed
                };
                let _ = done.send(result);
            }
            Msg::Back {
                package,
                state,
                restore,
                done,
            } => self.go_back(package, state, restore, done).await,
            Msg::Saved(saved) => {
                self.unsaved.on_disk = !saved;
                self.tell_saved();
            }
            Msg::Quit => {}
        }
    }

    fn look(&mut self, surface: Surface, visible: bool) {
        match self.phase {
            Phase::Running | Phase::Stopping { .. } => {
                self.say(&fuyu_api::Inbound::Visible { surface, visible })
            }
            Phase::Idle => self.launch(),
            _ => {}
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let limits = &self.shared.limits;
        let phase = match &self.phase {
            Phase::Off => self.retry.as_ref().map(|(by, _)| *by),
            Phase::Pausing { until } => *until,
            Phase::Starting { by } | Phase::Stopping { by, .. } => Some(*by),
            Phase::Running if self.open() && self.calm() && self.visible.is_empty() => {
                Some(self.rests_at())
            }
            _ => None,
        };
        let cuts = matches!(
            self.phase,
            Phase::Running | Phase::Starting { .. } | Phase::Launching
        );
        let rest = self.rest.as_ref().and_then(|(by, _)| *by).filter(|_| cuts);
        let reword = self.reword.filter(|_| self.open());
        let queued = if self.open() {
            None
        } else {
            self.queue
                .iter()
                .filter_map(Queued::since)
                .min()
                .map(|since| since + limits.wait_for_start)
        };
        [
            phase,
            rest,
            reword,
            queued,
            self.look_by,
            self.held_back(),
            self.pace.until(),
            self.trail_deadline.as_ref().map(|due| due.at),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

impl Queued {
    fn since(&self) -> Option<Instant> {
        match self {
            Self::Call(incoming) => Some(incoming.since),
            Self::Ask(ask) => Some(ask.since),
            Self::User(..) | Self::CheckedDrive(_) | Self::LineExpired(_) | Self::BannerNotice(_) | Self::Raw(_) => None,
        }
    }
}

struct UnitSeed {
    id: Arc<str>,
    shared: Arc<Shared>,
    tx: mpsc::UnboundedSender<Msg>,
    status: Arc<Mutex<Status>>,
    slowed: Arc<AtomicBool>,
}

impl UnitSeed {
    async fn live(self, mut rx: mpsc::UnboundedReceiver<Msg>) {
        let mut unit = Unit::new(&self);
        loop {
            let deadline = unit.next_deadline();
            let msg = match deadline {
                Some(deadline) => tokio::time::timeout_at(deadline, rx.recv()).await.ok(),
                None => Some(rx.recv().await),
            };
            match msg {
                Some(Some(Msg::Quit)) | Some(None) => {
                    if unit.is_closing() {
                        unit.replace_trails(None);
                    }
                    return unit.end_run(false).await;
                }
                Some(Some(msg)) => unit.hear(msg).await,
                None => {}
            }
            unit.tick().await;
            unit.pump();
        }
    }
}
