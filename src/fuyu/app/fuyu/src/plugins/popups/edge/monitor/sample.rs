use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use app_kernel::Kernel;
use app_shell_core::place::Rect;
use fuyu_api::Caller;
use fuyu_system_capture::screen::{Displays, ScreenV1};

use super::selected;

#[derive(Clone, Default)]
pub(super) struct Samples(Arc<Mutex<History>>);

#[derive(Default)]
struct History {
    next: u64,
    latest: Sample,
}

#[derive(Default)]
pub(super) struct Sample {
    number: u64,
    all: Option<Displays>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) display: Option<String>,
    pub(super) area: Option<Rect>,
    number: u64,
}

impl Sample {
    pub(super) async fn read(kernel: &Kernel, number: u64) -> Self {
        let all = kernel.service::<ScreenV1>().displays(Caller::new(), ()).await.ok();
        Self { number, all }
    }
}

impl Samples {
    fn history(&self) -> MutexGuard<'_, History> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn begin(&self) -> u64 {
        let mut history = self.history();
        history.next += 1;
        history.next
    }

    pub(super) fn changed(&self, all: Displays) {
        let mut history = self.history();
        history.next += 1;
        history.latest = Sample { number: history.next, all: Some(all) };
    }

    pub(super) fn finish(&self, read: Sample) {
        let mut history = self.history();
        if read.number > history.latest.number {
            history.latest = read;
        }
    }

    pub(super) fn select(&self, display: Option<String>) -> Selection {
        let history = self.history();
        let latest = &history.latest;
        let area = display.as_deref().and_then(|id| selected(latest.all.as_ref()?, id));
        Selection { display, area, number: latest.number }
    }
}
