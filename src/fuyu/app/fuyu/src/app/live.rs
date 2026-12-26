use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};

use app_shell_settings::{SettingsLayout, SettingsPlace};
use futures::channel::mpsc::UnboundedSender;
use gpui::App;
use serde::Deserialize;

use super::{Event, Running, Settings};
use crate::engine::Engine;

const POLL_MS: u64 = 150;

pub enum Change {
    Layout(SettingsLayout),
    Resume(SettingsPlace),
    Save(Sender<Option<SettingsPlace>>),
}

impl Change {
    pub(super) fn apply(self, settings: &Settings, cx: &mut App) {
        match self {
            Self::Layout(layout) => settings.preview(layout, cx),
            Self::Resume(place) => settings.resume(place, cx),
            Self::Save(reply) => drop(reply.send(settings.bookmark(cx))),
        }
    }
}

#[derive(Deserialize)]
struct Packages {
    bundled: Vec<String>,
    develop: Vec<String>,
}

fn replace(engine: &Engine, dev: &Path, bytes: &[u8]) -> Result<(), String> {
    let packages: Packages = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let mut errors = Vec::new();
    for (folder, names) in [("bundled", packages.bundled), ("develop", packages.develop)] {
        for name in names {
            if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) {
                return Err(format!("Invalid plugin name: {name}"));
            }
            if let Err(error) = engine.replace_local(dev.join(folder).join(&name), folder == "bundled") {
                errors.push(format!("{name}: {error}"));
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

fn send(events: &UnboundedSender<Event>, change: Change) {
    drop(events.unbounded_send(Event::Live(Box::new(change))));
}

fn save(dir: &Path, events: &UnboundedSender<Event>) -> Result<(), String> {
    let (reply, response) = mpsc::channel();
    send(events, Change::Save(reply));
    let place = response.recv_timeout(Duration::from_secs(5)).map_err(|error| error.to_string())?;
    if let Some(place) = place {
        let bytes = serde_json::to_vec(&place).map_err(|error| error.to_string())?;
        fs::write(dir.join("restore.json"), bytes).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn take(dir: &Path, name: &str) -> Option<Vec<u8>> {
    let path = dir.join(name);
    if !path.is_file() {
        return None;
    }
    let reading = dir.join("reading");
    fs::rename(path, &reading).ok()?;
    let bytes = fs::read(&reading).ok();
    let _ = fs::remove_file(reading);
    bytes
}

fn follow(dir: &Path, events: &UnboundedSender<Event>, running: &Running) {
    let Some(dev) = dir.parent() else { return };
    let Ok(program) = std::env::current_exe() else { return };
    let Ok(base) = dev.canonicalize() else { return };
    if program.parent().and_then(|path| path.canonicalize().ok()).as_ref() != Some(&base) {
        return;
    }
    let valid = dir.join("valid.json");
    if let Ok(bytes) = fs::read(&valid)
        && let Ok(layout) = SettingsLayout::parse(&bytes)
    {
        send(events, Change::Layout(layout));
    }
    if let Some(bytes) = take(dir, "restore.json") {
        match serde_json::from_slice(&bytes) {
            Ok(place) => {
                send(events, Change::Resume(place));
                drop(events.unbounded_send(Event::FreshSettings));
            }
            Err(error) => eprintln!("[dev:next] 无法恢复设置窗口 / Could not restore settings: {error}"),
        }
    }
    let _ = fs::write(dir.join("ready"), []);
    while !events.is_closed() && dir.is_dir() {
        if take(dir, "restart").is_some() {
            match save(dir, events) {
                Ok(()) => {
                    drop(events.unbounded_send(Event::WindowGone));
                    return;
                }
                Err(error) => {
                    let _ = fs::write(dir.join("restart-error"), error);
                }
            }
        }
        if let Some(bytes) = take(dir, "layout.json") {
            match SettingsLayout::parse(&bytes) {
                Ok(layout) => {
                    send(events, Change::Layout(layout));
                    let _ = fs::write(&valid, bytes);
                    eprintln!("[dev:next] 设置布局已刷新 / Settings refreshed");
                }
                Err(error) => eprintln!("[dev:next] 保留上次布局 / Kept previous layout: {error}"),
            }
        }
        if let Some(engine) = running.get()
            && let Some(bytes) = take(dir, "plugins.json")
        {
            let error = replace(engine, dev, &bytes).err().unwrap_or_default();
            let temp = dir.join("result.tmp");
            if fs::write(&temp, error).is_ok() {
                let _ = fs::rename(temp, dir.join("result"));
            }
        }
        thread::sleep(Duration::from_millis(POLL_MS));
    }
}

pub(super) fn listen(events: UnboundedSender<Event>, running: Running) {
    let Some(dir) = std::env::var_os("FUYU_NEXT_WATCH").map(PathBuf::from) else { return };
    if let Err(error) = thread::Builder::new().name("dev-watch".into()).spawn(move || follow(&dir, &events, &running)) {
        log::error!("cannot watch the development session: {error}");
    }
}
