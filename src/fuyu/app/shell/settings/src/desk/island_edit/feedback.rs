use std::sync::{Arc, Mutex, PoisonError};

use app_kit::Lang;
use tokio::sync::watch;

use super::IslandError;

pub(crate) struct Failure {
    pub(crate) key: String,
    pub(crate) title: [String; 2],
    pub(crate) error: IslandError,
}

impl Failure {
    pub(crate) fn message(&self, lang: Lang) -> String {
        let [zh, en] = &self.title;
        let (title, reason) = match (&self.error, lang) {
            (IslandError::Conflict, Lang::Zh) => (zh, "改动有冲突，请核对当前值"),
            (IslandError::Conflict, Lang::En) => (en, "Conflicting changes. Check the current value."),
            (IslandError::Invalid, Lang::Zh) => (zh, "设置值无效，已保留原值"),
            (IslandError::Invalid, Lang::En) => (en, "Invalid setting. The original value was kept."),
            (IslandError::Unavailable, Lang::Zh) => (zh, "当前无法单独保存此项"),
            (IslandError::Unavailable, Lang::En) => (en, "Saving this setting separately is unavailable."),
            (IslandError::WriteFailed, Lang::Zh) => (zh, "写入失败，已保留原值"),
            (IslandError::WriteFailed, Lang::En) => (en, "Write failed. The original value was kept."),
            (IslandError::Other(why), _) => return why.clone(),
        };
        format!("{title} · {reason}")
    }
}

#[derive(Clone)]
pub struct IslandFailures {
    pending: Arc<Mutex<Vec<Failure>>>,
    changed: watch::Sender<()>,
}

impl Default for IslandFailures {
    fn default() -> Self {
        Self { pending: Arc::default(), changed: watch::channel(()).0 }
    }
}

impl IslandFailures {
    pub(crate) fn subscribe(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    pub(crate) fn publish(&self, failures: Vec<Failure>) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        for failure in failures {
            pending.retain(|old| old.key != failure.key);
            pending.push(failure);
        }
        drop(pending);
        self.changed.send_replace(());
    }

    pub(crate) fn take(&self) -> Vec<Failure> {
        std::mem::take(&mut *self.pending.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
