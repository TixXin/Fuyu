use std::sync::Arc;

use fuyu_kernel::{clipboard_history::history::HistoryCore, local_api::LocalApiHost, runtime::Kernel};
#[cfg(debug_assertions)]
use fuyu_kernel::local_api::routes::{ApiCall, ApiError};
use plugin_base::Supervisor;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::island::{self, entry};

pub(super) struct ShellHost(pub(super) AppHandle);

impl LocalApiHost for ShellHost {
    fn island_open(&self) -> bool {
        entry::is_open(&self.0)
    }

    fn send_to_island(&self, event: &str, payload: Value) -> Result<(), String> {
        crate::webview_memory::wake(&self.0, island::WINDOW_LABEL);
        self.0.emit_to(island::WINDOW_LABEL, event, payload).map_err(|error| error.to_string())
    }

    fn kernel(&self) -> Option<&Kernel> {
        crate::todos::try_kernel()
    }

    fn clipboard(&self) -> Result<&HistoryCore, String> {
        crate::clipboard_history::history_for_local_api()
    }

    fn copy_clipboard_item(&self, id: &str) -> Result<(), String> {
        crate::clipboard_history::copy_for_local_api(id)
    }

    fn plugin_host(&self) -> Option<Arc<Supervisor>> {
        crate::plugin_kernel::ready_host()
    }

    #[cfg(debug_assertions)]
    fn dev_call(&self, call: &ApiCall) -> Option<Result<Value, ApiError>> {
        super::dev_island::call(&self.0, call)
    }
}
