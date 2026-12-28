mod win;

use std::{ffi::OsString, path::PathBuf};

use app_system_base::{Error, Result};

use super::{STORE, Target, tidy::extension_of, win::is_packaged};

pub use win::System;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    what: OsString,
    folder: Option<PathBuf>,
    package: Option<String>,
    files: Vec<PathBuf>,
}

pub trait Ways {
    fn is_elevated(&self) -> Result<bool>;
    fn directly(&self, order: &Order) -> Result<()>;
    fn through_desktop(&self, order: &Order) -> Result<()>;
}

pub fn start(ways: &impl Ways, target: &Target, files: &[PathBuf]) -> Result<()> {
    let order = order(target, files);
    if ways.is_elevated()? {
        if order.package.is_some() && !order.files.is_empty() {
            return Err(Error::unsupported(
                "Fuyu runs as administrator and cannot hand files to an app from the store",
            ));
        }
        ways.through_desktop(&order)
    } else {
        ways.directly(&order)
    }
}

fn order(target: &Target, files: &[PathBuf]) -> Order {
    match target {
        Target::App(id) => Order {
            what: format!("{STORE}{id}").into(),
            folder: None,
            package: is_packaged(id).then(|| id.clone()),
            files: files.to_vec(),
        },
        Target::File(path) => {
            let bare = extension_of(&path.to_string_lossy(), &["exe"]).is_some();
            Order {
                what: path.clone().into(),
                folder: path.parent().filter(|_| bare).map(Into::into),
                package: None,
                files: files.to_vec(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use app_system_base::Code;

    use super::*;

    struct Fake {
        elevated: Result<bool>,
        desktop: bool,
        started: RefCell<Vec<(&'static str, Order)>>,
    }

    fn fake(elevated: Result<bool>, desktop: bool) -> Fake {
        Fake {
            elevated,
            desktop,
            started: RefCell::default(),
        }
    }

    impl Ways for Fake {
        fn is_elevated(&self) -> Result<bool> {
            self.elevated.clone()
        }

        fn directly(&self, order: &Order) -> Result<()> {
            self.started.borrow_mut().push(("directly", order.clone()));
            Ok(())
        }

        fn through_desktop(&self, order: &Order) -> Result<()> {
            if !self.desktop {
                return Err(Error::failed("no desktop"));
            }
            self.started.borrow_mut().push(("desktop", order.clone()));
            Ok(())
        }
    }

    fn targets() -> [Target; 4] {
        [
            Target::App("A.Calc_8wekyb3d8bbwe!App".into()),
            Target::App("Chrome".into()),
            Target::File(r"C:\Menu\Foo.lnk".into()),
            Target::File(r"C:\Foo\Foo.EXE".into()),
        ]
    }

    #[test]
    fn only_an_elevated_fuyu_starts_programs_through_the_desktop() {
        for (elevated, wanted) in [(false, "directly"), (true, "desktop")] {
            let ways = fake(Ok(elevated), true);
            for target in targets() {
                assert_eq!(start(&ways, &target, &[]), Ok(()));
            }
            let started = ways.started.borrow();
            assert_eq!(started.len(), 4);
            assert!(started.iter().all(|(way, _)| *way == wanted));
        }
    }

    #[test]
    fn nothing_is_started_when_the_desktop_is_missing_or_the_rights_are_unknown() {
        for ways in [fake(Ok(true), false), fake(Err(Error::failed("?")), true)] {
            for target in targets() {
                let failed = start(&ways, &target, &[]).map_err(|error| error.code);
                assert_eq!(failed, Err(Code::Failed));
            }
            assert!(ways.started.borrow().is_empty());
        }
    }

    #[test]
    fn files_go_along_except_to_a_store_app_from_an_elevated_fuyu() {
        let files = [PathBuf::from(r"C:\Notes\a b.txt")];
        for target in targets() {
            let ways = fake(Ok(false), true);
            assert_eq!(start(&ways, &target, &files), Ok(()));
            assert_eq!(ways.started.borrow()[0].1.files, files);
        }
        let [package, .., program] = targets();
        let ways = fake(Ok(true), true);
        let refused = start(&ways, &package, &files).map_err(|error| error.code);
        assert_eq!(refused, Err(Code::Unsupported));
        assert_eq!(start(&ways, &program, &files), Ok(()));
        assert_eq!(ways.started.borrow().len(), 1);
    }

    #[test]
    fn a_program_starts_in_its_own_folder_and_a_package_by_its_id() {
        let [package, app, shortcut, program] = targets().map(|target| order(&target, &[]));
        assert_eq!(package.package.as_deref(), Some("A.Calc_8wekyb3d8bbwe!App"));
        assert_eq!(package.what, r"shell:AppsFolder\A.Calc_8wekyb3d8bbwe!App");
        assert_eq!((app.package, app.folder), (None, None));
        assert_eq!(shortcut.folder, None);
        assert_eq!(program.folder, Some(r"C:\Foo".into()));
        assert_eq!(program.what, r"C:\Foo\Foo.EXE");
    }
}
