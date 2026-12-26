use std::sync::Arc;

use fuyu_contracts_island::{Open, Settings};
use fuyu_contracts_search::source::Ran;
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_data::fs::{Stat, Status};
use fuyu_system_desktop::apps::Launch;

use crate::model::{askable, in_temp, key, note, on_network};
use crate::quick::{Item, Target, Way, is_program, ways};
use crate::services::{Apps, AppsV1, Fs, FsV1, IslandV1, SearchSourceV1, ShellIntegration, ShellIntegrationV1};
use crate::{Act, INPUT, Launcher, Notice, PAGE, WIDGET};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    App(String),
    Builtin(Target),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Page,
    Widget,
    Search(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub what: String,
    pub origin: Origin,
}

pub(crate) async fn look(fs: Arc<dyn Fs>, paths: Vec<String>) -> Result<Vec<Status>, Failure> {
    fs.stat(Caller::default(), Stat { paths }).await
}

fn leads_into_temp(found: Option<&Status>) -> bool {
    found.and_then(|status| status.real.as_deref()).is_some_and(in_temp)
}

struct Hands {
    apps: Arc<dyn Apps>,
    shell: Arc<dyn ShellIntegration>,
    fs: Arc<dyn Fs>,
}

impl Hands {
    async fn open(&self, way: Way) -> Result<(), Failure> {
        match way {
            Way::Program(path) => {
                if path.starts_with("shell:") {
                    let installed = self.apps.installed(Caller::default(), ()).await?;
                    if !installed.iter().any(|app| key(&app.path) == key(path)) {
                        return Err(Failure::new(Failure::NOT_FOUND, "that program is not installed"));
                    }
                }
                self.apps.launch(Caller::default(), Launch { path: path.to_owned() }).await
            }
            Way::Address(target) => {
                self.shell.open(Caller::default(), fuyu_system_integration::shell::Open { target: target.to_owned() }).await
            }
            Way::Home => {
                let home = self.fs.known_dirs(Caller::default(), ()).await?.home;
                let Some(target) = home else {
                    return Err(Failure::new(Failure::NOT_FOUND, "there is no home folder"));
                };
                self.shell.open(Caller::default(), fuyu_system_integration::shell::Open { target }).await
            }
        }
    }

    async fn any(&self, ways: Vec<Way>) -> Result<(), Failure> {
        let mut last = Failure::new(Failure::NOT_FOUND, "there is nothing to open it with");
        for way in ways {
            match self.open(way).await {
                Ok(()) => return Ok(()),
                Err(failure) => last = failure,
            }
        }
        Err(last)
    }
}

impl Launcher {
    pub(crate) fn start_app(&mut self, what: Start, origin: Origin, cx: &mut Cx<Act>) {
        self.judge(what, origin, false, cx);
    }

    fn judge(&mut self, what: Start, origin: Origin, tile: bool, cx: &mut Cx<Act>) {
        self.screen.notice = None;
        self.screen.asking = None;
        let Start::App(path) = what else {
            self.go(what, origin, cx);
            return;
        };
        let allowed = self.network.contains(&key(&path));
        let Some(full) = askable(&path).filter(|_| tile || !allowed) else {
            let remote = on_network(&path);
            self.decide(path, origin, remote, cx);
            return;
        };
        let work = look(cx.service::<FsV1>(), vec![full]);
        cx.run(work, move |found| Act::Looked(path, origin, tile, found.ok().and_then(|mut all| all.pop())));
    }

    pub(crate) fn looked(&mut self, path: String, origin: Origin, tile: bool, found: Option<Status>, cx: &mut Cx<Act>) {
        if tile && leads_into_temp(found.as_ref()) {
            self.screen.notice = Some(Notice::Temporary);
            return;
        }
        self.decide(path, origin, found.is_some_and(|status| status.remote), cx);
    }

    fn decide(&mut self, path: String, origin: Origin, remote: bool, cx: &mut Cx<Act>) {
        if !remote || self.network.contains(&key(&path)) {
            self.go(Start::App(path), origin, cx);
            return;
        }
        let shown_on = match origin {
            Origin::Page => Origin::Page,
            Origin::Widget => {
                let island = cx.service::<IslandV1>();
                cx.run(async move { island.open(Caller::default(), Open { page: PAGE.to_owned() }).await }, Act::Done);
                Origin::Page
            }
            Origin::Search(run) => {
                self.tell(Ran { run, page: PAGE.into(), ..Ran::default() }, cx);
                Origin::Page
            }
        };
        self.screen.asking = Some(Asking { what: path, origin: shown_on });
    }

