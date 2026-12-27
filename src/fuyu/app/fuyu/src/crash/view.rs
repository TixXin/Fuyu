use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

use app_system_base::replace;
use fuyu_api::Surface;
use serde::{Deserialize, Serialize};

use crate::{plugins::recovery::{Problem, Recorder, Recording}, words::Lang};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    Interrupted,
    Invalid,
}

impl Reason {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn text(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Interrupted, Lang::Zh) => "上次绘制中断，已暂停这个视图。可以重试。",
            (Self::Interrupted, Lang::En) => "Drawing was interrupted. This view is paused. You can retry.",
            (Self::Invalid, Lang::Zh) => "插件发来的内容无法显示。可以重试。",
            (Self::Invalid, Lang::En) => "This view could not be displayed. You can retry.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct View {
    plugin: String,
    surface: Surface,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Record {
    drawing: Option<View>,
    paused: Vec<(View, Reason)>,
}

pub struct Views {
    file: PathBuf,
    record: Record,
}

impl Views {
    pub fn open(data: &Path) -> io::Result<Self> {
        let file = data.join("view-crashes.json");
        let record = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Record::default(),
            Err(error) => return Err(error),
        };
        let mut views = Self { file, record };
        if let Some(view) = views.record.drawing.take() {
            views.record.paused.retain(|(paused, _)| paused != &view);
            views.record.paused.push((view, Reason::Interrupted));
            views.save(views.record.clone())?;
        }
        Ok(views)
    }

    fn save(&mut self, next: Record) -> io::Result<()> {
        let bytes = serde_json::to_vec(&next)?;
        replace::whole(&self.file, true, |file| file.write_all(&bytes))?;
        self.record = next;
        Ok(())
    }

    pub fn reason(&self, plugin: &str, surface: &Surface) -> Option<Reason> {
        self.record.paused.iter().find(|(view, _)| view.plugin == plugin && &view.surface == surface)
            .map(|(_, reason)| *reason)
    }

    pub fn begin(&mut self, plugin: &str, surface: &Surface, retry: bool) -> io::Result<Option<Reason>> {
        if !retry && let Some(reason) = self.reason(plugin, surface) {
            return Ok(Some(reason));
        }
        if self.record.drawing.is_some() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let view = View { plugin: plugin.to_owned(), surface: surface.clone() };
        let mut next = self.record.clone();
        next.drawing = Some(view);
        self.save(next)?;
        Ok(None)
    }

    pub fn finish(&mut self, plugin: &str, surface: &Surface, valid: bool) -> io::Result<()> {
        let mut next = self.record.clone();
        let Some(view) = next.drawing.take().filter(|view| view.plugin == plugin && &view.surface == surface) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        next.paused.retain(|(paused, _)| paused != &view);
        if !valid {
            next.paused.push((view, Reason::Invalid));
        }
        self.save(next)
    }

    pub fn clean(&mut self) -> io::Result<()> {
        if self.record.drawing.is_some() {
            self.save(Record { drawing: None, ..self.record.clone() })?;
        }
        Ok(())
    }
}

struct Disk {
    data: PathBuf,
    views: Option<Views>,
    cleanup_due: bool,
}

fn read(data: &Path) -> Option<Views> {
    Views::open(data).inspect_err(|error| log::warn!("could not open the view recovery record: {error}")).ok()
}

impl Disk {
    fn open(data: PathBuf) -> Self {
        Self { views: read(&data), data, cleanup_due: false }
    }

    fn ready(&mut self, manual: bool) -> Result<&mut Views, Problem> {
        if self.views.is_none() && manual {
            self.views = read(&self.data);
        }
        self.views.as_mut().ok_or(Problem::Read)
    }
}

fn write(error: io::Error) -> Problem {
    log::warn!("could not save the view recovery record: {error}");
    Problem::Write
}

fn allowed(reason: Option<Reason>) -> Result<(), Problem> {
    match reason {
        Some(Reason::Interrupted) => Err(Problem::Interrupted),
        Some(Reason::Invalid) => Err(Problem::Invalid),
        None => Ok(()),
    }
}

impl Recorder for Disk {
    fn check(&mut self, plugin: &str, surface: &Surface, manual: bool) -> Result<(), Problem> {
        let views = self.ready(manual)?;
        if manual { Ok(()) } else { allowed(views.reason(plugin, surface)) }
    }

    fn begin(&mut self, plugin: &str, surface: &Surface, manual: bool) -> Result<(), Problem> {
        if self.cleanup_due {
            self.ready(manual)?.clean().map_err(write)?;
            self.cleanup_due = false;
        }
        allowed(self.ready(manual)?.begin(plugin, surface, manual).map_err(write)?)
    }

    fn end(&mut self, plugin: &str, surface: &Surface, installed: bool) -> Result<(), Problem> {
        let views = self.ready(false)?;
        if views.record.drawing.as_ref().is_none_or(|view| view.plugin != plugin || &view.surface != surface) {
            return Err(Problem::Write);
        }
        let result = if installed {
            views.finish(plugin, surface, true).map_err(write)
        } else {
            views.clean().map_err(write)
        };
        self.cleanup_due = result.is_err();
        result
    }

    fn clean(&mut self) {
        if let Some(views) = &mut self.views {
            _ = views.clean().map_err(write);
        }
    }
}

pub(crate) fn start(data: PathBuf, cx: &gpui::App) -> (Recording, gpui::Task<()>) {
    Recording::start(move || Disk::open(data), cx)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod recovery_tests;
