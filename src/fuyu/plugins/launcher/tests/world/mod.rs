#![allow(dead_code)]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_search::source::{FakeSources, SearchSourceV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_base::blob::Id;
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_data::text::{FakeText, TextV1};
use fuyu_system_desktop::apps::{App, Apps, AppsV1, Installed, Launch, Source};
use fuyu_system_image::image::{Format, IconOf, Made};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use launcher::Launcher;
use launcher::icons::{Held, HeldV1, Pictures, PicturesV1};

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const MENU: &str = "C:/ProgramData/Microsoft/Windows/Start Menu/Programs";
pub const HOME: &str = "C:/Users/me";

#[derive(Default)]
pub struct Desk {
    pub installed: Mutex<Vec<Installed>>,
    pub launched: Mutex<Vec<String>>,
    pub refused: Mutex<BTreeSet<String>>,
}

impl Desk {
    pub fn set(&self, installed: Vec<Installed>) {
        *self.installed.lock().expect("installed") = installed;
    }

    pub fn launched(&self) -> Vec<String> {
        self.launched.lock().expect("launched").clone()
    }

    pub fn refuse(&self, path: &str) {
        self.refused.lock().expect("refused").insert(path.to_owned());
    }
}

impl Apps for Desk {
    fn front(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        Box::pin(std::future::ready(Ok(None)))
    }

    fn installed(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Installed>, Failure>> {
        let installed = self.installed.lock().expect("installed").clone();
        Box::pin(std::future::ready(Ok(installed)))
    }

    fn launch(&self, _: Caller, request: Launch) -> BoxFuture<'_, Result<(), Failure>> {
        let refused = self.refused.lock().expect("refused").contains(&request.path);
        if !refused {
            self.launched.lock().expect("launched").push(request.path);
        }
        let answer = if refused { Err(Failure::new(Failure::NOT_FOUND, "it is gone")) } else { Ok(()) };
        Box::pin(std::future::ready(answer))
    }
}

#[derive(Default)]
pub struct Painter {
    pub asked: Mutex<Vec<String>>,
    pub released: Mutex<Vec<u64>>,
}

impl Pictures for Painter {
    fn icon_of(&self, _: Caller, request: IconOf) -> BoxFuture<'_, Result<Made, Failure>> {
        let mut asked = self.asked.lock().expect("asked");
        asked.push(request.path);
        let made = Made { width: 64, height: 64, format: Format::Png, size: 1, blob: Some(asked.len() as u64), path: None, bytes: None };
        Box::pin(std::future::ready(Ok(made)))
    }
}

impl Held for Painter {
    fn release(&self, _: Caller, request: Id) -> BoxFuture<'_, Result<bool, Failure>> {
        self.released.lock().expect("released").push(request.id);
        Box::pin(std::future::ready(Ok(true)))
    }
}

#[derive(Default)]
pub struct World {
    pub desk: Arc<Desk>,
    pub fs: Arc<FakeFs>,
    pub text: Arc<FakeText>,
    pub island: Arc<FakeIsland>,
    pub search: Arc<FakeSources>,
    pub shell: Arc<FakeShellIntegration>,
    pub legacy: Arc<FakeLegacy>,
    pub painter: Arc<Painter>,
}

pub fn app(name: &str, folder: &str) -> Installed {
    let path = if folder.is_empty() { format!("{MENU}/{name}.lnk") } else { format!("{MENU}/{folder}/{name}.lnk") };
    Installed { name: name.into(), path, folder: folder.into(), source: Source::StartMenu, aliases: Vec::new() }
}

pub fn path(name: &str) -> String {
    app(name, "").path
}

pub fn page() -> Surface {
    Surface::page("main")
}

impl World {
    pub fn with(apps: Vec<Installed>) -> Self {
        let world = Self::default();
        world.desk.set(apps);
        world.fs.set_known(KnownDirs { home: Some(HOME.into()), ..KnownDirs::default() });
        world
    }

    pub fn fake(&self) -> Fake<Launcher> {
        self.without("")
    }

    pub fn without_apps(&self) -> Fake<Launcher> {
        self.without(fuyu_system_desktop::apps::SERVICE)
    }

    pub fn without(&self, service: &str) -> Fake<Launcher> {
        let mut fake = Fake::new().manifest(MANIFEST);
        if service != fuyu_system_desktop::apps::SERVICE {
            fake = fake.serve::<AppsV1>(self.desk.clone());
        }
        if service != fuyu_system_data::fs::SERVICE {
            fake = fake.serve::<FsV1>(self.fs.clone());
        }
        if service != fuyu_contracts_search::source::SERVICE {
            fake = fake.serve::<SearchSourceV1>(self.search.clone());
        }
        fake.serve::<TextV1>(self.text.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<PicturesV1>(self.painter.clone())
            .serve::<HeldV1>(self.painter.clone())
    }

    pub fn open(&self) -> Fake<Launcher> {
        let mut fake = self.fake().start();
        fake.show(&page());
        fake
    }
}

pub fn titles(fake: &mut Fake<Launcher>, list: &str) -> Vec<String> {
    let rows = fake.rows(&page(), list, 0, 1000);
    rows.iter().map(|row| row.title.iter().map(|span| span.text.as_str()).collect()).collect()
}

pub fn shows(fake: &mut Fake<Launcher>, surface: &Surface, words: &str) -> bool {
    serde_json::to_string(&fake.render(surface)).expect("tree").contains(words)
}
