use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

use app_system_base::replace;
use fuyu_api::Surface;
use serde::{Deserialize, Serialize};

use crate::words::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    Interrupted,
    Invalid,
}

impl Reason {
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
        next.paused.retain(|(paused, _)| paused != &view);
        next.drawing = Some(view);
        self.save(next)?;
        Ok(None)
    }

    pub fn finish(&mut self, plugin: &str, surface: &Surface, valid: bool) -> io::Result<()> {
        let mut next = self.record.clone();
        let Some(view) = next.drawing.take().filter(|view| view.plugin == plugin && &view.surface == surface) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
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

#[cfg(test)]
mod tests;
