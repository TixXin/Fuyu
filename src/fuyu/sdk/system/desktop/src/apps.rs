//! `apps/v1`: the program in front.

use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "apps/v1";

/// A running program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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

service! {
    /// The programs that are running.
    pub trait Apps as AppsV1 = "apps/v1" {
        /// The program whose window is in front; none when it cannot be told.
        async fn front(()) -> Option<App>;
        /// Sent again when another program comes to the front.
        state front -> Option<App>;
    }
}

/// An apps service for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeApps {
    front: Mutex<Option<App>>,
}

impl FakeApps {
    /// The program that is in front from here on.
    pub fn set_front(&self, app: Option<App>) {
        *self.front.lock().unwrap_or_else(PoisonError::into_inner) = app;
    }
}

impl Apps for FakeApps {
    fn front(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        let front = self
            .front
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Box::pin(async move { Ok(front) })
    }
}

#[cfg(test)]
mod tests {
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
}
