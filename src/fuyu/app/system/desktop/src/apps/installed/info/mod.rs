#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

use app_system_base::{
    Error, Result,
    path::to_slash,
    trace::{Touch, record_file},
};
use fuyu_system_desktop::apps::Info;

use super::{Library, STORE, Target, parse};

impl Library {
    pub fn info(&self, owner: &str, path: &str) -> Result<Info> {
        match parse(path)? {
            Target::App(id) => {
                let path = format!("{STORE}{id}");
                let app = self
                    .installed()?
                    .into_iter()
                    .find(|app| app.path.eq_ignore_ascii_case(&path))
                    .ok_or_else(|| Error::not_found("application not installed"))?;
                #[cfg(windows)]
                let version = win::package_version(&id);
                #[cfg(not(windows))]
                let version = None;
                Ok(Info {
                    name: app.name,
                    path: app.path,
                    version,
                    icon: None,
                })
            }
            Target::File(file) => {
                let path = to_slash(&file);
                record_file(&self.trace, owner, Touch::Read, &path);
                #[cfg(windows)]
                let (name, version) = win::details(&file)?;
                #[cfg(target_os = "macos")]
                let (name, version) = mac::details(&file)?;
                let name = name
                    .or_else(|| {
                        file.file_stem()
                            .map(|name| name.to_string_lossy().into_owned())
                    })
                    .ok_or_else(|| Error::invalid("missing program name"))?;
                Ok(Info {
                    name,
                    path,
                    version,
                    icon: None,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_base::{
        contract::{Caller, Contract},
        oneshot::wait,
        path::to_slash,
        test_dir::TestDir,
        trace::silent,
    };
    use fuyu_system_desktop::apps::{AppsV1, FakeApps};

    use super::*;
    use crate::apps::{Apps, AppsService, System};

    #[test]
    fn a_missing_program_does_not_get_a_placeholder_icon() {
        let dir = TestDir::new("missing-app");
        let path = dir.join(if cfg!(windows) {
            "gone.exe"
        } else {
            "gone.app"
        });
        let library = Library::new(Arc::new(System), silent());
        let apps = Apps::new(Arc::new(System), Default::default())
            .with_icon(Arc::new(|_, _| panic!("no icon for a missing application")));
        let api = AppsV1::proxy(AppsV1::serve(Arc::new(AppsService {
            apps: Arc::new(apps),
            library: Arc::new(library),
        })));
        let error = wait(api.info(Caller::default(), to_slash(&path))).unwrap_err();
        assert!(error.is("not-found"));
    }

    #[test]
    fn the_fake_hands_back_the_version_and_blob_without_starting_the_program() {
        let fake = Arc::new(FakeApps::default());
        let info = Info {
            name: "Reader".into(),
            path: "/Reader.app".into(),
            version: Some("1.2".into()),
            icon: Some(4),
        };
        fake.set_info(info.clone());
        let api = AppsV1::proxy(AppsV1::serve(fake.clone()));
        assert_eq!(
            wait(api.info(Caller::default(), info.path.clone())),
            Ok(info)
        );
        assert!(fake.launched().is_empty());
    }
}
