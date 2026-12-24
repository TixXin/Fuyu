//! `shell-integration/v1`: hand things to the rest of the system.

use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "shell-integration/v1";

/// Open an address or a file with whatever the user set up for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    /// An `http`, `https` or `mailto` address, an address of another scheme the plugin declares, or
    /// the absolute path of a local file or folder. Network paths and files that would run a program
    /// are refused.
    pub target: String,
}

/// Keep the system's own volume and brightness flyout away, or give it back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HideOsd {
    /// `false` gives it back once no plugin asks to hide it.
    pub hidden: bool,
}

service! {
    /// Hand things to the rest of the system.
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        /// Open an address or a file.
        async fn open(Open) -> ();
        /// Windows only. Undone by itself when the plugin stops.
        async fn hide_system_osd(HideOsd) -> ();
    }
}

/// For plugin tests: it records what was asked and touches nothing.
#[derive(Default)]
pub struct FakeShellIntegration {
    opened: Mutex<Vec<String>>,
    hidden: Mutex<bool>,
}

impl FakeShellIntegration {
    /// Everything opened so far.
    pub fn opened(&self) -> Vec<String> {
        self.opened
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
    fn open(&self, _caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            self.opened
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request.target);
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
