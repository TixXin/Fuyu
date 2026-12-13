use std::sync::OnceLock;

use fuyu_kernel::commands::CommandTable;
pub(crate) use fuyu_kernel::ocr_language::*;
use serde_json::Value;

#[cfg(windows)]
fn read_recognizers() -> Recognizers {
    crate::win32::ocr::recognizers().unwrap_or_default()
}

#[cfg(not(windows))]
fn read_recognizers() -> Recognizers {
    Recognizers::default()
}

fn table() -> &'static CommandTable {
    static TABLE: OnceLock<CommandTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = CommandTable::new();
        if let Err(error) = fuyu_kernel::ocr_language::register(&mut table, read_recognizers) {
            eprintln!("[kernel] {error}");
        }
        table
    })
}

#[tauri::command]
pub async fn ocr_language_status() -> Value {
    tauri::async_runtime::spawn_blocking(|| {
        table()
            .call("ocr_language_status", Value::Null)
            .unwrap_or_else(|_| serde_json::to_value(OcrLanguageStatus::default()).unwrap_or(Value::Null))
    })
    .await
    .unwrap_or_else(|_| serde_json::to_value(OcrLanguageStatus::default()).unwrap_or(Value::Null))
}

#[cfg(windows)]
#[tauri::command]
pub fn ocr_open_language_settings() -> Result<(), String> {
    tauri_plugin_opener::open_url("ms-settings:regionlanguage", None::<&str>).map_err(|error| error.to_string())
}

#[cfg(not(windows))]
crate::user_error::unsupported_commands!(ocr_open_language_settings);

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::ocr_language::ocr_language_status,
            crate::ocr_language::ocr_open_language_settings,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
