//! `apps/v1`: the program in front, the programs that are installed, and starting one.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "apps/v1";

/// A running program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct App {
    /// The file name without `.exe` or `.app`.
    pub name: String,
    /// The file or bundle name as it is on disk.
    pub file: String,
    /// Where it was started from.
    pub path: String,
    /// Whether it is Fuyu itself.
    pub own: bool,
}

impl App {
    pub const fn new(name: String, file: String, path: String, own: bool) -> Self {
        Self { name, file, path, own }
    }
}

impl App {
    /// Whether one of the patterns names this program. Case and a trailing
    /// `.exe` or `.app` are ignored.
    pub fn is_one_of(&self, patterns: &[String]) -> bool {
        patterns.iter().any(|pattern| {
            let wanted = bare(pattern);
            !wanted.is_empty()
                && (wanted.eq_ignore_ascii_case(bare(&self.name))
                    || wanted.eq_ignore_ascii_case(bare(&self.file)))
        })
    }
}

fn bare(name: &str) -> &str {
    let name = name.trim();
    let cut = name.len().saturating_sub(4);
    match name.get(cut..) {
        Some(end)
            if cut > 0
                && (end.eq_ignore_ascii_case(".exe") || end.eq_ignore_ascii_case(".app")) =>
        {
            &name[..cut]
        }
        _ => name,
    }
}

/// A program that can be started.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Installed {
    /// The name the system shows for it, in the language of the system.
    pub name: String,
    /// What [`Apps::launch`] and `image/v1`'s `icon_of` take, and what to remember it by: it
    /// stays the same until the program is moved or installed elsewhere. The full path of a
    /// shortcut or a bundle, or `shell:AppsFolder\<app id>` for an app of the Windows store.
    pub path: String,
    /// The folders it is in below the start menu or the applications folder, joined by ` / `.
    /// Empty at the top and for an app of the store.
    #[serde(default)]
    pub folder: String,
    /// Where it was found.
    pub source: Source,
    /// Other names to find it by, such as the name of its file where the system shows a
    /// translated one. Never the name itself.
    #[serde(default)]
    pub aliases: Vec<String>,
}

impl Installed {
    pub fn new(name: String, path: String, source: Source) -> Self {
        Self { name, path, source, folder: Default::default(), aliases: Default::default() }
    }
}

fuyu_api::setters!(Installed { with_folder => folder: String, with_aliases => aliases: Vec<String> });

/// Where an installed program was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Source {
    /// A shortcut in the Windows start menu.
    StartMenu,
    /// An app that came as a package, from the Windows store or elsewhere.
    Store,
    /// A bundle in one of the macOS applications folders.
    Applications,
    #[serde(other)]
    Unknown,
}

/// The program to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Launch {
    /// The [`Installed::path`] of the program, or the full path of another program, shortcut or
    /// bundle.
    pub path: String,
}

impl Launch {
    pub const fn new(path: String) -> Self {
        Self { path }
    }
}

/// 一个程序的系统信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// 程序的显示名称。
    pub name: String,
    /// 程序、快捷方式或应用包的路径。
    pub path: String,
    /// 系统没给版本时为空。
    pub version: Option<String>,
    /// PNG 图标的 blob 编号，用完要释放。系统拿不到时为空。
    pub icon: Option<u64>,
}

fuyu_system_base::compatible_service! {
    /// The programs that are running and the ones that are installed.
    pub trait Apps as AppsV1 = "apps/v1" {
        calls {
            /// The program whose window is in front; none when it cannot be told.
            async fn front(()) -> Option<App>;
            /// Every program that is installed, sorted by name, each one once. Uninstallers, help and
            /// licence files are left out. Takes a second or two; keep the answer and ask again after `changed`.
            async fn installed(()) -> Vec<Installed>;
            /// Start a program as the user would, never handing on the administrator rights Fuyu may
            /// run with. Answers once the system has taken it over, not when its window is there.
            /// Fails with `not-found` when it is no longer there, `bad-params` when the path does not
            /// name a program, and `failed` when the system or the user refuses.
            async fn launch(Launch) -> ();
            /// 传入已装程序的路径或完整程序路径。不会启动它。
            async fn info(String) -> Info => optional;
        }
        streams {}
        /// Sent again when another program comes to the front.
        state front -> Option<App>;
        /// The list of installed programs is no longer the same, a few seconds after something was
        /// installed or removed. Start listening before asking for the list.
        event changed -> ();
    }
}

