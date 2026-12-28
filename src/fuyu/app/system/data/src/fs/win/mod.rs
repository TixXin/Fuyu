mod access;
mod ears;
mod remote;
mod transfer;
mod trash;

use std::path::PathBuf;

use app_system_base::path::to_slash;
use fuyu_system_data::fs::KnownDirs;
use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
            FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_RoamingAppData,
            FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        },
    },
    core::GUID,
};

pub(super) use access::others_can_write;
pub(super) use ears::{Ears, Stop};
pub(super) use remote::{ansi, link, network_places, shortcut_targets};
pub(super) use transfer::{commit, copy_file, same_volume, settle, unlock};
pub(super) use trash::trash;

pub(super) fn known_dirs() -> KnownDirs {
    KnownDirs::new()
        .with_home(folder(&FOLDERID_Profile))
        .with_desktop(folder(&FOLDERID_Desktop))
        .with_documents(folder(&FOLDERID_Documents))
        .with_downloads(folder(&FOLDERID_Downloads))
        .with_pictures(folder(&FOLDERID_Pictures))
        .with_music(folder(&FOLDERID_Music))
        .with_videos(folder(&FOLDERID_Videos))
        .with_config(folder(&FOLDERID_RoamingAppData))
        .with_local_data(folder(&FOLDERID_LocalAppData))
        .with_temp(Some(to_slash(&std::env::temp_dir())))
        .with_data(None)
}

fn folder(id: &GUID) -> Option<String> {
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    let text = unsafe { path.to_string() };
    unsafe { CoTaskMemFree(Some(path.0.cast_const().cast())) };
    let text = text.ok().filter(|text| !text.is_empty())?;
    Some(to_slash(&PathBuf::from(text)))
}
