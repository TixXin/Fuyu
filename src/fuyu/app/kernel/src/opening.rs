use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Weak},
};

use fuyu_api::{Caller, Command, Failure, Manifest, Point, PointEntry};
use serde_json::Value;

use crate::{
    Kernel, Status, cause::Cause, lock,
    news::{News, WindowAt},
    shared::Shared,
    unit::{Msg, Question},
};

const LINK_SCHEME: &str = "fuyu://";
const RESERVED_FILES: [&str; 2] = [".fuyu", ".fuyuplug"];

fn link_target(link: &str) -> Option<String> {
    if link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let rest = link
        .get(..LINK_SCHEME.len())
        .filter(|head| head.eq_ignore_ascii_case(LINK_SCHEME))
        .map(|_| &link[LINK_SCHEME.len()..])?;
    let without_hash = rest.split_once('#').map_or(rest, |(before, _)| before);
    let path = without_hash
        .split_once('?')
        .map_or(without_hash, |(before, _)| before);
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return None;
    }
    Some(trimmed.to_lowercase())
}

fn reserved_file(lower_name: &str) -> bool {
    RESERVED_FILES
        .iter()
        .any(|ending| lower_name.ends_with(ending))
}

#[derive(Clone)]
pub struct KernelRef(Weak<Shared>);

impl KernelRef {
    pub fn upgrade(&self) -> Option<Kernel> {
        self.0.upgrade().map(Kernel)
    }
}

fn available(status: &Status) -> bool {
    matches!(status, Status::Idle | Status::Starting | Status::Running | Status::Off { why: None })
}

fn missing(what: String) -> Failure {
    Failure::new(Failure::NOT_FOUND, what)
}

fn command_cause(plugin: &str, caller: Caller, depth: usize) -> Result<Cause, Failure> {
    if caller.path.iter().any(|id| &**id == plugin) || caller.path.len() >= depth {
        return Err(Failure::new(Failure::BAD_PARAMS, "circular command"));
    }
    Ok(Cause {
        path: caller.path,
        by_user: caller.by_user.then(tokio::time::Instant::now),
        ..Cause::default()
    })
}

impl Kernel {
    pub fn downgrade(&self) -> KernelRef {
        KernelRef(Arc::downgrade(&self.0))
    }

    pub fn locale(&self) -> String {
        lock(&self.0.locale).clone()
    }

    pub fn set_locale(&self, locale: &str) {
        let before = std::mem::replace(&mut *lock(&self.0.locale), locale.to_owned());
        if before == locale {
            return;
        }
        let units: Vec<_> = lock(&self.0.book).units.values().cloned().collect();
        for unit in units {
            let _ = unit.tx.send(Msg::Language);
        }
        self.0.tell(News::Plugins);
    }

    fn manifest_of(&self, plugin: &str) -> Option<(Arc<str>, Arc<Manifest>)> {
        let book = lock(&self.0.book);
        let package = book
            .packages
            .get(plugin)
            .filter(|_| book.roster.on(plugin))?;
        Some((Arc::clone(&package.id), Arc::clone(&package.manifest)))
    }

    fn page_of(&self, plugin: &str, page: &str) -> Result<(Arc<str>, String), Failure> {
        let (plugin, manifest) = self
            .manifest_of(plugin)
            .ok_or_else(|| missing(format!("{plugin} is not there or is off")))?;
        let mut pages = manifest
            .points
            .iter()
            .filter(|point| point.kind == Point::IslandPage);
        let page = pages
            .find(|point| page.is_empty() || point.id == page)
            .ok_or_else(|| missing(format!("{plugin} has no page {page}")))?;
        Ok((plugin, page.id.clone()))
    }

    pub fn open_page(&self, plugin: &str, page: &str, by_user: bool) -> Result<(), Failure> {
        let (plugin, page) = self.page_of(plugin, page)?;
        self.0.tell(News::Open {
            plugin,
            page,
            by_user,
        });
        Ok(())
    }

    pub fn hold_page(&self, plugin: &str, page: &str, held: bool) -> Result<(), Failure> {
        let (plugin, page) = self.page_of(plugin, page)?;
        self.0.tell(News::Hold { plugin, page, held });
        Ok(())
    }

    pub fn stay(&self, plugin: &str, on: bool) -> Result<(), Failure> {
        let (plugin, _) = self
            .manifest_of(plugin)
            .ok_or_else(|| missing(format!("{plugin} is not there or is off")))?;
        self.0.tell(News::Stay { plugin, on });
        Ok(())
    }

    pub fn fold(&self) {
        self.0.tell(News::Fold);
    }

    pub fn fold_from(&self, caller: Caller) {
        self.0.tell(News::FoldRequested {
            plugin: caller.path.last().cloned(),
            by_user: caller.by_user,
        });
    }