    pub(crate) fn keep(&mut self, path: &str, cx: &mut Cx<Act>) {
        if !is_program(path, cx.system()) {
            self.screen.notice = Some(Notice::NotProgram);
            return;
        }
        if in_temp(path) {
            self.screen.notice = Some(Notice::Temporary);
            return;
        }
        let Some(full) = askable(path) else {
            self.put_in(path, cx);
            return;
        };
        let path = path.to_owned();
        let work = look(cx.service::<FsV1>(), vec![full]);
        cx.run(work, move |found| Act::Judged(path, found.ok().and_then(|mut all| all.pop())));
    }

    pub(crate) fn judged(&mut self, path: &str, found: Option<Status>, cx: &mut Cx<Act>) {
        if leads_into_temp(found.as_ref()) {
            self.screen.notice = Some(Notice::Temporary);
            return;
        }
        self.put_in(path, cx);
    }

    fn go(&mut self, what: Start, origin: Origin, cx: &mut Cx<Act>) {
        let hands = Hands { apps: cx.service::<AppsV1>(), shell: cx.service::<ShellIntegrationV1>(), fs: cx.service::<FsV1>() };
        let ways = match &what {
            Start::App(_) => Vec::new(),
            Start::Builtin(target) => ways(*target, cx.system()),
        };
        let path = match &what {
            Start::App(path) => Some(path.clone()),
            Start::Builtin(_) => None,
        };
        let work = async move {
            match path {
                Some(path) => hands.apps.launch(Caller::default(), Launch { path }).await,
                None => hands.any(ways).await,
            }
        };
        cx.run(work, move |done| Act::Launched(what, origin, done));
    }

    pub(crate) fn press(&mut self, tile: &str, cx: &mut Cx<Act>) {
        let origin = if cx.surface().is_some_and(|surface| surface.id == WIDGET) { Origin::Widget } else { Origin::Page };
        let Some(item) = self.items().into_iter().find(|item| item.key() == tile) else { return };
        let what = match item {
            Item::Builtin { builtin } => Start::Builtin(builtin),
            Item::App { path, .. } if in_temp(&path) => {
                self.screen.notice = Some(Notice::Temporary);
                return;
            }
            Item::App { path, .. } => Start::App(path),
        };
        self.judge(what, origin, true, cx);
    }

    pub(crate) fn allow(&mut self, cx: &mut Cx<Act>) {
        let Some(asking) = self.screen.asking.take() else { return };
        self.network.insert(key(&asking.what));
        self.go(Start::App(asking.what), asking.origin, cx);
        self.fetch_icons(cx);
    }

    pub(crate) fn launched(&mut self, what: Start, origin: Origin, done: Result<(), Failure>, cx: &mut Cx<Act>) {
        if let Origin::Search(run) = origin {
            let problem = done.as_ref().err().map(|failure| cx.tf("notice.failed", &[("why", &failure.message)]));
            self.tell(Ran { run, problem, ..Ran::default() }, cx);
        }
        if let Err(failure) = done {
            self.screen.notice = Some(Notice::Failed(failure.message));
            return;
        }
        if let Start::App(path) = what
            && cx.setting::<bool>("recordRecent")
        {
            note(&mut self.usage, &path, cx.now_ms(), Self::limit(cx));
        }
        if origin != Origin::Page {
            return;
        }
        if !self.screen.query.is_empty() {
            cx.edit(&crate::page_surface(), INPUT, Edit::Clear);
            self.screen.query.clear();
        }
        if cx.setting::<bool>("autoCollapse") {
            let island = cx.service::<IslandV1>();
            cx.send(async move { island.close(Caller::default(), ()).await });
        }
        self.fetch_icons(cx);
    }

    pub(crate) fn tell(&mut self, ran: Ran, cx: &mut Cx<Act>) {
        let search = cx.service::<SearchSourceV1>();
        cx.send(async move { search.ran(Caller::default(), ran).await.map(drop) });
    }

    pub(crate) fn open_settings(&mut self, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        cx.run(async move { island.settings(Caller::default(), Settings::default()).await }, Act::Done);
    }
}
