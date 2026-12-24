use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Movable};
use fuyu_system_base::timer::{Timer, TimerV1};
use fuyu_system_data::fs::{At, Fs, FsV1, Kind, KnownDirs, Stat, State, Status};
use fuyu_system_data::scan::{Scan, ScanV1};
use fuyu_system_integration::shell::{ShellIntegration, ShellIntegrationV1};
use fuyu_system_machine::process::{Process, ProcessV1, Which};

use crate::model::{is_full, normalize_path};

const EVERYTHING_FOLDERS: [&str; 3] = ["Everything", "Everything 1.5a", "Everything 1.5"];
const EVERYTHING_NAMES: [&str; 2] = ["Everything.exe", "Everything64.exe"];
const ES_NAMES: [&str; 1] = ["es.exe"];
const PACKAGE: &str = "voidtools.everything.cli";

#[derive(Clone)]
pub struct Services {
    pub fs: Arc<dyn Fs>,
    pub scan: Arc<dyn Scan>,
    pub process: Arc<dyn Process>,
    pub shell: Arc<dyn ShellIntegration>,
    pub timer: Arc<dyn Timer>,
}

impl Services {
    pub fn of<A: Movable + 'static>(cx: &Cx<A>) -> Self {
        Self {
            fs: cx.service::<FsV1>(),
            scan: cx.service::<ScanV1>(),
            process: cx.service::<ProcessV1>(),
            shell: cx.service::<ShellIntegrationV1>(),
            timer: cx.service::<TimerV1>(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Wanted {
    pub everything: String,
    pub es: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tool {
    pub path: Option<String>,
    pub custom_missing: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tools {
    pub everything: Tool,
    pub es: Tool,
    pub es_found: Vec<String>,
}

fn custom(typed: &str, names: &[&str]) -> Vec<String> {
    let path = normalize_path(typed);
    if !is_full(&path) {
        return Vec::new();
    }
    if path.to_lowercase().ends_with(".exe") {
        return vec![path];
    }
    names.iter().map(|name| format!("{path}/{name}")).collect()
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

pub async fn known(services: &Services) -> KnownDirs {
    services.fs.known_dirs(Caller::default(), ()).await.unwrap_or_default()
}

fn roots(known: &KnownDirs) -> Vec<String> {
    let home = known.home.as_deref().and_then(|home| home.get(..2)).filter(|drive| drive.ends_with(':'));
    let mut drives = vec![home.unwrap_or("C:")];
    if !drives[0].eq_ignore_ascii_case("C:") {
        drives.push("C:");
    }
    let programs = drives.into_iter().flat_map(|drive| [format!("{drive}/Program Files"), format!("{drive}/Program Files (x86)")]);
    let own = known.local_data.iter().map(|data| format!("{}/Programs", normalize_path(data)));
    programs.chain(own).collect()
}

async fn packages(services: &Services, data: &str) -> Vec<String> {
    let folder = format!("{data}/Microsoft/WinGet/Packages");
    let listed = services.fs.list(Caller::default(), At { path: folder.clone() }).await.unwrap_or_default();
    let mut names: Vec<String> = listed.entries.into_iter().map(|entry| entry.name).filter(|name| name.to_lowercase().starts_with(PACKAGE)).collect();
    names.sort();
    names.into_iter().map(|name| format!("{folder}/{name}/es.exe")).collect()
}

fn is_file(status: &Status) -> bool {
    status.state == State::Present && status.kind != Some(Kind::Dir)
}

pub async fn discover(services: &Services, wanted: &Wanted) -> Tools {
    let known = known(services).await;
    let data = known.local_data.as_deref().map(normalize_path);
    let custom_everything = custom(&wanted.everything, &EVERYTHING_NAMES);
    let custom_es = custom(&wanted.es, &ES_NAMES);
    let auto_everything: Vec<String> = roots(&known)
        .into_iter()
        .flat_map(|root| EVERYTHING_FOLDERS.iter().flat_map(move |folder| EVERYTHING_NAMES.map(|name| format!("{root}/{folder}/{name}"))))
        .collect();
    let mut installed: Vec<String> = data.iter().map(|data| format!("{data}/Microsoft/WinGet/Links/es.exe")).collect();
    if let Some(data) = &data {
        installed.extend(packages(services, data).await);
    }
    let everything: Vec<&String> = custom_everything.iter().chain(&auto_everything).collect();
    let siblings: Vec<String> = everything.iter().map(|exe| format!("{}/es.exe", folder_of(exe))).collect();
    let paths: Vec<String> = everything.iter().copied().chain(&siblings).chain(&custom_es).chain(&installed).cloned().collect();
    let found = services.fs.stat(Caller::default(), Stat { paths: paths.clone() }).await.unwrap_or_default();
    let present: Vec<&String> = paths.iter().zip(&found).filter(|(_, status)| is_file(status)).map(|(path, _)| path).collect();
    let first = |among: &[String]| among.iter().find(|path| present.contains(path)).cloned();

    let own_everything = first(&custom_everything);
    let chosen_everything = own_everything.clone().or_else(|| first(&auto_everything));
    let own_es = first(&custom_es);
    let beside = chosen_everything.as_deref().map(|exe| format!("{}/es.exe", folder_of(exe)));
    let auto_es: Vec<String> = beside.into_iter().chain(installed).filter(|path| present.contains(&path)).collect();
    let mut es_found: Vec<String> = Vec::new();
    for path in own_es.iter().chain(&auto_es) {
        if !es_found.contains(path) {
            es_found.push(path.clone());
        }
    }
    let on_path = services.process.which(Caller::default(), Which { name: "es.exe".into() }).await.ok().flatten();
    Tools {
        everything: Tool { custom_missing: !wanted.everything.trim().is_empty() && own_everything.is_none(), path: chosen_everything },
        es: Tool { custom_missing: !wanted.es.trim().is_empty() && own_es.is_none(), path: es_found.first().cloned().or(on_path) },
        es_found,
    }
}