    pub fn accepts_ui_requests(&self, plugin: &str) -> bool {
        let book = lock(&self.0.book);
        book.roster.on(plugin)
            && book.packages.contains_key(plugin)
            && book.units.get(plugin).is_some_and(|unit| available(&lock(&unit.status)))
    }

    pub fn open_settings(&self, plugin: &str, by_user: bool) -> Result<(), Failure> {
        let (plugin, _) = self
            .manifest_of(plugin)
            .ok_or_else(|| missing(format!("{plugin} is not there or is off")))?;
        if !by_user {
            let refused = "settings open only when the user asked for it";
            return Err(Failure::new(Failure::UNSUPPORTED, refused));
        }
        self.0.tell(News::Settings { plugin });
        Ok(())
    }

    pub fn chosen(
        &self,
        plugin: &str,
        extra: &BTreeMap<String, Value>,
        what: &str,
    ) -> Option<String> {
        let said = |name: &str| extra.get(name).and_then(Value::as_str);
        let by_user = said(&format!("{what}_setting")).and_then(|key| {
            let settings = self.settings(plugin).ok()?;
            settings.get(key)?.as_str().map(str::to_owned)
        });
        by_user.or_else(|| said(what).map(str::to_owned))
    }

    fn view_of(&self, plugin: &str, manifest: &Manifest, command: &Command) -> Option<PointEntry> {
        let find = |id: &str| manifest.points.iter().find(|point| point.id == id).cloned();
        let chosen = self.chosen(plugin, &command.extra, "view");
        chosen
            .and_then(|id| find(&id))
            .or_else(|| find(command.extra.get("view")?.as_str()?))
    }

    pub fn window_for(&self, plugin: &str, command: &str) -> Option<String> {
        let (_, manifest) = self.manifest_of(plugin)?;
        let command = manifest.commands.iter().find(|known| known.id == command)?;
        let view = self.view_of(plugin, &manifest, command)?;
        (view.kind == Point::Window).then_some(view.id)
    }

    fn window_of(&self, plugin: &str, window: &str) -> Result<Arc<str>, Failure> {
        let (plugin, manifest) = self
            .manifest_of(plugin)
            .ok_or_else(|| missing(format!("{plugin} is not there or is off")))?;
        let known = manifest
            .points
            .iter()
            .any(|point| point.kind == Point::Window && point.id == window);
        if known {
            Ok(plugin)
        } else {
            Err(missing(format!("{plugin} has no window {window}")))
        }
    }

    pub fn open_window(
        &self,
        plugin: &str,
        window: &str,
        at: Option<WindowAt>,
        by_user: bool,
    ) -> Result<(), Failure> {
        let plugin = self.window_of(plugin, window)?;
        if !by_user {
            let refused = "a window opens only when the user asked for it";
            return Err(Failure::new(Failure::UNSUPPORTED, refused));
        }
        self.0.tell(News::OpenWindow {
            plugin,
            window: window.to_owned(),
            at,
        });
        Ok(())
    }

    pub fn close_window(&self, plugin: &str, window: &str) -> Result<(), Failure> {
        let plugin = self.window_of(plugin, window)?;
        self.0.tell(News::CloseWindow {
            plugin,
            window: window.to_owned(),
        });
        Ok(())
    }

    pub async fn command(
        &self,
        plugin: &str,
        command: &str,
        input: Option<Value>,
    ) -> Result<Vec<u8>, Failure> {
        self.question(
            plugin,
            Question::Command {
                command: command.to_owned(),
                input,
                cause: Cause::by_the_user(),
                accepts: None,
            },
        )
        .await
    }

    pub async fn command_from(
        &self,
        plugin: &str,
        command: &str,
        caller: Caller,
    ) -> Result<(), Failure> {
        let cause = command_cause(plugin, caller, self.0.limits.depth)?;
        self.question(plugin, Question::Command {
            command: command.to_owned(),
            input: None,
            cause,
            accepts: None,
        }).await.map(drop)
    }

    pub fn receivers(&self, accepts: impl Fn(&Command) -> bool) -> Vec<(Arc<str>, Command)> {
        let book = lock(&self.0.book);
        let mut enabled: Vec<_> = book.roster.plugins.iter()
            .filter(|(id, _)| book.roster.on(id))
            .filter_map(|(id, entry)| {
                let unit = book.units.get(id.as_str())?;
                let package = book.packages.get(id.as_str())?;
                available(&lock(&unit.status)).then(|| (entry.since, Arc::clone(package)))
            }).collect();
        drop(book);
        enabled.sort_by_key(|(since, _)| *since);
        let mut matches = Vec::new();
        for (_, package) in enabled {
            for command in &package.manifest.commands {
                if accepts(command) {
                    matches.push((package.id.clone(), command.clone()));
                }
            }
        }
        matches
    }

