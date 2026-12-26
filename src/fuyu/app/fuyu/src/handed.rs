use std::{
    collections::VecDeque,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};

use app_kernel::Kernel;
use app_shell_core::arbiter::{attention::Cause, banner::Banner};
use app_shell_ui::Notice;
use futures::channel::mpsc::UnboundedSender;
use fuyu_contracts_island::Handed;

use crate::{
    app::Event,
    ring::FUYU,
    words::{Lang, Word},
};

const MAX_FILE_BYTES: usize = 64 * 1024;
const MAX_PENDING: usize = 8;
const WAIT_PLUGINS: Duration = Duration::from_secs(10);
const MAX_LINKS_PER_SECOND: usize = 5;
const LINK_WINDOW: Duration = Duration::from_secs(1);
const LONGEST_LINK: usize = 8 * 1024;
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub index: u64,
    pub plugin: Arc<str>,
    pub command: String,
    pub item: Item,
}

#[derive(Default, Debug)]
pub struct Outcome {
    pub ready: Vec<Ready>,
    pub failed: Vec<Failed>,
    pub logs: Vec<String>,
}

pub trait Lookup {
    fn link(&self, link: &str) -> Option<(Arc<str>, String)>;
    fn file(&self, name: &str) -> Option<(Arc<str>, String)>;
}

impl Lookup for Kernel {
    fn link(&self, link: &str) -> Option<(Arc<str>, String)> {
        self.command_for_link(link)
    }

    fn file(&self, name: &str) -> Option<(Arc<str>, String)> {
        self.command_for_file(name)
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
    Ok(Handed::File { name: name.to_owned(), text })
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

    fn lookup(item: &Item, lookup: &dyn Lookup) -> Option<(Arc<str>, String)> {
        match item {
            Item::Link(link) => lookup.link(link),
            Item::File(path) => lookup.file(&file_name(path)),
        }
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
            if let Some((plugin, command)) = Self::lookup(&item, lookup) {
                out.ready.push(Ready { index, plugin, command, item });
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
            if let Some((plugin, command)) = lookup.and_then(|lookup| Self::lookup(&pending.item, lookup)) {
                out.ready.push(Ready { index: pending.index, plugin, command, item: pending.item });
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
    let payload = match ready.item {
        Item::Link(link) => Handed::Link { link },
        Item::File(path) => match read_file(&path) {
            Ok(handed) => handed,
            Err(why) => {
                let log = log_line(ready.index, Kind::File, why);
                let failed = Failed::File { index: ready.index, name: file_name(&path), why };
                return Err((failed, log));
            }
        },
    };
    let value = match serde_json::to_value(payload) {
        Ok(value) => value,
        Err(_) => {
            let log = log_line(ready.index, kind, Reason::CommandFailed);
            let failed = Failed::Link { index: ready.index, why: Reason::CommandFailed };
            return Err((failed, log));
        }
    };
    if futures::executor::block_on(kernel.command(&ready.plugin, &ready.command, Some(value))).is_err() {
        log::warn!("{}", log_line(ready.index, kind, Reason::CommandFailed));
    }
    Ok(())
}

pub struct Hander {
    router: Router,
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
        Self { router: Router::new(begun), queue }
    }

    fn finish(&self, kernel: Option<&Arc<Kernel>>, out: Outcome) -> Vec<Failed> {
        for line in out.logs {
            log::warn!("{line}");
        }
        if let (Some(kernel), Some(queue)) = (kernel, &self.queue) {
            for ready in out.ready {
                drop(queue.send(Job { kernel: Arc::clone(kernel), ready }));
            }
        }
        out.failed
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
