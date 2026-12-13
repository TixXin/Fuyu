pub(crate) use fuyu_kernel::ocr_language::*;

#[cfg(windows)]
fn read_recognizers() -> Recognizers {
    crate::win32::ocr::recognizers().unwrap_or_default()
}

#[cfg(not(windows))]
fn read_recognizers() -> Recognizers {
    Recognizers::default()
}

#[tauri::command]
pub async fn ocr_language_status() -> OcrLanguageStatus {
    tauri::async_runtime::spawn_blocking(|| status(read_recognizers())).await.unwrap_or_default()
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
