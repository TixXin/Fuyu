use std::sync::Arc;

use plugin_base::Supervisor;
use serde_json::Value;

#[cfg(debug_assertions)]
use super::routes::{ApiCall, ApiError};
use crate::{clipboard_history::history::HistoryCore, runtime::Kernel};

pub trait LocalApiHost: Send + Sync {
    fn island_open(&self) -> bool {
        false
    }

    fn send_to_island(&self, _event: &str, _payload: Value) -> Result<(), String> {
        Err("there is no island window".into())
    }

    fn kernel(&self) -> Option<&Kernel> {
        None
    }

    fn clipboard(&self) -> Result<&HistoryCore, String> {
        Err("Clipboard history service is not initialized.".into())
    }

    fn copy_clipboard_item(&self, _id: &str) -> Result<(), String> {
        Err("Clipboard history service is not initialized.".into())
    }

    fn plugin_host(&self) -> Option<Arc<Supervisor>> {
        None
    }

    #[cfg(debug_assertions)]
    fn dev_call(&self, _call: &ApiCall) -> Option<Result<Value, ApiError>> {
        None
    }
}
