pub(crate) mod accent_color;
pub(crate) mod agent_notifications;
pub(crate) mod app_usage;
pub(crate) mod displays_awake;
pub(crate) mod download_mirrors;
pub(crate) mod foreground_app;
pub(crate) mod fullscreen;
pub(crate) mod keep_awake;
#[cfg_attr(target_os = "macos", path = "network_cost_macos.rs")]
pub(crate) mod network_cost;
pub(crate) mod keychain_access;
pub(crate) mod permissions;
pub(crate) mod power_mode;
pub(crate) mod proxy;
pub(crate) mod settings_backup;
#[cfg_attr(target_os = "macos", path = "startup_macos.rs")]
pub(crate) mod startup;
pub(crate) mod todo_export;
pub(crate) mod update_background;
pub(crate) mod update_backup;
pub(crate) mod update_channel;
pub(crate) mod update_rollback;
pub(crate) mod update_switched;
pub(crate) mod update_runtime;
pub(crate) mod update_notifications;
pub(crate) mod updater;

pub(crate) use fuyu_kernel::system::{
    browsers, downloads_dir, msix, pictures_dir, videos_dir, windows_home_dir,
};
#[cfg(windows)]
pub(crate) use fuyu_kernel::system::{CommandExt, CREATE_NO_WINDOW};

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::system::todo_export::save_todo_markdown,
            crate::system::todo_export::get_default_todo_save_directory,
            crate::system::todo_export::get_legacy_todo_save_directory,
            crate::system::fullscreen::get_foreground_fullscreen,
            crate::system::foreground_app::get_foreground_app,
            crate::system::foreground_app::get_recent_foreground_apps,
            crate::system::foreground_app::get_running_apps,
            crate::system::app_usage::get_app_usage,
            crate::system::accent_color::get_windows_accent_color,
            crate::system::startup::get_launch_at_startup,
            crate::system::startup::set_launch_at_startup,
            crate::system::updater::updater_configured,
            crate::system::update_channel::updater_check,
            crate::system::update_channel::updater_keep_channel,
            crate::system::update_channel::updater_install,
            crate::system::update_channel::updater_download,
            crate::system::update_rollback::updater_rollback_prepare,
            crate::system::update_rollback::updater_rollback_install,
            crate::system::update_switched::updater_rollback_switch,
            crate::system::update_switched::updater_rollback_undo,
            crate::system::update_switched::updater_rollback_undone,
            crate::system::network_cost::updater_metered,
            crate::system::permissions::get_system_permissions,
            crate::system::permissions::get_pasteboard_access,
            crate::system::permissions::open_system_permission,
            crate::system::permissions::request_system_permission,
            crate::system::keychain_access::get_keychain_access,
            crate::system::keychain_access::approve_keychain_access,
            crate::system::keychain_access::label_keychain_items,
            crate::system::displays_awake::get_displays_awake,
            crate::system::power_mode::get_system_low_power_mode,
            crate::system::power_mode::set_power_runtime_state,
            crate::system::keep_awake::get_keep_awake_state,
            crate::system::keep_awake::set_keep_awake_manual,
            crate::system::keep_awake::set_keep_awake_policy,
            crate::system::download_mirrors::get_github_mirrors,
            crate::system::download_mirrors::save_github_mirrors,
            crate::system::download_mirrors::probe_github_mirrors,
            crate::system::proxy::get_network_proxy,
            crate::system::proxy::save_network_proxy,
            crate::system::proxy::test_network_proxy,
            crate::system::update_runtime::updater_state,
            crate::system::update_notifications::updater_notify,
            crate::system::agent_notifications::agent_notify,
            crate::system::agent_notifications::todo_notify,
            crate::system::update_notifications::updater_diagnostics,
            crate::system::settings_backup::save_settings_backup,
            crate::system::settings_backup::restart_island,
            crate::system::update_backup::update_backup_create,
            crate::system::update_backup::update_backup_list,
            crate::system::update_backup::update_backup_restore,
            crate::system::update_backup::update_backup_cancel_restore,
            crate::system::update_backup::update_backup_rollback_state,
            crate::system::update_backup::update_backup_page_not_put_back,
            crate::system::update_backup::update_backup_confirm_put_back,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
