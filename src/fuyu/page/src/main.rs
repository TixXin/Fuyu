#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod mac;
mod talk;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
use mac as system;
#[cfg(windows)]
use win as system;

use std::{
    collections::BTreeMap,
    fmt,
    io::{BufRead, BufReader},
    path::Path,
    process::ExitCode,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
};

use nsh_core::storage::{StorageBackend, StorageChange};
use nsh_engine::{AppError, Bundle, HostChannel, Policy, Trial, parse_capabilities};
use talk::{Order, PROTOCOL, Said, Start, Told, say};

#[cfg(test)]
mod tests;

const CALLS: &str = r#"{"host":["send","ready","close"]}"#;
pub const SCRIPT_BYTES: usize = 64 << 20;

static FAILED: AtomicBool = AtomicBool::new(false);

pub fn failed() -> bool {
    FAILED.load(Ordering::Acquire)
}

struct Watch {
    failed: Arc<AtomicBool>,
    on_fail: Arc<dyn Fn() + Send + Sync>,
}

impl fmt::Debug for Watch {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Watch").field("failed", &self.failed.load(Ordering::Acquire)).finish()
    }
}

impl Watch {
    fn new(failed: Arc<AtomicBool>, on_fail: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { failed, on_fail: Arc::new(on_fail) })
    }
}

impl Trial for Watch {
    fn healthy(&self) {}

    fn failed(&self, error: &AppError) {
        if error.is_fatal() && !self.failed.swap(true, Ordering::AcqRel) {
            (self.on_fail)();
        }
    }
}

struct Forgetful;

impl StorageBackend for Forgetful {
    fn load(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(BTreeMap::new())
    }

    fn write(&self, _: StorageChange) -> Result<(), String> {
        Ok(())
    }
}

pub fn forgetful() -> Arc<dyn StorageBackend> {
    Arc::new(Forgetful)
}

const LOG_BYTES: usize = 500;

struct ToFuyu;

impl log::Log for ToFuyu {
    fn enabled(&self, about: &log::Metadata) -> bool {
        about.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            say(&Said::Log(record.args().to_string().chars().take(LOG_BYTES).collect()));
        }
    }

    fn flush(&self) {}
}

fn channel_with(
    look: serde_json::Value,
    failed: Arc<AtomicBool>,
    on_show: impl Fn() + Send + Sync + 'static,
    on_close: impl Fn() + Send + Sync + 'static,
) -> HostChannel {
    let channel = HostChannel::new();
    channel.set_params(serde_json::Map::from_iter([("look".to_owned(), look)]));
    channel.handle("send", |call| say(&Said::Send(call.data().clone())));
    channel.handle("ready", move |_| {
        if !failed.load(Ordering::Acquire) {
            on_show();
        }
    });
    channel.handle("close", move |_| on_close());
    channel
}

fn channel(start: &Start, failed: Arc<AtomicBool>) -> HostChannel {
    channel_with(start.look.seen.clone(), failed, || system::order(Order::Show), || system::order(Order::Close))
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn skip_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start_matches(|c: char| c == ';' || c == '\u{feff}' || c.is_whitespace());
        if let Some(rest) = text.strip_prefix("//") {
            text = rest.split_once('\n').map_or("", |(_, after)| after);
        } else if let Some(rest) = text.strip_prefix("/*") {
            let Some((_, after)) = rest.split_once("*/") else { return "" };
            text = after;
        } else {
            return text;
        }
    }
}

fn imports_host(head: &str) -> bool {
    let trimmed = skip_trivia(head);
    if trimmed.starts_with('*') {
        return true;
    }
    if let Some((_, inside)) = trimmed.split_once('{') {
        let Some((list, _)) = inside.split_once('}') else { return false };
        return list.split(',').any(|item| skip_trivia(item).split_whitespace().next() == Some("host"));
    }
    trimmed.split_once(',').is_some_and(|(_, rest)| skip_trivia(rest).starts_with('*'))
}

