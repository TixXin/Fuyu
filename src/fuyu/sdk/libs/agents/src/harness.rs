use std::{future::Future, sync::Arc};

use fuyu_plugin::{Movable, Texts};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;

use crate::files::Found;

/// What differs from one agent to the next. [`Desk`](crate::Desk) does the rest.
pub trait Harness: Default + 'static {
    /// The agent's name in `relay/v1` and in the manifest's `hooks`.
    const AGENT: &'static str;
    /// The relay channels its hooks use.
    const CHANNELS: &'static [&'static str];
    /// The environment variable that moves its configuration folder.
    const CONFIG_ENV: &'static str;
    /// The words of the plugin.
    const TEXT: Texts;

    /// The file the hooks go into, from the chosen folder, the environment's and the home.
    fn path(configured: &str, from_env: &str, home: &str) -> String;

    /// What that file says about the hooks now.
    fn check(fs: Arc<dyn Fs>, path: String, program: String) -> impl Future<Output = Found> + Movable + 'static;

    /// Writes the hooks.
    fn install(
        fs: Arc<dyn Fs>,
        relay: Arc<dyn Relay>,
        path: String,
        program: String,
    ) -> impl Future<Output = Result<(), String>> + Movable + 'static;

    /// Takes the hooks out again.
    fn uninstall(fs: Arc<dyn Fs>, path: String, program: String) -> impl Future<Output = Result<(), String>> + Movable + 'static;
}
