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
    io::{BufRead, BufReader},
    path::Path,
    process::ExitCode,
    sync::Arc,
};

use nsh_core::storage::{StorageBackend, StorageChange};
use nsh_engine::{Bundle, HostChannel, Policy, parse_capabilities};
use talk::{Order, PROTOCOL, Said, Start, Told, say};

const CALLS: &str = r#"{"host":["send","ready","close"]}"#;
pub const SCRIPT_BYTES: usize = 64 << 20;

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

fn channel(start: &Start) -> HostChannel {
    let channel = HostChannel::new();
    channel.set_params(serde_json::Map::from_iter([("look".to_owned(), start.look.seen.clone())]));
    channel.handle("send", |call| say(&Said::Send(call.data().clone())));
    channel.handle("ready", |_| system::order(Order::Show));
    channel.handle("close", |_| system::order(Order::Close));
    channel
}

fn bundle(start: &Start) -> Result<Bundle, String> {
    let code = std::fs::read_to_string(Path::new(&start.folder).join(&start.file)).map_err(|error| error.to_string())?;
    let allowed = || parse_capabilities(CALLS).map(Some).map_err(|error| error.to_string());
    let policy = Policy { declared: allowed()?, granted: allowed()?, ..Default::default() };
    Ok(Bundle::source(code).with_policy(policy))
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
    let bundle = match bundle(&start) {
        Ok(bundle) => bundle,
        Err(error) => {
            log::error!("the page cannot be read: {error}");
            return ExitCode::FAILURE;
        }
    };
    let channel = channel(&start);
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