fn has_host_import(script: &str) -> bool {
    let mut left = skip_trivia(script);
    while let Some(rest) = left
        .strip_prefix("import")
        .filter(|rest| !rest.as_bytes().first().copied().is_some_and(is_ident) && !skip_trivia(rest).starts_with(['(', '.']))
    {
        let Some(start) = rest.find(['"', '\'']) else { break };
        let head = &rest[..start];
        let (quote, after) = rest[start..].split_at(1);
        let Some((name, after)) = after.split_once(quote) else { break };
        if name == "nsh" && imports_host(head) {
            return true;
        }
        left = skip_trivia(after);
    }
    false
}

fn posts_ready(script: &str) -> bool {
    let bytes = script.as_bytes();
    for (at, _) in script.match_indices("post") {
        if at > 0 && is_ident(bytes[at - 1]) {
            continue;
        }
        let Some(rest) = script[at + 4..].trim_start().strip_prefix('(') else { continue };
        let rest = rest.trim_start();
        let Some(quote) = rest.as_bytes().first().copied().filter(|b| matches!(b, b'"' | b'\'' | b'`')) else { continue };
        let Some(rest) = rest[1..].strip_prefix("ready") else { continue };
        let Some(rest) = rest.strip_prefix(quote as char) else { continue };
        if rest.trim_start().starts_with([')', ',']) {
            return true;
        }
    }
    false
}

fn signals_ready(script: &str) -> bool {
    has_host_import(script) && posts_ready(script)
}

fn bundle_source(code: String, trial: Arc<dyn Trial>) -> Result<Bundle, String> {
    if !signals_ready(&code) {
        return Err("the page never signals ready (missing import './fuyu')".to_owned());
    }
    let allowed = || parse_capabilities(CALLS).map(Some).map_err(|error| error.to_string());
    let policy = Policy { declared: allowed()?, granted: allowed()?, ..Default::default() };
    let mut bundle = Bundle::source(code).with_policy(policy);
    bundle.trial = Some(trial);
    Ok(bundle)
}

fn bundle(start: &Start, trial: Arc<dyn Trial>) -> Result<Bundle, String> {
    let code = std::fs::read_to_string(Path::new(&start.folder).join(&start.file)).map_err(|error| error.to_string())?;
    bundle_source(code, trial)
}

fn listen(lines: impl BufRead, channel: &HostChannel) {
    for line in lines.lines().map_while(Result::ok) {
        match talk::read(&line) {
            Some(Told::Data(data)) => drop(channel.send("message", data)),
            Some(Told::Look(look)) => {
                drop(channel.send("look", look.seen.clone()));
                system::order(Order::Look(look));
            }
            Some(Told::Frame(frame)) => system::order(Order::Frame(frame)),
            Some(Told::Title(title)) => system::order(Order::Title(title)),
            Some(Told::Front(())) => system::order(Order::Front),
            Some(Told::Quit(())) => return,
            Some(Told::Start(_)) | None => log::warn!("a line from Fuyu was not understood"),
        }
    }
}

fn main() -> ExitCode {
    if log::set_boxed_logger(Box::new(ToFuyu)).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    let mut lines = BufReader::new(std::io::stdin());
    let mut first = String::new();
    let start = match lines.read_line(&mut first).ok().and_then(|_| talk::read(&first)) {
        Some(Told::Start(start)) => *start,
        _ => {
            log::error!("this program is started by Fuyu");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = system::fence(Path::new(&start.folder)) {
        log::error!("the page is not opened without its fence: {error}");
        return ExitCode::FAILURE;
    }
    say(&Said::Hello { version: env!("CARGO_PKG_VERSION"), protocol: PROTOCOL });
    let failed = Arc::new(AtomicBool::new(false));
    let watch = Watch::new(Arc::clone(&failed), || {
        FAILED.store(true, Ordering::Release);
        std::process::exit(1);
    });
    let bundle = match bundle(&start, watch) {
        Ok(bundle) => bundle,
        Err(error) => {
            log::error!("the page cannot be read: {error}");
            return ExitCode::FAILURE;
        }
    };
    let channel = channel(&start, failed);
    let hears = channel.clone();
    let heard = std::thread::Builder::new().name("fuyu".into()).spawn(move || {
        listen(lines, &hears);
        std::process::exit(0);
    });
    if let Err(error) = heard {
        log::error!("cannot listen to Fuyu: {error}");
        return ExitCode::FAILURE;
    }
    system::run(start, bundle, channel)
}
