pub use fuyu_kernel::platform_support::*;

#[tauri::command]
#[plugin_base::host_service("app.platformSupport")]
pub fn get_platform_support() -> PlatformSupport {
    for_current_os(crate::dev_lane::lane().is_some(), crate::system::msix::is_packaged())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::platform_support::get_platform_support,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