/// An apps service for plugin tests: it answers what the test put in and starts nothing.
#[derive(Default)]
pub struct FakeApps {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    info: std::collections::BTreeMap<String, Info>,
    front: Option<App>,
    installed: Vec<Installed>,
    launched: Vec<String>,
}

impl FakeApps {
    /// 指定某个路径返回的名称、版本和图标。
    pub fn set_info(&self, info: Info) {
        self.lock().info.insert(info.path.clone(), info);
    }

    /// The program that is in front from here on.
    pub fn set_front(&self, app: Option<App>) {
        self.lock().front = app;
    }

    /// The installed programs from here on, in the order they are answered.
    pub fn set_installed(&self, installed: Vec<Installed>) {
        self.lock().installed = installed;
    }

    /// The path of every program started so far.
    pub fn launched(&self) -> Vec<String> {
        self.lock().launched.clone()
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Apps for FakeApps {
    fn info(&self, _: Caller, path: String) -> BoxFuture<'_, Result<Info, Failure>> {
        Box::pin(async move {
            let state = self.lock();
            if let Some(info) = state.info.get(&path) {
                return Ok(info.clone());
            }
            let item = state.installed.iter().find(|item| item.path == path)
                .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such program"))?;
            Ok(Info { name: item.name.clone(), path, version: None, icon: None })
        })
    }

    fn front(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        let front = self.lock().front.clone();
        Box::pin(async move { Ok(front) })
    }

    fn installed(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Vec<Installed>, Failure>> {
        let installed = self.lock().installed.clone();
        Box::pin(async move { Ok(installed) })
    }

    fn launch(&self, _caller: Caller, request: Launch) -> BoxFuture<'_, Result<(), Failure>> {
        let mut state = self.lock();
        let known = state.installed.iter().any(|one| one.path == request.path);
        if known {
            state.launched.push(request.path);
        }
        Box::pin(async move {
            known
                .then_some(())
                .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such program"))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use super::*;

    #[test]
    fn a_pattern_names_a_program_however_it_is_written() {
        let code = App {
            name: "Code".into(),
            file: "Code.exe".into(),
            path: r"C:\VS\Code.exe".into(),
            own: false,
        };
        for pattern in ["code", " CODE.EXE ", "Code.app"] {
            assert!(code.is_one_of(&[pattern.into()]), "{pattern}");
        }
        for pattern in ["", "cod", "Code.exe.bak", ".exe", "程序"] {
            assert!(!code.is_one_of(&[pattern.into()]), "{pattern}");
        }
        assert!(!code.is_one_of(&[]));
    }

    fn now<T>(mut answer: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
        let mut context = Context::from_waker(Waker::noop());
        let Poll::Ready(answered) = answer.as_mut().poll(&mut context) else {
            panic!("the fake answers at once");
        };
        answered
    }

    #[test]
    fn the_fake_lists_what_it_was_given_and_only_notes_what_is_started() {
        let fake = FakeApps::default();
        let paint = Installed {
            name: "画图".into(),
            path: r"shell:AppsFolder\Paint_1!App".into(),
            folder: String::new(),
            source: Source::Store,
            aliases: vec!["Paint".into()],
        };
        fake.set_installed(vec![paint.clone()]);
        let listed = now(fake.installed(Caller::default(), ()));
        assert_eq!(listed, Ok(vec![paint.clone()]));
        let start = |path: &str| {
            let request = Launch { path: path.into() };
            now(fake.launch(Caller::default(), request)).map_err(|failure| failure.code)
        };
        assert_eq!(start(&paint.path), Ok(()));
        assert_eq!(start("C:/gone.lnk"), Err("not-found".to_owned()));
        assert_eq!(fake.launched(), [paint.path]);
    }
}
