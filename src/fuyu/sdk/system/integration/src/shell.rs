//! `shell-integration/v1`: hand things to the rest of the system.

use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "shell-integration/v1";

/// Open an address or a file with whatever the user set up for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Open {
    /// An address such as `https://…` or `ms-settings:…`, or the absolute path of a file or folder.
    /// Files that would run a program are refused.
    pub target: String,
}

impl Open {
    pub const fn new(target: String) -> Self {
        Self { target }
    }
}

/// Show files or folders where they are, selected, in Explorer or Finder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Reveal {
    /// Absolute paths. Those in the same folder are selected together; each other folder gets a
    /// window of its own. If one does not exist, the call fails with `not-found` and nothing opens.
    /// An empty list or a relative path fails with `bad-params`.
    pub paths: Vec<String>,
}

impl Reveal {
    pub const fn new(paths: Vec<String>) -> Self {
        Self { paths }
    }
}

/// Keep the system's own volume and brightness flyout away, or give it back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HideOsd {
    /// `false` gives it back once no plugin asks to hide it.
    pub hidden: bool,
}

impl HideOsd {
    pub const fn new(hidden: bool) -> Self {
        Self { hidden }
    }
}

fuyu_system_base::compatible_service! {
    /// Hand things to the rest of the system.
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        calls {
            /// Open an address or a file.
            async fn open(Open) -> ();
            /// Open the folders that hold these and select them.
            async fn reveal(Reveal) -> ();
            /// Windows only. Undone by itself when the plugin stops.
            async fn hide_system_osd(HideOsd) -> ();
            /// 用户操作后，向系统登记浮屿支持的协议名。目前是 fuyu。
            async fn url_scheme(String) -> () => optional;
            /// 用户操作后，把浮屿列进已声明文件后缀的打开方式。会改掉默认程序的后缀不登记，整次回 `unsupported`。
            async fn file_types(Vec<String>) -> () => optional;
        }
        streams {}
    }
}

/// For plugin tests: it records what was asked and touches nothing.
#[derive(Default)]
pub struct FakeShellIntegration {
    opened: Mutex<Vec<String>>,
    revealed: Mutex<Vec<Vec<String>>>,
    hidden: Mutex<bool>,
    schemes: Mutex<Vec<String>>,
    types: Mutex<Vec<String>>,
    refused: Mutex<Vec<String>>,
}

impl FakeShellIntegration {
    /// 测试里登记的协议名和文件后缀。
    pub fn registered(&self) -> (Vec<String>, Vec<String>) {
        let schemes = self.schemes.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let types = self.types.lock().unwrap_or_else(PoisonError::into_inner).clone();
        (schemes, types)
    }

    fn register(&self, caller: Caller, scheme: bool, values: Vec<String>) -> Result<(), Failure> {
        if !caller.by_user {
            return Err(Failure::new("unsupported", "a user action is required"));
        }
        let field = if scheme { &self.schemes } else { &self.types };
        let mut registered = field.lock().unwrap_or_else(PoisonError::into_inner);
        for value in values {
            let value = value.to_ascii_lowercase();
            if !registered.contains(&value) {
                registered.push(value);
            }
        }
        Ok(())
    }

    /// From here on `open` fails with `bad-params` for targets with these endings, as the main
    /// program does for programs.
    pub fn refuse(&self, endings: &[&str]) {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner) =
            endings.iter().map(|ending| (*ending).to_owned()).collect();
    }

    /// Everything opened so far.
    pub fn opened(&self) -> Vec<String> {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The paths of every `reveal` so far, one list for each call.
    pub fn revealed(&self) -> Vec<Vec<String>> {
        self.revealed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether the flyout is asked to stay away.
    pub fn osd_hidden(&self) -> bool {
        *self.hidden.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ShellIntegration for FakeShellIntegration {
    fn url_scheme(&self, caller: Caller, scheme: String) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            if !scheme.eq_ignore_ascii_case("fuyu") {
                return Err(Failure::new("unsupported", "unknown scheme"));
            }
            self.register(caller, true, vec![scheme])
        })
    }

    fn file_types(&self, caller: Caller, types: Vec<String>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            if !valid_types(&types) {
                return Err(Failure::new("bad-params", "invalid file types"));
            }
            self.register(caller, false, types)
        })
    }

    fn open(&self, _caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
            if refused
                .iter()
                .any(|ending| request.target.ends_with(ending))
            {
                return Err(Failure::new(Failure::BAD_PARAMS, "that is a program"));
            }
            drop(refused);
            self.opened
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request.target);
            Ok(())
        })
    }

    fn reveal(&self, _caller: Caller, request: Reveal) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            self.revealed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request.paths);
            Ok(())
        })
    }

    fn hide_system_osd(
        &self,
        _caller: Caller,
        request: HideOsd,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            *self.hidden.lock().unwrap_or_else(PoisonError::into_inner) = request.hidden;
            Ok(())
        })
    }
}

/// 一次一到十六种。每个后缀带一个点，不接管浮屿插件包。
pub fn valid_types(types: &[String]) -> bool {
    (1..=16).contains(&types.len()) && types.iter().all(|value| {
        value.strip_prefix('.').is_some_and(|ext| {
            (1..=32).contains(&ext.len())
                && ext.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                && !ext.eq_ignore_ascii_case("fuyu") && !ext.eq_ignore_ascii_case("fuyuplug")
        })
    })
}
