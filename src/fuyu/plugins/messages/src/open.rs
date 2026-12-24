use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_system_desktop::apps::{Apps, Installed, Launch};
use fuyu_system_desktop::windows::{Focus, Window, Windows};
use fuyu_system_integration::shell::{Open, ShellIntegration};
use fuyu_system_machine::process::Process;

use crate::source::{Picked, Spec, owned};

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

pub struct Ways {
    pub windows: Arc<dyn Windows>,
    pub apps: Arc<dyn Apps>,
    pub process: Arc<dyn Process>,
    pub shell: Arc<dyn ShellIntegration>,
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
        let installed = ways
            .apps
            .installed(Caller::default(), ())
            .await
            .unwrap_or_default();
        if let Some(found) = installed.iter().find(|one| self.is_installed(one))
            && ways
                .apps
                .launch(
                    Caller::default(),
                    Launch {
                        path: found.path.clone(),
                    },
                )
                .await
                .is_ok()
        {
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
        Outcome::NotFound
    }
}
