use fuyu_plugin::api::Caller;
use fuyu_system_machine::process::Run;
use fuyu_system_machine::volumes::Volume;

use crate::model::ExternalDrive;
use crate::paths::{base_name, is_windows};
use crate::services::{Process, Volumes};

pub const EJECT_TIMEOUT_MS: u64 = 12_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EjectOutcome {
    Ok,
    Busy,
    Failed,
}

fn some(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

fn windows_drive(volume: Volume) -> ExternalDrive {
    let letter = volume.root.trim_end_matches(['/', '\\', ':']).to_ascii_uppercase();
    let id = if volume.serial.is_empty() {
        format!("win:{letter}")
    } else {
        format!("win:{letter}:{}", volume.serial)
    };
    let label = volume.label.trim();
    ExternalDrive {
        id,
        root: format!("{letter}:/"),
        name: if label.is_empty() { format!("{letter}:") } else { label.to_owned() },
        letter: Some(letter),
        file_system: some(volume.file_system),
        total_bytes: volume.total_bytes,
        free_bytes: volume.free_bytes,
        removable: true,
        serial: some(volume.serial),
    }
}

fn mac_drive(volume: Volume) -> ExternalDrive {
    let label = volume.label.trim();
    let name = if label.is_empty() { base_name(&volume.root) } else { label };
    ExternalDrive {
        id: format!("mac:{}", if volume.serial.is_empty() { &volume.root } else { &volume.serial }),
        name: name.to_owned(),
        root: volume.root,
        letter: None,
        file_system: some(volume.file_system),
        total_bytes: volume.total_bytes,
        free_bytes: volume.free_bytes,
        removable: true,
        serial: some(volume.serial),
    }
}

pub fn drives_of(volumes: Vec<Volume>) -> Vec<ExternalDrive> {
    let (mac, windows): (Vec<_>, Vec<_>) = volumes.into_iter().partition(|volume| volume.root.starts_with('/'));
    let mut drives: Vec<_> = mac.into_iter().map(mac_drive).collect();
    drives.sort_by_cached_key(|drive| (drive.name.to_lowercase(), drive.name.clone()));
    drives.extend(windows.into_iter().map(windows_drive));
    drives
}

pub fn windows_eject_script(letter: &str) -> Option<String> {
    let trimmed = letter.trim().trim_end_matches(':');
    if trimmed.len() != 1 || !trimmed.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    Some(format!(
        "$letter='{upper}:\\'; $shell=New-Object -ComObject Shell.Application; \
         $item=$shell.Namespace(17).ParseName($letter); \
         if ($null -eq $item) {{ Write-Output 'GONE'; exit 0 }}; \
         $item.InvokeVerb('Eject'); Start-Sleep -Milliseconds 900; \
         if (Test-Path $letter) {{ Write-Output 'BUSY'; exit 2 }} else {{ Write-Output 'OK'; exit 0 }}"
    ))
}

fn ps_run(script: String, timeout_ms: u64) -> Run {
    Run {
        program: "powershell.exe".to_owned(),
        args: vec![
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-WindowStyle".to_owned(),
            "Hidden".to_owned(),
            "-Command".to_owned(),
            script,
        ],
        timeout_ms: Some(timeout_ms),
        ..Run::default()
    }
}

pub async fn list_external_drives(volumes: &dyn Volumes) -> Option<Vec<ExternalDrive>> {
    volumes.external(Caller::default(), ()).await.ok().map(drives_of)
}

pub async fn eject_external_drive(drive: &ExternalDrive, system: &str, process: &dyn Process) -> EjectOutcome {
    if is_windows(system) {
        let Some(script) = drive.letter.as_deref().and_then(windows_eject_script) else {
            return EjectOutcome::Failed;
        };
        let Ok(out) = process.run(Caller::default(), ps_run(script, EJECT_TIMEOUT_MS)).await else {
            return EjectOutcome::Failed;
        };
        if out.code == Some(0) {
            return EjectOutcome::Ok;
        }
        let combined = format!("{} {}", out.stdout, out.stderr).to_ascii_uppercase();
        if out.code == Some(2) || combined.contains("BUSY") {
            return EjectOutcome::Busy;
        }
        return EjectOutcome::Failed;
    }
    if system.eq_ignore_ascii_case("macos") || system.eq_ignore_ascii_case("darwin") {
        let run = Run {
            program: "diskutil".to_owned(),
            args: vec!["eject".to_owned(), drive.root.clone()],
            timeout_ms: Some(EJECT_TIMEOUT_MS),
            ..Run::default()
        };
        let Ok(out) = process.run(Caller::default(), run).await else {
            return EjectOutcome::Failed;
        };
        if out.code == Some(0) {
            return EjectOutcome::Ok;
        }
        let combined = format!("{} {}", out.stdout, out.stderr).to_ascii_lowercase();
        if combined.contains("in use") || combined.contains("busy") || combined.contains("failed to unmount") {
            return EjectOutcome::Busy;
        }
        return EjectOutcome::Failed;
    }
    EjectOutcome::Failed
}

pub async fn verify_same_drive(drive: &ExternalDrive, volumes: &dyn Volumes) -> bool {
    let now = list_external_drives(volumes).await;
    now.is_some_and(|now| now.iter().any(|seen| seen.id == drive.id))
}
