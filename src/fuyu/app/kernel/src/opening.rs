use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Weak},
};

use fuyu_api::{Command, Failure, Manifest, Point, PointEntry};
use serde_json::Value;

use crate::{
    Kernel, lock,
    news::{News, WindowAt},
    shared::Shared,
    unit::Msg,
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

fn missing(what: String) -> Failure {
    Failure::new(Failure::NOT_FOUND, what)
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

    pub(crate) fn open_for(&self, plugin: &str, command: &str) {
        let opened = self.manifest_of(plugin).and_then(|(_, manifest)| {
            let known = manifest.commands.iter().find(|known| known.id == command)?;
            match self.view_of(plugin, &manifest, known) {
                Some(view) if view.kind == Point::Window => {
                    Some(self.open_window(plugin, &view.id, None, true))
                }
                view if known.opens_island => {
                    let said = known.extra.get("view").and_then(Value::as_str);
                    let page = view.map(|view| view.id).or(said.map(str::to_owned));
                    Some(self.open_page(plugin, &page.unwrap_or_default(), true))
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
        self.commands().into_iter().find_map(|listed| {
            let matched = listed
                .command
                .opens_links
                .iter()
                .any(|pattern| pattern.trim_end_matches('/').to_lowercase() == wanted);
            matched.then_some((listed.plugin, listed.command.id))
        })
    }

    pub fn command_for_file(&self, name: &str) -> Option<(Arc<str>, String)> {
        let file_name = Path::new(name).file_name()?.to_str()?;
        let lower = file_name.to_lowercase();
        if reserved_file(&lower) {
            return None;
        }
        self.commands().into_iter().find_map(|listed| {
            let matched = listed.command.opens_files.iter().any(|suffix| {
                let suffix = suffix.to_lowercase();
                !RESERVED_FILES.contains(&suffix.as_str())
                    && lower.len() > suffix.len()
                    && lower.ends_with(&suffix)
            });
            matched.then_some((listed.plugin, listed.command.id))
        })
    }
}
