use crate::screen::Pixels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontKind {
    Plain,
    Flyout(Pixels),
    Renaming,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Front {
    pub id: isize,
    pub kind: FrontKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontApp {
    pub process: String,
    pub here: bool,
    pub maximized: bool,
    pub browser: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenApp {
    pub process: String,
    pub name: String,
}

pub(crate) fn listed(mut all: Vec<OpenApp>) -> Vec<OpenApp> {
    all.sort_by_cached_key(|app| (app.name.to_lowercase(), app.process.clone()));
    all.dedup_by(|one, other| one.process.eq_ignore_ascii_case(&other.process));
    all
}

#[cfg(any(windows, test))]
mod shell {
    const FLYOUTS: [&str; 3] = ["startmenuexperiencehost.exe", "searchhost.exe", "searchapp.exe"];
    const EDITS: [&str; 2] = ["edit", "richeditd2dpt"];
    const LISTS: [&str; 3] = ["shelldll_defview", "syslistview32", "systreeview32"];

    fn is_one(names: &[&str], name: &str) -> bool {
        names.iter().any(|one| one.eq_ignore_ascii_case(name))
    }

    pub(crate) fn is_flyout(program: &str) -> bool {
        is_one(&FLYOUTS, program.rsplit(['\\', '/']).next().unwrap_or_default())
    }

    pub(crate) fn is_renaming<S: AsRef<str>>(focused_first: &[S]) -> bool {
        focused_first.split_first().is_some_and(|(focused, above)| is_one(&EDITS, focused.as_ref()) && above.iter().any(|class| is_one(&LISTS, class.as_ref())))
    }
}

#[cfg(any(windows, test))]
pub(crate) use shell::{is_flyout, is_renaming};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_menu_and_its_search_are_flyouts() {
        for program in ["C:\\Windows\\SystemApps\\Menu\\StartMenuExperienceHost.exe", "C:\\Windows\\SearchHost.exe", "SearchApp.exe"] {
            assert!(is_flyout(program), "{program}");
        }
        for program in ["C:\\Windows\\explorer.exe", "C:\\SearchHost.exe\\notepad++.exe", ""] {
            assert!(!is_flyout(program), "{program}");
        }
    }

    #[test]
    fn a_name_being_typed_in_a_file_list_is_renaming() {
        for classes in [
            &["Edit", "UIProperty", "DirectUIHWND", "SHELLDLL_DefView", "ShellTabWindowClass", "CabinetWClass"][..],
            &["Edit", "SysListView32", "SHELLDLL_DefView", "WorkerW"],
            &["Edit", "SysTreeView32", "NamespaceTreeControl", "CabinetWClass"],
            &["Edit", "DirectUIHWND", "SHELLDLL_DefView", "#32770"],
            &["RichEditD2DPT", "DirectUIHWND", "SHELLDLL_DefView", "CabinetWClass"],
        ] {
            assert!(is_renaming(classes), "{classes:?}");
        }
    }

    #[test]
    fn editors_and_the_address_bar_are_not_renaming() {
        for classes in [
            &[][..],
            &["Edit", "Address Band Root", "ReBarWindow32", "WorkerW", "CabinetWClass"],
            &["DirectUIHWND", "SearchEditBoxWrapperClass", "UniversalSearchBand", "CabinetWClass"],
            &["Edit", "Notepad"],
            &["RichEditD2DPT", "NotepadTextBox", "Notepad"],
            &["DirectUIHWND", "SHELLDLL_DefView", "CabinetWClass"],
        ] {
            assert!(!is_renaming(classes), "{classes:?}");
        }
    }
}
