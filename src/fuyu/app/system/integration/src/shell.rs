use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
};

use app_system_base::{
    Error, Result,
    path::to_slash,
    store::{self, Loaded},
    subscription::Subscription,
    trace::{Tracer, What, record},
};

use crate::{
    open::{Folder, Launcher, gather, name_of, parse},
    osd::{Candidate, Osd, Record, STATE_FILE, Slip, record_of},
};

pub struct Setup {
    pub data_dir: PathBuf,
    pub launcher: Arc<dyn Launcher>,
    pub trace: Tracer,
    pub osd: Option<Arc<dyn Osd>>,
}

#[derive(Default)]
struct State {
    holders: BTreeSet<String>,
    records: Vec<Record>,
}

struct Inner {
    file: PathBuf,
    launcher: Arc<dyn Launcher>,
    trace: Tracer,
    osd: Option<Arc<dyn Osd>>,
    watch: Mutex<Option<Subscription>>,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Shell {
    pub(crate) associations: Option<Arc<crate::associations::Associations>>,
    inner: Arc<Inner>,
}

impl Shell {
    pub fn new(setup: Setup) -> Self {
        let inner = Inner {
            file: setup.data_dir.join(STATE_FILE),
            launcher: setup.launcher,
            trace: setup.trace,
            osd: setup.osd,
            watch: Mutex::default(),
            state: Mutex::default(),
        };
        inner.recover();
        Self {
            inner: Arc::new(inner),
            associations: None,
        }
    }

    #[cfg(windows)]
    pub fn system(
        data_dir: PathBuf,
        trace: Tracer,
        messages: Arc<app_system_base::window::Messages>,
    ) -> Self {
        Self::new(Setup {
            data_dir,
            trace,
            launcher: Arc::new(crate::open::System),
            osd: Some(Arc::new(crate::osd::win::Flyouts::new(messages))),
        })
    }

    #[cfg(not(windows))]
    pub fn system(data_dir: PathBuf, trace: Tracer) -> Self {
        Self::new(Setup {
            data_dir,
            trace,
            launcher: Arc::new(crate::open::System),
            osd: None,
        })
    }

    pub fn open(&self, owner: &str, target: &str) -> Result<()> {
        let parsed = parse(target)?;
        self.inner.launcher.launch(&parsed)?;
        record(&self.inner.trace, owner, What::Program, name_of(&parsed));
        Ok(())
    }

    pub fn reveal(&self, owner: &str, paths: &[String]) -> Result<()> {
        let folders = gather(paths)?;
        self.inner.launcher.reveal(&folders)?;
        for path in folders.iter().flat_map(Folder::shown) {
            record(&self.inner.trace, owner, What::Program, to_slash(path));
        }
        Ok(())
    }

    pub fn hide_system_osd(&self, owner: &str, hidden: bool) -> Result<()> {
        if !hidden {
            self.release(owner);
            return Ok(());
        }
        let inner = &self.inner;
        let Some(osd) = &inner.osd else {
            return Err(Error::unsupported(
                "only Windows can hide its volume flyout",
            ));
        };
        let mut watch = lock(&inner.watch);
        {
            let mut state = lock(&inner.state);
            if !state.holders.insert(owner.to_owned()) || watch.is_some() {
                return Ok(());
            }
            if let Err(error) = inner.write(&state) {
                state.holders.clear();
                return Err(error);
            }
        }
        for window in osd.find() {
            inner.suppress(&window);
        }
        let weak: Weak<Inner> = Arc::downgrade(inner);
        let watching = osd.watch(Box::new(move |hwnd| {
            if let Some(inner) = weak.upgrade()
                && let Some(window) = inner.osd.as_ref().and_then(|osd| osd.inspect(hwnd))
            {
                inner.suppress(&window);
            }
        }));
        match watching {
            Ok(subscription) => {
                *watch = Some(subscription);
                Ok(())
            }
            Err(error) => {
                lock(&inner.state).holders.clear();
                inner.give_back();
                Err(error)
            }
        }
    }

    pub fn level_changed(&self) {
        let Some(osd) = &self.inner.osd else {
            return;
        };
        if lock(&self.inner.state).holders.is_empty() {
            return;
        }
        for window in osd.find() {
            self.inner.suppress(&window);
        }
    }

    pub fn is_hiding(&self) -> bool {
        !lock(&self.inner.state).holders.is_empty()
    }

    pub fn release(&self, owner: &str) {
        let mut watch = lock(&self.inner.watch);
        {
            let mut state = lock(&self.inner.state);
            if !state.holders.remove(owner) || !state.holders.is_empty() {
                return;
            }
        }
        drop(watch.take());
        self.inner.give_back();
    }

    pub fn restore_all(&self) {
        let mut watch = lock(&self.inner.watch);
        let held = {
            let mut state = lock(&self.inner.state);
            let held = !state.holders.is_empty();
            state.holders.clear();
            held
        };
        drop(watch.take());
        if held {
            self.inner.give_back();
        }
    }
}

impl Inner {
    fn suppress(&self, window: &Candidate) {
        let Some(osd) = &self.osd else {
            return;
        };
        let Some(record) = record_of(window) else {
            return;
        };
        let mut state = lock(&self.state);
        if state.holders.is_empty() {
            return;
        }
        let known = state
            .records
            .iter()
            .position(|held| held.hwnd == record.hwnd && held.pid == record.pid);
        let changed = match known {
            Some(at) if state.records[at] == record => false,
            Some(at) => {
                state.records[at] = record.clone();
                true
            }
            None => {
                state.records.push(record.clone());
                true
            }
        };
        if changed && self.write(&state).is_err() {
            state.records.retain(|held| held != &record);
            return;
        }
        osd.hide(&record);
    }

    fn write(&self, state: &State) -> Result<()> {
        let slip = Slip {
            active: !state.holders.is_empty(),
            records: state.records.clone(),
        };
        store::save(&self.file, &slip)
    }

    fn give_back(&self) {
        let Some(osd) = &self.osd else {
            return;
        };
        let mut state = lock(&self.state);
        for record in std::mem::take(&mut state.records) {
            if osd.verify(&record) {
                osd.restore(&record);
            }
        }
        osd.restore_orphans();
        let _ = self.write(&state);
    }

    fn recover(&self) {
        let Some(osd) = &self.osd else {
            return;
        };
        let slip = match store::load::<Slip>(&self.file) {
            Loaded::Ready(slip) | Loaded::Restored(slip) => slip,
            Loaded::Damaged => Slip {
                active: true,
                records: Vec::new(),
            },
            Loaded::Missing | Loaded::Unreadable(_) => return,
        };
        if !slip.active && slip.records.is_empty() {
            return;
        }
        for record in &slip.records {
            if osd.verify(record) {
                osd.restore(record);
            }
        }
        osd.restore_orphans();
        let _ = self.write(&State::default());
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if !lock(&self.state).holders.is_empty() {
            lock(&self.state).holders.clear();
            self.give_back();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
