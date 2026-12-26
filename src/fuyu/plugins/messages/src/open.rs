use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_desktop::apps::{Installed, Launch};
use fuyu_system_desktop::windows::{Focus, Window};
use fuyu_system_integration::shell::Open;

use crate::source::{Picked, Spec, owned};
use crate::uses::{Apps, Process, Shell, Windows};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Opened,
    InTray,
    NotFound,
}

pub struct Target {
    programs: Vec<String>,
    names: Vec<String>,
    app_id: Option<String>,
    protocol: Option<&'static str>,
    hides_in_tray: bool,
}

#[derive(Clone, Default)]
pub struct Programs(Arc<Mutex<Kept>>);

#[derive(Default)]
struct Kept {
    changes: u64,
    list: Option<Arc<Vec<Installed>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    Done,
    Refused,
    Missing,
}

impl Programs {
    pub fn forget(&self) {
        let mut kept = self.kept();
        kept.changes += 1;
        kept.list = None;
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn known(&self) -> Option<Arc<Vec<Installed>>> {
        self.kept().list.clone()
    }

    async fn ask(&self, apps: &dyn Apps) -> Arc<Vec<Installed>> {
        let changes = self.kept().changes;
        let Ok(found) = apps.installed(Caller::default(), ()).await else {
            return Arc::default();
        };
        let found = Arc::new(found);
        let mut kept = self.kept();
        if kept.changes == changes {
            kept.list = Some(Arc::clone(&found));
        }
        found
    }
}

pub struct Ways {
    pub programs: Programs,
    pub windows: Arc<dyn Windows>,
    pub apps: Arc<dyn Apps>,
    pub process: Arc<dyn Process>,
    pub shell: Arc<dyn Shell>,
}

impl Target {
    pub fn of_spec(spec: &'static Spec, mac: bool) -> Self {
        Self {
            programs: owned(if mac { spec.names } else { spec.exes }),
            names: owned(spec.names),
            app_id: None,
            protocol: (!spec.protocol.is_empty()).then_some(spec.protocol),
            hides_in_tray: spec.hides_in_tray && !mac,
        }
    }

    pub fn of_picked(picked: &Picked) -> Self {
        Self {
            programs: vec![picked.name.clone()],
            names: vec![picked.name.clone()],
            app_id: Some(picked.id.to_lowercase()),
            protocol: None,
            hides_in_tray: false,
        }
    }

    fn is_window(&self, window: &Window) -> bool {
        window
            .app
            .as_ref()
            .is_some_and(|app| app.is_one_of(&self.programs))
    }

    fn is_installed(&self, installed: &Installed) -> bool {
        let same = |name: &String| {
            self.names
                .iter()
                .any(|known| known.to_lowercase() == name.to_lowercase())
        };
        let by_id = |id: &String| {
            let path = installed.path.to_lowercase();
            path.strip_prefix("shell:appsfolder\\")
                .is_some_and(|app| app == id)
        };
        self.app_id.as_ref().is_some_and(by_id)
            || same(&installed.name)
            || installed.aliases.iter().any(same)
    }

    pub async fn open(self, ways: Ways) -> Outcome {
        let windows = ways
            .windows
            .list(Caller::default(), ())
            .await
            .unwrap_or_default();
        if let Some(window) = windows.iter().find(|window| self.is_window(window))
            && ways
                .windows
                .focus(Caller::default(), Focus { id: window.id })
                .await
                .is_ok()
        {
            return Outcome::Opened;
        }
        if self.hides_in_tray {
            let running = ways
                .process
                .list(Caller::default(), ())
                .await
                .unwrap_or_default();
            if running.iter().any(|one| {
                self.programs
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&one.name))
            }) {
                return Outcome::InTray;
            }
        }
        let known = ways.programs.known();
        let is_old = known.is_some();
        let installed = match known {
            Some(known) => known,
            None => ways.programs.ask(ways.apps.as_ref()).await,
        };
        let started = self.start(&installed, ways.apps.as_ref()).await;
        if started == Start::Done {
            return Outcome::Opened;
        }
        if let Some(protocol) = self.protocol
            && ways
                .shell
                .open(
                    Caller::default(),
                    Open {
                        target: protocol.to_owned(),
                    },
                )
                .await
                .is_ok()
        {
            return Outcome::Opened;
        }
        if is_old && started == Start::Missing {
            let installed = ways.programs.ask(ways.apps.as_ref()).await;
            if self.start(&installed, ways.apps.as_ref()).await == Start::Done {
                return Outcome::Opened;
            }
        }
        Outcome::NotFound
    }

    async fn start(&self, installed: &[Installed], apps: &dyn Apps) -> Start {
        let Some(found) = installed.iter().find(|one| self.is_installed(one)) else {
            return Start::Missing;
        };
        let path = found.path.clone();
        match apps.launch(Caller::default(), Launch { path }).await {
            Ok(()) => Start::Done,
            Err(failure) if failure.is(Failure::NOT_FOUND) => Start::Missing,
            Err(_) => Start::Refused,
        }
    }
}
