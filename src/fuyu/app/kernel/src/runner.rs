use std::{future::Future, path::PathBuf, pin::Pin, sync::Arc};

pub const BATCH_LIMIT: usize = fuyu_api::MESSAGE_LIMIT;

pub const fn supports_runtime(runtime: fuyu_api::PluginRuntime) -> bool {
    match runtime {
        fuyu_api::PluginRuntime::Rust => true,
        fuyu_api::PluginRuntime::Node => cfg!(any(
            all(target_os = "windows", any(target_arch = "x86_64", target_arch = "aarch64")),
            all(target_os = "macos", any(target_arch = "x86_64", target_arch = "aarch64")),
        )),
    }
}

#[derive(Debug, Clone)]
pub struct Launch {
    pub runtime: fuyu_api::PluginRuntime,
    pub plugin: Arc<str>,
    pub code: PathBuf,
    pub data: PathBuf,
    pub memory_mb: u32,
    pub official: bool,
    pub tape: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Code,
    Endless,
    Memory,
    Oversize,
    Load,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    Fault { fault: Fault, detail: String },
    ProcessLost { running: bool, alone: bool },
}

pub trait Hears: Send + Sync + 'static {
    fn answer(&self, bytes: Vec<u8>, last: bool);
    fn answer_with_receipt(&self, bytes: Vec<u8>, last: bool, consumed: Box<dyn FnOnce() + Send>) {
        self.answer(bytes, last);
        consumed();
    }
    fn memory_pressure(&self) {}
    fn log(&self, line: String);
    fn opened(&self, path: String);
    fn ended(&self, ending: Ending);
}

pub trait Running: Send + Sync + 'static {
    fn turn(&self, messages: u32, batch: Vec<u8>);
    fn stop(&self);
    fn stopped(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(std::future::ready(()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crowded {
    SamePlugin,
    AllPlugins,
}

pub enum Refusal {
    MissingRuntime,
    Suspended(String),
    Later {
        why: Crowded,
        room: Pin<Box<dyn Future<Output = ()> + Send>>,
    },
    Failed(String),
}

pub type Launching<'a> =
    Pin<Box<dyn Future<Output = Result<Arc<dyn Running>, Refusal>> + Send + 'a>>;

pub trait Runner: Send + Sync + 'static {
    fn available(&self, runtime: fuyu_api::PluginRuntime) -> bool {
        runtime == fuyu_api::PluginRuntime::Rust
    }

    fn wait_stopped<'a>(&'a self, _plugin: &'a str) -> fuyu_api::BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }

    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_runtime_matches_supported_node_platforms() {
        assert!(supports_runtime(fuyu_api::PluginRuntime::Rust));
        let expected_node = cfg!(any(
            all(target_os = "windows", any(target_arch = "x86_64", target_arch = "aarch64")),
            all(target_os = "macos", any(target_arch = "x86_64", target_arch = "aarch64")),
        ));
        assert_eq!(supports_runtime(fuyu_api::PluginRuntime::Node), expected_node);
    }
}