    pub async fn dispatch(
        &self,
        plugin: &str,
        command: &str,
        kind: &str,
        input: Value,
        caller: Caller,
    ) -> Result<(), Failure> {
        let cause = command_cause(plugin, caller, self.0.limits.depth)?;
        self.question(plugin, Question::Command {
            command: command.to_owned(),
            input: Some(input),
            cause,
            accepts: Some(kind.to_owned()),
        }).await.map(drop)
    }

    pub(crate) fn question_target(
        &self,
        plugin: &str,
        question: &Question,
    ) -> Result<Option<tokio::sync::mpsc::UnboundedSender<Msg>>, Failure> {
        let book = lock(&self.0.book);
        let unit = book.units.get(plugin);
        let sender = unit.map(|unit| unit.tx.clone());
        if let Question::Command { command, accepts, cause, .. } = question {
            let direct = accepts.is_none() && cause.path.is_empty() && cause.is_by_user();
            if !direct {
                let enabled = unit.is_some_and(|unit| available(&lock(&unit.status)));
                let known = book.packages.get(plugin).is_some_and(|package| {
                    package.manifest.commands.iter().any(|c| {
                        c.id == *command && accepts.as_ref().is_none_or(|kind| c.accepts.contains(kind))
                    })
                });
                if !enabled || !book.roster.on(plugin) || !known {
                    return Err(Failure::new(Failure::PEER_GONE, "this target is no longer available"));
                }
            }
            drop(book);
            let by_user = cause.is_by_user();
            if by_user || accepts.is_none() {
                self.open_for(plugin, command, by_user);
            }
        }
        Ok(sender)
    }

    fn open_for(&self, plugin: &str, command: &str, by_user: bool) {
        let opened = self.manifest_of(plugin).and_then(|(_, manifest)| {
            let known = manifest.commands.iter().find(|known| known.id == command)?;
            match self.view_of(plugin, &manifest, known) {
                Some(view) if view.kind == Point::Window => {
                    by_user.then(|| self.open_window(plugin, &view.id, None, by_user))
                }
                view if known.opens_island => {
                    let said = known.extra.get("view").and_then(Value::as_str);
                    let page = view.map(|view| view.id).or(said.map(str::to_owned));
                    Some(self.open_page(plugin, &page.unwrap_or_default(), by_user))
                }
                _ => None,
            }
        });
        if let Some(Err(failure)) = opened {
            self.0.trouble(None, failure.message);
        }
    }

    pub fn command_for_link(&self, link: &str) -> Option<(Arc<str>, String)> {
        let wanted = link_target(link)?;
        self.receivers(|command| {
            command.opens_links.iter().any(|pattern| pattern.trim_end_matches('/').to_lowercase() == wanted)
        }).into_iter().next().map(|(plugin, command)| (plugin, command.id))
    }

    pub fn command_for_file(&self, name: &str) -> Option<(Arc<str>, String)> {
        self.commands_for_file(name).into_iter().next()
    }

    pub fn commands_for_file(&self, name: &str) -> Vec<(Arc<str>, String)> {
        let Some(file_name) = Path::new(name).file_name().and_then(|part| part.to_str()) else {
            return Vec::new();
        };
        let lower = file_name.to_lowercase();
        if reserved_file(&lower) {
            return Vec::new();
        }
        self.receivers(|command| {
            command.opens_files.iter().any(|suffix| {
                let suffix = suffix.to_lowercase();
                !RESERVED_FILES.contains(&suffix.as_str())
                    && lower.len() > suffix.len()
                    && lower.ends_with(&suffix)
            })
        }).into_iter().map(|(plugin, command)| (plugin, command.id)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn forwarding_keeps_the_path_but_never_the_seal_or_an_expired_press() {
        let source = Arc::from("@a/source");
        let target = Arc::from("@b/target");
        let press = Cause::by_a_press("only-here".into()).by(&source);
        let direct = press.clone().caller();
        let forwarded = command_cause(&target, direct.clone(), 3).unwrap();
        assert!(forwarded.click.is_none());
        assert!(direct.click.unwrap().take("only-here"));
        let next = forwarded.by(&target).caller();
        assert!(next.by_user);
        assert_eq!(next.path, [source, target.clone()]);
        assert!(next.click.is_none());

        tokio::time::advance(std::time::Duration::from_secs(11)).await;
        assert!(!forwarded.by(&target).caller().by_user);
        let late = command_cause(&target, press.caller(), 3).unwrap();
        assert!(!late.by(&target).caller().by_user);
    }
}
