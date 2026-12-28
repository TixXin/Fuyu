use std::{
    collections::VecDeque,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};

use app_kernel::{Kernel, Package};
use app_shell_core::arbiter::{attention::Cause, banner::{Banner, Button}, lane::Lane};
use app_shell_ui::Notice;
use futures::channel::mpsc::UnboundedSender;
use fuyu_api::{Command, Words};
use fuyu_contracts_island::Handed;

use crate::{
    app::Event,
    ring::FUYU,
    words::{Lang, Word},
};

const MAX_FILE_BYTES: usize = Kernel::HANDED_FILE_LIMIT;
pub const CHOOSE: &str = "file-choice ";
const MAX_CHOICES: usize = 6;
const MAX_PENDING: usize = 8;
const WAIT_PLUGINS: Duration = Duration::from_secs(10);
const MAX_LINKS_PER_SECOND: usize = 5;
const LINK_WINDOW: Duration = Duration::from_secs(1);
const LONGEST_LINK: usize = Kernel::HANDED_LINK_LIMIT;
const LINK_SCHEME: &str = "fuyu://";
const SAID_MS: f64 = 8_000.0;
const MOST_NOTICES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Link,
    File,
}

impl Kind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::File => "file",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    NoHandler,
    BadLink,
    TooLarge,
    NotUtf8,
    NotAFile,
    Unreadable,
    RateLimited,
    QueueFull,
    TimedOut,
    CommandFailed,
}

