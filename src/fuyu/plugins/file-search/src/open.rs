use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::{Stat, State};
use fuyu_system_integration::shell::{Open, Reveal};
use fuyu_system_machine::process::Run;

use crate::model::{is_full, native, on_network};
use crate::tools::Services;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Went {
    Opened,
    Revealed,
    Ask,
    Gone,
    Failed(String),
}

pub async fn reveal(services: Services, path: String) -> Went {
    if !is_full(&path) {
        return Went::Gone;
    }
    match services.shell.reveal(Caller::default(), Reveal { paths: vec![path] }).await {
        Ok(()) => Went::Revealed,
        Err(failure) if failure.code == Failure::NOT_FOUND => Went::Gone,
        Err(failure) => Went::Failed(failure.message),
    }
}

pub async fn open(services: Services, path: String, windows: bool, agreed: bool) -> Went {
    if !is_full(&path) {
        return Went::Gone;
    }
    match services.shell.open(Caller::default(), Open { target: path.clone() }).await {
        Ok(()) => Went::Opened,
        Err(failure) if failure.code == Failure::NOT_FOUND => Went::Gone,
        Err(failure) if failure.code == Failure::BAD_PARAMS => start(services, path, windows, agreed).await,
        Err(failure) => Went::Failed(failure.message),
    }
}

pub async fn launch(services: Services, path: String) -> Result<(), Failure> {
    let request = Run { program: "explorer.exe".to_owned(), args: vec![native(&path, true)], timeout_ms: Some(10_000), ..Run::default() };
    services.process.run(Caller::default(), request).await.map(drop)
}

async fn start(services: Services, path: String, windows: bool, agreed: bool) -> Went {
    let there = services.fs.stat(Caller::default(), Stat { paths: vec![path.clone()] }).await.unwrap_or_default();
    if there.first().is_some_and(|status| status.state == State::Missing) {
        return Went::Gone;
    }
    let remote = on_network(&path) || there.first().is_some_and(|status| status.remote);
    if remote && !agreed {
        return Went::Ask;
    }
    let program = if windows { "explorer.exe" } else { "open" };
    let request = Run { program: program.to_owned(), args: vec![native(&path, windows)], timeout_ms: Some(10_000), ..Run::default() };
    match services.process.run(Caller::default(), request).await {
        Ok(_) => Went::Opened,
        Err(failure) => Went::Failed(failure.message),
    }
}
