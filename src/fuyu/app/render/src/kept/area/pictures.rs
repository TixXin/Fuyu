use std::{cell::Cell, rc::Rc};

use app_kit::{image::Trouble, textarea::KeepPicture};
use fuyu_view::{Action, Textarea};
use gpui::{EntityId, SharedString, Task};
use serde_json::Value;

use crate::at::Keeps;

#[derive(Default)]
pub(super) struct Pictures {
    revision: u64,
    receiver: Option<Rc<Receiver>>,
}

struct Receiver {
    action: Action,
    keeps: Keeps,
    prefix: String,
    jobs: Rc<()>,
    ready: Cell<usize>,
}

impl Pictures {
    pub(super) fn bind(&mut self, entity: EntityId, made: &Textarea, keeps: Option<Keeps>) -> bool {
        let keeps = keeps.filter(|_| !made.disabled && made.pictures > 0 && !made.on_pictures.is_empty());
        match (&self.receiver, &keeps) {
            (Some(old), Some(keeps)) if old.action == made.on_pictures && Rc::ptr_eq(&old.keeps, keeps) => return false,
            (None, None) => return false,
            _ => {}
        }
        self.revision += 1;
        self.receiver = keeps.map(|keeps| Rc::new(Receiver {
            action: made.on_pictures.clone(),
            keeps,
            prefix: format!("{entity}:{}:", self.revision),
            jobs: Rc::new(()),
            ready: Cell::new(0),
        }));
        true
    }

    pub(super) fn clear(&self) {
        if let Some(receiver) = &self.receiver {
            receiver.ready.set(0);
        }
    }

    pub(super) fn may_be_waiting(&self) -> bool {
        self.receiver.as_ref().is_some_and(|receiver| Rc::weak_count(&receiver.jobs) > 0 || receiver.ready.get() > 0)
    }

    pub(super) fn giving(&self) -> Option<KeepPicture> {
        let target = Rc::downgrade(self.receiver.as_ref()?);
        Some(Rc::new(move |pasted, cx| {
            let Some(receiver) = target.upgrade() else { return Task::ready(Err(Trouble::Blocked)) };
            let kept = (receiver.keeps)(pasted, cx);
            let job = Rc::downgrade(&receiver.jobs);
            let target = target.clone();
            cx.spawn(async move |_| {
                let id = kept.await?;
                let receiver = target.upgrade().ok_or(Trouble::Blocked)?;
                receiver.ready.set(receiver.ready.get() + 1);
                drop(job);
                Ok(format!("{}{id}", receiver.prefix).into())
            })
        }))
    }

    pub(super) fn take(&self, ids: &[SharedString]) -> Option<(&Action, Value)> {
        let receiver = self.receiver.as_ref()?;
        if ids.is_empty() || ids.len() > receiver.ready.get() {
            return None;
        }
        let ids = ids.iter().map(|id| {
            let id = id.strip_prefix(&receiver.prefix)?.parse::<u64>().ok()?;
            Some(Value::from(id))
        }).collect::<Option<Vec<_>>>()?;
        receiver.ready.set(receiver.ready.get() - ids.len());
        Some((&receiver.action, Value::Array(ids)))
    }
}