impl Reason {
    const fn as_str(self) -> &'static str {
        match self {
            Self::NoHandler => "no handler",
            Self::BadLink => "invalid link",
            Self::TooLarge => "file larger than 64 KB",
            Self::NotUtf8 => "file is not UTF-8",
            Self::NotAFile => "not a regular file",
            Self::Unreadable => "file could not be read",
            Self::RateLimited => "rate limited",
            Self::QueueFull => "startup queue full",
            Self::TimedOut => "timed out waiting for plugins",
            Self::CommandFailed => "plugin command failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    Link { index: u64, why: Reason },
    File { index: u64, name: String, why: Reason },
}

impl Failed {
    pub fn index(&self) -> u64 {
        match self {
            Self::Link { index, .. } | Self::File { index, .. } => *index,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Link(String),
    File(PathBuf),
}

impl Item {
    fn kind(&self) -> Kind {
        match self {
            Self::Link(_) => Kind::Link,
            Self::File(_) => Kind::File,
        }
    }

    fn failed(&self, index: u64, why: Reason) -> Failed {
        match self {
            Self::Link(_) => Failed::Link { index, why },
            Self::File(path) => Failed::File { index, name: file_name(path), why },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Choice {
    plugin: Arc<str>,
    command: String,
    package: Weak<Package>,
    name: Words,
    title: Words,
}

impl Choice {
    fn from_handler((package, command): (Arc<Package>, Command)) -> Self {
        Self {
            plugin: package.id.clone(),
            command: command.id,
            package: Arc::downgrade(&package),
            name: package.manifest.title.clone(),
            title: command.title,
        }
    }
}

#[derive(Debug)]
pub struct Ready {
    pub index: u64,
    pub item: Item,
    choices: Vec<Choice>,
}

#[derive(Default, Debug)]
pub struct Outcome {
    pub ready: Vec<Ready>,
    pub failed: Vec<Failed>,
    pub logs: Vec<String>,
}

pub trait Lookup {
    fn link(&self, link: &str) -> Option<Choice>;
    fn files(&self, name: &str) -> Vec<Choice>;
}

impl Lookup for Kernel {
    fn link(&self, link: &str) -> Option<Choice> {
        self.link_handler(link).map(Choice::from_handler)
    }

    fn files(&self, name: &str) -> Vec<Choice> {
        self.file_handlers(name).into_iter().map(Choice::from_handler).collect()
    }
}

fn log_line(index: u64, kind: Kind, reason: Reason) -> String {
    format!("handed #{index} ({}): {}", kind.as_str(), reason.as_str())
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn is_sound_link(link: &str) -> bool {
    link.len() <= LONGEST_LINK
        && link.get(..LINK_SCHEME.len()).is_some_and(|head| head.eq_ignore_ascii_case(LINK_SCHEME))
        && !link.chars().any(|letter| letter.is_whitespace() || letter.is_control())
}

fn read_file(path: &Path) -> Result<Handed, Reason> {
    let meta = std::fs::metadata(path).map_err(|_| Reason::Unreadable)?;
    if !meta.is_file() {
        return Err(Reason::NotAFile);
    }
    let name = path.file_name().and_then(|name| name.to_str()).filter(|name| !name.is_empty()).ok_or(Reason::Unreadable)?;
    let file = File::open(path).map_err(|_| Reason::Unreadable)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|_| Reason::Unreadable)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Reason::TooLarge);
    }
    let text = String::from_utf8(bytes).map_err(|_| Reason::NotUtf8)?;
    let text = if let Some(rest) = text.strip_prefix('\u{feff}') { rest.to_owned() } else { text };
    Ok(Handed::file(name.to_owned(), text))
}

pub fn notices(failed: &[Failed], lang: Lang) -> Vec<Notice> {
    match failed {
        [first, ..] if failed.len() > MOST_NOTICES => {
            let title = Word::ManyNotOpened.text(lang).replace("{}", &failed.len().to_string());
            vec![said(first.index(), title, Word::ManyInLog.text(lang).to_owned())]
        }
        few => few.iter().map(|one| notice(one, lang)).collect(),
    }
}

fn notice(failed: &Failed, lang: Lang) -> Notice {
    let (title, body) = match failed {
        Failed::Link { why, .. } => {
            let body = match why {
                Reason::BadLink => Word::BadLink,
                Reason::QueueFull => Word::TooManyAtOnce,
                Reason::CommandFailed => Word::HandlerFailed,
                _ => Word::NoHandler,
            };
            (Word::LinkNotOpened.text(lang).to_owned(), body.text(lang).to_owned())
        }
        Failed::File { name, why, .. } => {
            let reason = match why {
                Reason::TooLarge => Word::FileTooLarge,
                Reason::NotUtf8 => Word::FileNotUtf8,
                Reason::NotAFile => Word::NotAFile,
                Reason::Unreadable => Word::FileUnreadable,
                Reason::QueueFull => Word::TooManyAtOnce,
                Reason::CommandFailed => Word::HandlerFailed,
                _ => Word::NoHandler,
            };
            let body = if name.is_empty() { reason.text(lang).to_owned() } else { format!("{name} · {}", reason.text(lang)) };
            (Word::FileNotOpened.text(lang).to_owned(), body)
        }
    };
    said(failed.index(), title, body)
}

fn said(index: u64, title: String, body: String) -> Notice {
    let cause = Cause::UserEvent { at: app_system_base::clock::wall_ms() as f64 };
    let banner = Banner {
        plugin: FUYU.to_owned(),
        id: format!("handed-{index}"),
        cause,
        title,
        body,
        lasts_ms: Some(SAID_MS),
        ..Banner::default()
    };
    Notice { banner, ..Notice::default() }
}

pub struct RateLimit {
    seen: VecDeque<Instant>,
    limit: usize,
    window: Duration,
}

impl Default for RateLimit {
    fn default() -> Self {
        Self::new(MAX_LINKS_PER_SECOND, LINK_WINDOW)
    }
}

impl RateLimit {
    pub fn new(limit: usize, window: Duration) -> Self {
        Self { seen: VecDeque::new(), limit, window }
    }

    pub fn allow(&mut self, now: Instant) -> bool {
        while self.seen.front().is_some_and(|at| now.saturating_duration_since(*at) >= self.window) {
            self.seen.pop_front();
        }
        if self.seen.len() >= self.limit {
            return false;
        }
        self.seen.push_back(now);
        true
    }
}

struct Pending {
    index: u64,
    item: Item,
    deadline: Instant,
}

pub struct Router {
    settled_at: Instant,
    limiter: RateLimit,
    pending: VecDeque<Pending>,
    next_index: u64,
}

impl Router {
    pub fn new(begun: Instant) -> Self {
        Self { settled_at: begun + WAIT_PLUGINS, limiter: RateLimit::default(), pending: VecDeque::new(), next_index: 0 }
    }

    fn next_index(&mut self) -> u64 {
        self.next_index += 1;
        self.next_index
    }

    fn lookup(index: u64, item: &Item, lookup: &dyn Lookup) -> Option<Ready> {
        let mut choices = match item {
            Item::Link(link) => vec![lookup.link(link)?],
            Item::File(path) => lookup.files(&file_name(path)),
        };
        choices.truncate(MAX_CHOICES);
        choices.first()?;
        Some(Ready { index, item: item.clone(), choices })
    }

    fn queue(&mut self, index: u64, item: Item, now: Instant, out: &mut Outcome) {
        if self.pending.len() >= MAX_PENDING {
            out.logs.push(log_line(index, item.kind(), Reason::QueueFull));
            out.failed.push(item.failed(index, Reason::QueueFull));
            return;
        }
        self.pending.push_back(Pending { index, item, deadline: now + WAIT_PLUGINS });
    }

    pub fn take(&mut self, links: Vec<String>, files: Vec<PathBuf>, lookup: Option<&dyn Lookup>, now: Instant) -> Outcome {
        let mut out = self.drain(lookup, now);
        for link in links {
            let index = self.next_index();
            if !self.limiter.allow(now) {
                out.logs.push(log_line(index, Kind::Link, Reason::RateLimited));
                continue;
            }
            if !is_sound_link(&link) {
                out.logs.push(log_line(index, Kind::Link, Reason::BadLink));
                out.failed.push(Failed::Link { index, why: Reason::BadLink });
                continue;
            }
            let item = Item::Link(link);
            self.route(index, item, lookup, now, &mut out);
        }
        for path in files {
            let index = self.next_index();
            self.route(index, Item::File(path), lookup, now, &mut out);
        }
        out
    }

    fn route(&mut self, index: u64, item: Item, lookup: Option<&dyn Lookup>, now: Instant, out: &mut Outcome) {
        if let Some(lookup) = lookup {
            if let Some(ready) = Self::lookup(index, &item, lookup) {
                out.ready.push(ready);
                return;
            }
            if now < self.settled_at {
                self.queue(index, item, now, out);
                return;
            }
            out.logs.push(log_line(index, item.kind(), Reason::NoHandler));
            out.failed.push(item.failed(index, Reason::NoHandler));
        } else {
            self.queue(index, item, now, out);
        }
    }

    pub fn retry(&mut self, lookup: &dyn Lookup, now: Instant) -> Outcome {
        self.drain(Some(lookup), now)
    }

    pub fn expire(&mut self, lookup: Option<&dyn Lookup>, now: Instant) -> Outcome {
        self.drain(lookup, now)
    }

    fn drain(&mut self, lookup: Option<&dyn Lookup>, now: Instant) -> Outcome {
        let mut out = Outcome::default();
        let queued = std::mem::take(&mut self.pending);
        for pending in queued {
            if let Some(ready) = lookup.and_then(|lookup| Self::lookup(pending.index, &pending.item, lookup)) {
                out.ready.push(ready);
            } else if now >= pending.deadline {
                out.logs.push(log_line(pending.index, pending.item.kind(), Reason::TimedOut));
                out.failed.push(pending.item.failed(pending.index, Reason::NoHandler));
            } else {
                self.pending.push_back(pending);
            }
        }
        out
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.pending.iter().map(|pending| pending.deadline).min()
    }
}

struct Job {
    kernel: Arc<Kernel>,
    ready: Ready,
}

fn deliver_one(kernel: &Kernel, ready: Ready) -> Result<(), (Failed, String)> {
    let kind = ready.item.kind();
    let failed = || (ready.item.failed(ready.index, Reason::CommandFailed), log_line(ready.index, kind, Reason::CommandFailed));
    let [choice] = ready.choices.as_slice() else { return Err(failed()) };
    if !kernel.is_current_handler(&choice.plugin, &choice.package) {
        return Err(failed());
    }
    let payload = match &ready.item {
        Item::Link(link) => Handed::link(link.clone()),
        Item::File(path) => match read_file(path) {
            Ok(handed) => handed,
            Err(why) => {
                let log = log_line(ready.index, Kind::File, why);
                let failed = Failed::File { index: ready.index, name: file_name(path), why };
                return Err((failed, log));
            }
        },
    };
    let value = serde_json::to_value(payload).map_err(|_| failed())?;
    let target = (&*choice.plugin, choice.package.clone());
    futures::executor::block_on(kernel.dispatch_handed(target, &choice.command, value)).map_err(|_| failed())
}

pub struct Hander {
    router: Router,
    waiting: VecDeque<Job>,
    asking: Option<u64>,
    queue: Option<Sender<Job>>,
}

impl Hander {
    pub fn new(events: UnboundedSender<Event>, begun: Instant) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new().name("handed".into()).spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut failed = Vec::new();
                for job in std::iter::once(first).chain(rx.try_iter()) {
                    if let Err((one, line)) = deliver_one(&job.kernel, job.ready) {
                        log::warn!("{line}");
                        failed.push(one);
                    }
                }
                if !failed.is_empty() {
                    drop(events.unbounded_send(Event::HandedFailed(failed)));
                }
            }
        });
        let queue = match spawned {
            Ok(_) => Some(tx),
            Err(error) => {
                log::error!("handed worker did not start: {error}");
                None
            }
        };
        Self { router: Router::new(begun), queue, waiting: VecDeque::new(), asking: None }
    }

