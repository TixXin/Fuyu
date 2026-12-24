use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_integration::shell::{Open, Reveal};

use crate::model::is_full;
use crate::tools::Services;

const INVALID: &str = "invalid";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Went {
    Opened,
    Revealed,
    Program,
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

pub async fn open(services: Services, path: String) -> Went {
    if !is_full(&path) {
        return Went::Gone;
    }
    match services.shell.open(Caller::default(), Open { target: path.clone() }).await {
        Ok(()) => Went::Opened,
        Err(failure) if failure.code == Failure::NOT_FOUND => Went::Gone,
        Err(failure) if failure.code == INVALID => match reveal(services, path).await {
            Went::Revealed => Went::Program,
            other => other,
        },
        Err(failure) => Went::Failed(failure.message),
    }
}
