use std::sync::{Arc, OnceLock, atomic::Ordering};

use fuyu_api::{Command, Failure, Manifest, Point, PointEntry};
use serde_json::Value;
use tokio::{sync::{mpsc, oneshot}, time::Instant};

use super::{Ask, Msg, Question, SettingsAction, Shared, Source, Status, Unit, not_ready, unique};
use crate::{News, OpenTarget, unit::Phase};

pub(super) struct Gesture {
    index: usize,
    destination: OnceLock<Destination>,
}

enum Destination {
    Command,
    Page(String),
    Window(String),
}

fn invalid() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "missing or ambiguous gesture target")
}

fn busy() -> Failure {
    Failure::new("busy", "the gesture could not be queued")
}

fn point<'a>(manifest: &'a Manifest, id: &str) -> Result<Option<&'a PointEntry>, Failure> {
    let mut matches = manifest.points.iter().filter(|point| point.id == id);
    let first = matches.next();
    if matches.next().is_some() {
        return Err(invalid());
    }
    Ok(first)
}

impl Destination {
    fn resolve(manifest: &Manifest, command: &Command, chosen: Option<&str>) -> Result<Self, Failure> {
        let selected = chosen.map(|id| point(manifest, id)).transpose()?.flatten();
        let view = if let Some(selected) = selected {
            selected
        } else if let Some(value) = command.extra.get("view") {
            point(manifest, value.as_str().ok_or_else(invalid)?)?.ok_or_else(invalid)?
        } else if command.opens_island {
            manifest.points.iter().find(|p| p.kind == Point::IslandPage).ok_or_else(invalid)?
        } else {
            return Ok(Self::Command);
        };
        if view.id.trim().is_empty() {
            return Err(invalid());
        }
        match view.kind {
            Point::Window => Ok(Self::Window(view.id.clone())),
            Point::IslandPage if command.opens_island => Ok(Self::Page(view.id.clone())),
            _ if !command.opens_island => Ok(Self::Command),
            _ => Err(invalid()),
        }
    }
}

impl Gesture {
    fn capture(manifest: &Manifest, id: &str) -> Result<Self, Failure> {
        if id.trim().is_empty() { return Err(invalid()); }
        let commands = manifest.commands.iter().enumerate().filter(|(_, item)| item.id == id);
        let (index, known) = unique(commands).ok_or_else(invalid)?;
        let destination = match known.extra.get("view_setting") {
            Some(Value::String(key)) if !key.trim().is_empty() => OnceLock::new(),
            Some(_) => return Err(invalid()),
            None => OnceLock::from(Destination::resolve(manifest, known, None)?),
        };
        Ok(Self { index, destination })
    }

    pub(super) fn command<'a>(&self, manifest: &'a Manifest, id: &str) -> Result<&'a Command, Failure> {
        manifest.commands.get(self.index).filter(|command| command.id == id).ok_or_else(invalid)
    }

    pub(super) fn admit(&self, unit: &Unit, action: &SettingsAction) -> Result<(), Failure> {
        if unit.held.is_some() && !matches!(unit.phase, Phase::Starting { .. }) {
            return Err(not_ready(&unit.id, "is not available"));
        }
        if self.destination.get().is_none() {
            let package = unit.package.as_ref().ok_or_else(SettingsAction::stale)?;
            let command = self.command(&package.manifest, &action.command)?;
            let key = command.extra.get("view_setting").and_then(Value::as_str).ok_or_else(invalid)?;
            let chosen = unit.settings.get(key).and_then(Value::as_str);
            let destination = Destination::resolve(&package.manifest, command, chosen)?;
            self.destination.set(destination).map_err(|_| invalid())?;
        }
        if matches!(self.destination.get(), Some(Destination::Window(_))) {
            return Err(Failure::new(Failure::CANCELLED, "the window handles this gesture instead of the command"));
        }
        Ok(())
    }

    pub(super) fn delivers_command(&self) -> bool {
        matches!(self.destination.get(), Some(Destination::Command | Destination::Page(_)))
    }

    pub(super) fn open_page(&self, unit: &Unit, action: &SettingsAction) {
        if let Some(Destination::Page(id)) = self.destination.get() {
            let page = action.open_target(Point::IslandPage, id);
            unit.shared.tell(News::open_page(unit.id.clone(), page, Some(action.pressed)));
        }
    }
}

impl SettingsAction {
    fn open_target(&self, kind: Point, id: &str) -> OpenTarget {
        OpenTarget::gesture(self.owner.clone(), kind, id.to_owned(), self.pressed, self.since, self.channel.clone())
    }

    pub(crate) fn post_gesture(
        shared: &Shared, plugin: &str, command: &str, pressed: Instant, ticket: u64,
        reply: oneshot::Sender<Result<Vec<u8>, Failure>>,
    ) -> Result<(Arc<Self>, mpsc::UnboundedSender<Msg>), Failure> {
        let _changing = shared.changes.try_read().map_err(|_| busy())?;
        let book = shared.book.try_lock().map_err(|_| busy())?;
        let (package, unit, since) = Self::installed(shared, &book, plugin)?;
        let _gate = unit.gate.serial.try_lock().map_err(|_| busy())?;
        let status = unit.status.try_lock().map_err(|_| busy())?;
        if shared.closing.load(Ordering::SeqCst) || book.press_candidate(plugin).is_none()
            || !matches!(*status, Status::Idle | Status::Starting | Status::Running)
        {
            return Err(not_ready(plugin, "is not available"));
        }
        let gesture = Gesture::capture(&package.manifest, command)?;
        let action = Arc::new(Self {
            owner: Arc::downgrade(package),
            channel: unit.tx.downgrade(),
            since,
            source: Source::Gesture(gesture),
            command: command.to_owned(),
            pressed,
        });
        let question = Question::SettingsAction(action.clone());
        unit.tx.send(Msg::Ask(Ask { ticket, question, reply, since: pressed })).map_err(|_| Self::stale())?;
        Ok((action, unit.tx.clone()))
    }

    pub(crate) fn gesture_result(&self, result: Result<Vec<u8>, Failure>) -> Result<Option<OpenTarget>, Failure> {
        let Source::Gesture(gesture) = &self.source else { return Err(invalid()) };
        if let Some(Destination::Window(id)) = gesture.destination.get()
            && let Err(error) = &result && error.is(Failure::CANCELLED)
        {
            return Ok(Some(self.open_target(Point::Window, id)));
        }
        result.map(|_| None)
    }
}
