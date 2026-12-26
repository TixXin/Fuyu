use std::{
    collections::VecDeque,
    mem,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use app_kit::form::{Form, FormTyped};
use gpui::{Context, Entity, Window};

use super::SettingsWindow;
use crate::Source;

pub(crate) type Write = Box<dyn FnOnce(&dyn Source) -> Result<Option<PathBuf>, String> + Send>;

#[derive(Default)]
pub(crate) struct Writes {
    waiting: Mutex<VecDeque<Write>>,
    writing: Mutex<()>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Writes {
    pub fn push(&self, write: Write) {
        lock(&self.waiting).push_back(write);
    }

    pub fn next(&self, source: &dyn Source) -> Result<Option<PathBuf>, String> {
        let _alone = lock(&self.writing);
        let write = lock(&self.waiting).pop_front();
        write.map_or(Ok(None), |write| write(source))
    }

    pub fn rest(&self, source: &dyn Source) {
        while !lock(&self.waiting).is_empty() {
            match self.next(source) {
                Ok(None) => {}
                Ok(Some(aside)) => log::info!(
                    "settings: the file before the change is kept as {}",
                    aside.display()
                ),
                Err(why) => {
                    log::warn!("settings: a change was not saved while the window closed: {why}");
                }
            }
        }
        drop(lock(&self.writing));
    }
}

impl SettingsWindow {
    pub(super) fn note_typed(
        &mut self,
        _: &Entity<Form>,
        event: &FormTyped,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
        match &event.value {
            Some(value) => self.half_typed.insert(event.key.clone(), value.clone()),
            None => self.half_typed.remove(&event.key),
        };
    }

    pub(super) fn send_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (key, value) in mem::take(&mut self.half_typed) {
            self.change(&key, &value, window, cx);
        }
    }

    pub(super) fn rest(&mut self) -> impl FnOnce() + Send + 'static {
        for (key, value) in mem::take(&mut self.half_typed) {
            if let Some(write) = self.written(&key, &value) {
                self.writes.push(write);
            }
        }
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        let place = self.place.take();
        move || {
            writes.rest(source.as_ref());
            if let Some(place) = place {
                source.set_place(place);
            }
        }
    }
}
