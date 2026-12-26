pub(crate) mod commands;

pub(crate) mod panic_log {
    pub(crate) use fuyu_kernel::home_dir::panic_log::{append_capped, now_text};

    pub(crate) fn install() {
        fuyu_kernel::home_dir::panic_log::install(env!("CARGO_PKG_VERSION"));
    }
}

use std::path::PathBuf;
use tauri::{path::PathResolver, Runtime};

pub(crate) use fuyu_base::home_dir::{
    app_data_dir, current, lock, portable_in, portable_marked, resolve, source, Portable, Source, ENV, POINTER_FILE,
};
use fuyu_kernel::home_dir::{crash_notice, migration, privacy};
pub(crate) use fuyu_kernel::home_dir::migration::has_island_data;

pub(crate) fn fuyu_home<R: Runtime>(paths: &PathResolver<R>) -> tauri::Result<PathBuf> {
    match current() {
        Some(home) => Ok(home.to_path_buf()),
        None => paths.app_data_dir(),
    }
}

#[cfg(windows)]
fn portable_exe_dir() -> Option<PathBuf> {
    if crate::system::msix::is_packaged() {
        return None;
    }
    std::env::current_exe().ok()?.parent().map(std::path::Path::to_path_buf)
}

#[cfg(not(windows))]
fn portable_exe_dir() -> Option<PathBuf> {
    None
}

pub(crate) fn existing_portable_home() -> Option<PathBuf> {
    portable_marked(&portable_exe_dir()?).filter(|home| home.is_dir())
}

pub(crate) fn real_home() -> Option<PathBuf> {
    fuyu_base::home_dir::real_home_for(crate::rename_migration::NEW_IDENTIFIER)
}

pub(crate) fn installed_island_pid() -> Option<u32> {
    lock::holder_here(&real_home()?)
}

pub(crate) fn agent_home<R: Runtime>(paths: &PathResolver<R>) -> tauri::Result<PathBuf> {
    match real_home().filter(|_| crate::dev_lane::lane().is_some()) {
        Some(home) => Ok(home),
        None => fuyu_home(paths),
    }
}

pub(crate) fn init(identifier: &str) {
    let Some(app_data) = app_data_dir(identifier) else {
        return;
    };
    let (home, source) = if crate::dev_lane::lane().is_some() {
        (app_data.clone(), Source::AppData)
    } else {
        let env = std::env::var(ENV).ok();
        let portable = match portable_in(portable_exe_dir().as_deref()) {
            Portable::Ready(home) => Some(home),
            Portable::Blocked(home) => {
                eprintln!("the portable data folder {} is not writable, using the usual data folder", home.display());
                let _ = fuyu_base::home_dir::set_portable_blocked(home);
                None
            }
            Portable::Off => None,
        };
        let pointer = std::fs::read_to_string(app_data.join(POINTER_FILE)).ok();
        resolve(env.as_deref(), portable.as_deref(), pointer.as_deref(), fuyu_base::home_dir::profile().as_deref(), &app_data)
    };
    if source != Source::AppData {
        if let Some(holder) = lock::conflict(&home) {
            #[cfg(windows)]
            crate::win32::message_box::show_warning("浮屿 Fuyu", &lock::conflict_message(&home, &holder));
            #[cfg(not(windows))]
            eprintln!("{}", lock::conflict_message(&home, &holder));
            std::process::exit(0);
        }
    }
    let prepared = if source == Source::Portable { migration::before_portable_start(&home) } else { migration::before_start(&app_data, &home) };
    let chosen = match prepared {
        Ok(()) => (home, source),
        Err(error) => {
            eprintln!("could not move the data to {} (staying in {} this time): {error}", home.display(), app_data.display());
            (app_data.clone(), Source::AppData)
        }
    };
    keep_private(&chosen.0, chosen.1, &app_data);
    crash_notice::mark_start(&chosen.0, env!("CARGO_PKG_VERSION"));
    let _ = fuyu_base::home_dir::set_home(chosen.0, chosen.1);
    panic_log::install();
}

fn keep_private(home: &std::path::Path, source: Source, app_data: &std::path::Path) {
    privacy::tighten_own_dir(app_data);
    privacy::tighten_home(home, owns(source));
}

fn owns(source: Source) -> bool {
    matches!(source, Source::Default | Source::AppData)
}

pub(crate) fn after_start(app: tauri::AppHandle) {
    if let Some(home) = current() {
        privacy::tighten_home(home, owns(source()));
    }
    if let Some(home) = current().filter(|_| source() != Source::AppData) {
        lock::take(home);
    }
    migration::after_start(move || crate::agent_status::reinstall_hooks_after_rename(&app));
}

pub(crate) fn before_exit() {
    lock::release();
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::home_dir::commands::get_data_home,
            crate::home_dir::commands::set_data_home,
            crate::home_dir::commands::collect_diagnostic_summary,
            crate::home_dir::commands::write_diagnostic_clipboard,
            crate::home_dir::commands::report_frontend_error,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