    fn flush(&mut self) {
        while self.waiting.front().is_some_and(|job| job.ready.choices.len() == 1) {
            if let Some(job) = self.waiting.pop_front()
                && let Some(queue) = &self.queue
            {
                drop(queue.send(job));
            }
        }
    }

    pub fn has_choice(&self) -> bool {
        self.asking.is_none()
            && self.waiting.front().is_some_and(|job| matches!(job.ready.item, Item::File(_)))
    }

    pub fn drop_unasked_choices(&mut self) -> bool {
        let mut dropped = false;
        while self.has_choice() {
            self.waiting.pop_front();
            self.flush();
            dropped = true;
        }
        dropped
    }

    pub fn choice(&mut self, lang: Lang) -> Option<Notice> {
        if self.asking.is_some() {
            return None;
        }
        let job = self.waiting.front()?;
        let ready = &job.ready;
        let Item::File(path) = &ready.item else { return None };
        self.asking = Some(ready.index);
        let buttons = ready.choices.iter().enumerate().map(|(at, choice)| {
            let plugin = &choice.plugin;
            let name = choice.name.get(lang.locale());
            let title = choice.title.get(lang.locale());
            Button {
                action: at.to_string(),
                label: format!("{}. {name} · {title} · {plugin}", at + 1),
                ..Button::default()
            }
        }).collect();
        let banner = Banner {
            plugin: FUYU.to_owned(),
            id: format!("{CHOOSE}{}", ready.index),
            lane: Lane::NeedsYou,
            cause: Cause::NeedsAnswer,
            sealed: true,
            title: Word::ChooseHandler.text(lang).to_owned(),
            body: file_name(path),
            buttons,
            ..Banner::default()
        };
        Some(Notice { banner, ..Notice::default() })
    }

