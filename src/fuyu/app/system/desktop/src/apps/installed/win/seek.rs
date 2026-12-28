use app_system_base::{Error, Result};

use super::{Link, apart, package_of};
use crate::{
    apps::{
        any_window_of,
        installed::{Seen, Target, tidy::extension_of},
    },
    windows::{Desk, System as Screen},
};

pub(super) fn seek(target: &Target) -> Result<Seen> {
    let wanted = apart(|| Wanted::of(target))?;
    let shown = Screen.list()?.into_iter().find(|window| {
        window.app.as_ref().is_some_and(|app| !app.own && wanted.is(&app.path))
    });
    if let Some(window) = shown {
        return Ok(Seen::Window(window.id));
    }
    let running = any_window_of(|app| !app.own && wanted.is(&app.path))?;
    Ok(if running { Seen::Hidden } else { Seen::Gone })
}

#[derive(Debug, PartialEq, Eq)]
enum Wanted {
    Program(String),
    Package { head: String, tail: String },
}

impl Wanted {
    fn of(target: &Target) -> Result<Self> {
        match target {
            Target::App(id) => Self::package(id),
            Target::File(path) => {
                if extension_of(&path.to_string_lossy(), &["exe"]).is_some() {
                    return Ok(Self::Program(plain(&path.to_string_lossy())));
                }
                let link = Link::read(path).ok_or_else(untold)?;
                if package_of(&link.id).is_some() {
                    return Self::package(&link.id);
                }
                let program = extension_of(&link.target, &["exe"]).is_some();
                if !program || !link.arguments.is_empty() {
                    return Err(untold());
                }
                Ok(Self::Program(plain(&link.target)))
            }
        }
    }

    fn package(id: &str) -> Result<Self> {
        let name = package_of(id).ok_or_else(untold)?;
        let family = id.split_once('!').map_or(id, |(family, _)| family);
        let hash = family.rsplit_once('_').map(|(_, hash)| hash).ok_or_else(untold)?;
        Ok(Self::Package {
            head: format!("{name}_").to_lowercase(),
            tail: format!("_{hash}").to_lowercase(),
        })
    }

    fn is(&self, path: &str) -> bool {
        let path = plain(path);
        match self {
            Self::Program(wanted) => *wanted == path,
            Self::Package { head, tail } => path
                .split('\\')
                .any(|part| part.starts_with(head.as_str()) && part.ends_with(tail.as_str())),
        }
    }
}

fn plain(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

fn untold() -> Error {
    Error::unsupported("the windows of this program cannot be told apart")
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    #[test]
    fn a_program_is_known_by_its_path_and_a_package_by_its_folder() {
        let exe = Wanted::of(&Target::File(r"C:\Tools\Chat.exe".into())).unwrap();
        assert!(exe.is("c:/tools/chat.EXE"));
        assert!(!exe.is(r"C:\Other\Chat.exe"));
        let store = Wanted::of(&Target::App("Some.Chat_8wekyb3d8bbwe!App".into())).unwrap();
        let folder = r"C:\Program Files\WindowsApps";
        assert!(store.is(&format!(r"{folder}\Some.Chat_1.2.0.0_x64__8wekyb3d8bbwe\chat.exe")));
        assert!(!store.is(&format!(r"{folder}\Some.Chatter_1.0_x64__8wekyb3d8bbwe\chat.exe")));
        assert!(!store.is(&format!(r"{folder}\Some.Chat_1.0_x64__0000000000000\chat.exe")));
        let unpackaged = Wanted::of(&Target::App("Chrome".into())).unwrap_err();
        assert_eq!(unpackaged.code, Code::Unsupported);
    }
}
