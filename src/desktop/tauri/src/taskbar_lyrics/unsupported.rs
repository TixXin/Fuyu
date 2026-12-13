use tauri::AppHandle;

pub(crate) fn set_open(_app: &AppHandle, _open: bool) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub fn show_taskbar_lyrics(shown: bool) {
    let _ = shown;
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::taskbar_lyrics::show_taskbar_lyrics,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