    pub fn cancel_choice(&mut self) {
        if let Some(index) = self.asking {
            self.choose(index, None);
        }
    }

    pub fn choose(&mut self, index: u64, at: Option<usize>) {
        if self.asking != Some(index) {
            return;
        }
        self.asking = None;
        if let Some(mut job) = self.waiting.pop_front()
            && let Some(choice) = at.and_then(|at| job.ready.choices.get(at)).cloned()
        {
            job.ready.choices = vec![choice];
            self.waiting.push_front(job);
        }
        self.flush();
    }

    fn finish(&mut self, kernel: Option<&Arc<Kernel>>, out: Outcome) -> Vec<Failed> {
        for line in out.logs {
            log::warn!("{line}");
        }
        let mut failed = out.failed;
        if let Some(kernel) = kernel {
            for ready in out.ready {
                if self.waiting.len() >= MAX_PENDING || self.queue.is_none() {
                    failed.push(ready.item.failed(ready.index, Reason::QueueFull));
                    continue;
                }
                self.waiting.push_back(Job { kernel: Arc::clone(kernel), ready });
                self.flush();
            }
        }
        failed
    }

    pub fn take(&mut self, links: Vec<String>, files: Vec<String>, kernel: Option<Arc<Kernel>>) -> Vec<Failed> {
        let paths = files.into_iter().map(PathBuf::from).collect();
        let lookup = kernel.as_deref().map(|kernel| kernel as &dyn Lookup);
        let out = self.router.take(links, paths, lookup, Instant::now());
        self.finish(kernel.as_ref(), out)
    }

    pub fn retry(&mut self, kernel: Arc<Kernel>) -> Vec<Failed> {
        let out = self.router.retry(&*kernel, Instant::now());
        self.finish(Some(&kernel), out)
    }

    pub fn expire(&mut self, kernel: Option<Arc<Kernel>>) -> Vec<Failed> {
        let lookup = kernel.as_deref().map(|kernel| kernel as &dyn Lookup);
        let out = self.router.expire(lookup, Instant::now());
        self.finish(kernel.as_ref(), out)
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.router.next_deadline()
    }
}

#[cfg(test)]
#[path = "handed/tests.rs"]
mod tests;
