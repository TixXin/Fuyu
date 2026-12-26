use std::sync::Arc;

use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_data::fs::{At, Kind, Stat, State as FsState};

use crate::{
    config::{
        CONFIG_FILE, DEVICE_FILE, ENCRYPTED_TARGETS_FILE, LAN_PEERS_FILE, STATE_DIR,
    },
    services::{Fs, Legacy, Pace, Timer},
    store::{LoadProblem, read_bytes_chunked, write_bytes_atomic},
};

const TOP_FILES: [&str; 4] = [
    CONFIG_FILE,
    DEVICE_FILE,
    ENCRYPTED_TARGETS_FILE,
    LAN_PEERS_FILE,
];

const SHARED_STATE_FILES: [&str; 5] = [
    "state.json",
    "todos.json",
    "snippets.json",
    "links.json",
    "plugin-secrets-stamps.json",
];

async fn file_present(fs: &dyn Fs, path: &str) -> Result<bool, String> {
    let statuses = fs
        .stat(
            Caller::default(),
            Stat {
                paths: vec![path.to_owned()],
            },
        )
        .await
        .map_err(|e| e.message)?;
    Ok(statuses
        .first()
        .is_some_and(|st| st.state == FsState::Present))
}

async fn resolve_old_dir(fs: &dyn Fs, legacy: &dyn Legacy) -> Result<Option<String>, String> {
    let home = legacy
        .home(Caller::default(), ())
        .await
        .map_err(|e| e.message)?;
    if let Some(path) = home.path {
        let clean = path.trim().replace('\\', "/");
        let clean = clean.trim_end_matches('/').to_owned();
        if !clean.is_empty() {
            return Ok(Some(clean));
        }
    }
    let known = fs
        .known_dirs(Caller::default(), ())
        .await
        .map_err(|e| e.message)?;
    if let Some(cfg) = known.config {
        let candidate = format!(
            "{}/com.tixxin.fuyu",
            cfg.trim().replace('\\', "/").trim_end_matches('/')
        );
        let statuses = fs
            .stat(
                Caller::default(),
                Stat {
                    paths: vec![candidate.clone()],
                },
            )
            .await
            .map_err(|e| e.message)?;
        if statuses
            .first()
            .is_some_and(|st| st.state == FsState::Present && st.kind == Some(Kind::Dir))
        {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

async fn copy_if_absent(
    fs: &dyn Fs,
    src: &str,
    dst: &str,
    pace: &mut Pace,
) -> Result<(), String> {
    if file_present(fs, dst).await? {
        return Ok(());
    }
    match read_bytes_chunked(fs, src, Some(pace)).await {
        Ok(Some(bytes)) => write_bytes_atomic(fs, dst, &bytes, Some(pace))
            .await
            .map_err(|e| e.message),
        Ok(None) | Err(LoadProblem::TooLarge(_)) | Err(LoadProblem::Damaged(_)) => Ok(()),
        Err(LoadProblem::Unreadable(why)) => Err(why),
    }
}

pub async fn import_old(
    fs: Arc<dyn Fs>,
    legacy: Arc<dyn Legacy>,
    timer: Arc<dyn Timer>,
) -> Result<Vec<String>, String> {
    let mut pace = Pace::new(timer);
    if let Some(old_dir) = resolve_old_dir(&*fs, &*legacy).await? {
        for name in TOP_FILES {
            let src = format!("{old_dir}/{name}");
            copy_if_absent(&*fs, &src, name, &mut pace).await?;
        }
        let old_state_dir = format!("{old_dir}/{STATE_DIR}");
        match fs
            .list(
                Caller::default(),
                At {
                    path: old_state_dir.clone(),
                },
            )
            .await
        {
            Ok(listing) => {
                for entry in listing.entries {
                    if entry.kind == Kind::File && SHARED_STATE_FILES.contains(&entry.name.as_str())
                    {
                        let src = format!("{old_state_dir}/{}", entry.name);
                        let dst = format!("{STATE_DIR}/{}", entry.name);
                        copy_if_absent(&*fs, &src, &dst, &mut pace).await?;
                    }
                }
            }
            Err(failure) if failure.code == Failure::NOT_FOUND => {}
            Err(failure) => return Err(failure.message),
        }
    }
    legacy
        .adopt_secrets(Caller::default(), ())
        .await
        .map_err(|e| e.message)
}
