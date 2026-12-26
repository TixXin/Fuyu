mod access;
mod ears;
mod remote;
mod trash;

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use app_system_base::path::to_slash;
use fuyu_system_data::fs::KnownDirs;

pub(super) use access::others_can_write;
pub(super) use ears::{Ears, Stop};
pub(super) use remote::{link, network_places, shortcut_targets};
pub(super) use trash::trash;

pub(super) fn known_dirs() -> KnownDirs {
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let under = |name: &str| home.as_ref().map(|home| to_slash(&home.join(name)));
    let temp = to_slash(&std::env::temp_dir());
    let temp = if temp.len() > 1 {
        temp.trim_end_matches('/').to_owned()
    } else {
        temp
    };
    KnownDirs {
        home: home.as_deref().map(to_slash),
        desktop: under("Desktop"),
        documents: under("Documents"),
        downloads: under("Downloads"),
        pictures: under("Pictures"),
        music: under("Music"),
        videos: under("Movies"),
        config: under("Library/Application Support"),
        local_data: under("Library/Application Support"),
        temp: Some(temp),
        data: None,
    }
}

pub(super) fn mounted_volume(path: &Path) -> Option<PathBuf> {
    let names: Vec<&OsStr> = path.iter().skip(1).take(5).collect();
    let is = |name: &OsStr, wanted: &str| name.eq_ignore_ascii_case(wanted);
    let names = match names.as_slice() {
        [system, volumes, data, rest @ ..]
            if is(system, "System") && is(volumes, "Volumes") && is(data, "Data") =>
        {
            rest
        }
        names => names,
    };
    match names {
        [volumes, name, ..] if is(volumes, "Volumes") => Some(Path::new("/Volumes").join(name)),
        _ => None,
    }
}

pub(super) fn is_icloud_placeholder(path: &Path) -> bool {
    let Some(placeholder) = icloud_placeholder_path(path) else {
        return false;
    };
    fs::symlink_metadata(placeholder).is_ok()
}

fn icloud_placeholder_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    if name.is_empty() || (name.starts_with('.') && name.ends_with(".icloud")) {
        return None;
    }
    Some(path.with_file_name(format!(".{name}.icloud")))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_base::{
        Code, blob::Blobs, ledger::InMemory, place::Places, test_dir::TestDir, trace::silent,
    };
    use fuyu_system_data::fs::{Edit, Lasts, Read as Range, State, Step};

    use super::*;
    use crate::fs::Fs;

    #[test]
    fn icloud_placeholder_is_detected_beside_missing_file() {
        let dir = TestDir::new("fs-mac-icloud");
        let missing = dir.join("notes.txt");
        assert!(!is_icloud_placeholder(&missing));
        let placeholder = dir.join(".notes.txt.icloud");
        fs::write(&placeholder, b"placeholder").unwrap();
        assert!(is_icloud_placeholder(&missing));
        assert!(!is_icloud_placeholder(&placeholder));
        assert!(!is_icloud_placeholder(Path::new("/")));
    }

    #[test]
    fn fs_treats_icloud_placeholder_as_unreachable_across_read_stat_and_edit() {
        let dir = TestDir::new("fs-mac-icloud-ops");
        let data = dir.join("data");
        let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent());
        let blobs = Blobs::new(dir.join("spill"), places.clone());
        let service = Fs::new(places, blobs, Arc::new(InMemory::default()));
        let own = dir.join("data").join("a");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join(".cloud.json.icloud"), b"evicted").unwrap();

        let read_err = service
            .read(
                "a",
                &Range {
                    path: "cloud.json".into(),
                    ..Range::default()
                },
            )
            .unwrap_err();
        assert_eq!(read_err.code, Code::Unreachable);

        let stat = service.stat("a", &["cloud.json".into()]).unwrap();
        assert_eq!(stat[0].state, State::Unreachable);

        let edit_err = service
            .edit(
                "a",
                &Edit {
                    path: "cloud.json".into(),
                    content: r#"{"hooks":{"Stop":[{"command":"/h/fuyu"}]}}"#.into(),
                    undo: vec![Step::CutItems {
                        under: vec!["hooks".into()],
                        words: "/h/fuyu".into(),
                    }],
                    lasts: Lasts::UntilOff,
                    from: None,
                },
            )
            .unwrap_err();
        assert_eq!(edit_err.code, Code::Unreachable);
        assert!(!own.join("cloud.json").exists());
    }

    #[test]
    fn known_dirs_uses_movies_and_trimmed_temp() {
        let dirs = known_dirs();
        assert!(dirs.videos.as_deref().is_some_and(|p| p.ends_with("/Movies")));
        assert!(
            dirs.temp
                .as_deref()
                .is_some_and(|p| p == "/" || !p.ends_with('/'))
        );
    }
}
