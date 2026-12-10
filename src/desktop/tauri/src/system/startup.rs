use std::{
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};

use windows::Win32::System::Registry::HKEY_CURRENT_USER;

use super::{startup_command, CREATE_NO_WINDOW};
use crate::{user_error::UserError, win32::registry};

pub(super) const STARTUP_REGISTRY_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
pub(super) const STARTUP_REGISTRY_VALUE: &str = "Fuyu";
const LEGACY_STARTUP_REGISTRY_VALUE: &str = "FocuSD Island";
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

fn reg(args: &[&str]) -> Result<bool, String> {
    Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .args(args)
        .status()
        .map(|status| status.success())
        .map_err(|error| format!("Failed to run reg: {error}"))
}

pub(crate) fn migrate_legacy_value() -> Result<bool, String> {
    if super::msix::is_packaged() || !reg(&["query", STARTUP_REGISTRY_KEY, "/v", LEGACY_STARTUP_REGISTRY_VALUE])? {
        return Ok(false);
    }
    set_registry_value(true)?;
    reg(&["delete", STARTUP_REGISTRY_KEY, "/v", LEGACY_STARTUP_REGISTRY_VALUE, "/f"])?;
    Ok(true)
}

pub(crate) fn disabled_in_task_manager_error() -> UserError {
    UserError::new(
        "startup.disabledByUser",
        "Launch at startup was turned off in Task Manager. Turn Fuyu back on under Startup apps there.",
    )
}

#[tauri::command]
pub async fn get_launch_at_startup() -> Result<bool, UserError> {
    if super::msix::is_packaged() {
        return super::msix::startup_enabled();
    }
    if stored_command().is_none() {
        return Ok(false);
    }
    if disabled_in_task_manager() {
        return Err(disabled_in_task_manager_error());
    }
    Ok(true)
}

#[tauri::command]
pub async fn set_launch_at_startup(enabled: bool) -> Result<(), UserError> {
    crate::dev_lane::refuse_in_preview("change launch at startup")?;
    if super::msix::is_packaged() {
        return super::msix::set_startup(enabled);
    }
    set_registry_value(enabled)?;
    if enabled && disabled_in_task_manager() {
        return Err(disabled_in_task_manager_error());
    }
    Ok(())
}

pub(crate) fn repair_in_background() {
    if super::msix::is_packaged() || crate::dev_lane::lane().is_some() || startup_command::launched_at_startup() {
        return;
    }
    let _ = std::thread::Builder::new().name("startup-repair".into()).spawn(|| {
        if let Err(error) = repair() {
            eprintln!("could not repair launch at startup: {error}");
        }
    });
}

fn repair() -> Result<(), String> {
    let Some(stored) = stored_command() else {
        return Ok(());
    };
    let current_exe = std::env::current_exe().map_err(|error| format!("Failed to resolve current executable: {error}"))?;
    let Some(next) = startup_command::repaired(&stored, &current_exe, Path::exists) else {
        return Ok(());
    };
    if stored_command().as_deref() != Some(stored.as_str()) {
        return Ok(());
    }
    write_registry_value(&next)
}

fn stored_command() -> Option<String> {
    registry::read_string(HKEY_CURRENT_USER, RUN_SUBKEY, STARTUP_REGISTRY_VALUE)
}

fn disabled_in_task_manager() -> bool {
    registry::read_binary(HKEY_CURRENT_USER, APPROVED_SUBKEY, STARTUP_REGISTRY_VALUE)
        .is_some_and(|approved| startup_command::disabled_in_task_manager(&approved))
}

fn write_registry_value(command: &str) -> Result<(), String> {
    let mut process = Command::new("reg");
    let status = process
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .args(["add", STARTUP_REGISTRY_KEY, "/v", STARTUP_REGISTRY_VALUE, "/t", "REG_SZ", "/d"])
        .arg(command)
        .arg("/f")
        .status()
        .map_err(|error| format!("Failed to update startup registry: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Startup registry command failed.".to_string())
    }
}

fn set_registry_value(enabled: bool) -> Result<(), String> {
    if enabled {
        let current_exe = std::env::current_exe()
            .map_err(|error| format!("Failed to resolve current executable: {error}"))?;
        return write_registry_value(&startup_command::command_for(&current_exe));
    }
    if stored_command().is_none() || reg(&["delete", STARTUP_REGISTRY_KEY, "/v", STARTUP_REGISTRY_VALUE, "/f"])? {
        Ok(())
    } else {
        Err("Startup registry command failed.".to_string())
    }
}
