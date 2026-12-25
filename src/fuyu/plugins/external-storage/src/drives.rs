use std::collections::BTreeSet;

use fuyu_plugin::api::Caller;
use fuyu_system_data::fs::At;
use fuyu_system_machine::process::Run;
use serde_json::Value;

use crate::model::ExternalDrive;
use crate::paths::{base_name, is_windows};
use crate::services::{Fs, Process};

pub const LIST_TIMEOUT_MS: u64 = 30_000;
pub const EJECT_TIMEOUT_MS: u64 = 12_000;
pub const CHECK_TIMEOUT_MS: u64 = 10_000;

pub const WINDOWS_LIST_SCRIPT: &str = concat!(
    "[Console]::OutputEncoding=New-Object Text.UTF8Encoding $false\n",
    "$ErrorActionPreference='SilentlyContinue'\n",
    "$usbLetters=@{}\n",
    "Get-Disk | Where-Object { $_.BusType -eq 'USB' -or $_.IsRemovable } | ForEach-Object {\n",
    "  Get-Partition -DiskNumber $_.Number | Where-Object { $_.DriveLetter } | ForEach-Object {\n",
    "    $usbLetters[[string]$_.DriveLetter]=$true\n",
    "  }\n",
    "}\n",
    "$out=@()\n",
    "Get-CimInstance Win32_LogicalDisk | ForEach-Object {\n",
    "  $l=($_.DeviceID -replace ':','').Trim()\n",
    "  $dt=[int]$_.DriveType\n",
    "  if ($l -and ($dt -eq 2 -or ($dt -eq 3 -and $usbLetters.ContainsKey($l)))) {\n",
    "    $out += [PSCustomObject]@{\n",
    "      letter=$l\n",
    "      root=($l + ':\\')\n",
    "      label=[string]$_.VolumeName\n",
    "      driveType=$dt\n",
    "      busType=$(if($usbLetters.ContainsKey($l)){'USB'}else{'Removable'})\n",
    "      fileSystem=[string]$_.FileSystem\n",
    "      totalBytes=$_.Size\n",
    "      freeBytes=$_.FreeSpace\n",
    "      serial=[string]$_.VolumeSerialNumber\n",
    "    }\n",
    "  }\n",
    "}\n",
    "if ($out.Count -eq 0) { '[]' } else { $out | ConvertTo-Json -Compress }",
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EjectOutcome {
    Ok,
    Busy,
    Failed,
}

fn json_u64(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(num) => num.as_u64().or_else(|| {
            let f = num.as_f64()?;
            (f.is_finite() && f >= 0.0).then_some(f as u64)
        }),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn json_string(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned()
}

pub fn parse_windows_drives_json(stdout: &str) -> Option<Vec<ExternalDrive>> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed: Value = serde_json::from_str(trimmed).ok()?;
    let items: Vec<&Value> = match &parsed {
        Value::Array(list) => list.iter().collect(),
        Value::Object(_) => vec![&parsed],
        _ => return Some(Vec::new()),
    };
    let mut drives = Vec::new();
    let mut seen = BTreeSet::new();
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let letter_raw = json_string(obj.get("letter"));
        let letter = letter_raw.trim_end_matches(':').to_ascii_uppercase();
        if letter.len() != 1 || !letter.as_bytes()[0].is_ascii_uppercase() {
            continue;
        }
        let drive_type = json_u64(obj.get("driveType")).unwrap_or(0);
        let total_bytes = json_u64(obj.get("totalBytes"));
        if drive_type == 2 && total_bytes.unwrap_or(0) == 0 {
            continue;
        }
        let bus_type = json_string(obj.get("busType")).to_ascii_uppercase();
        if drive_type != 2 && !(drive_type == 3 && bus_type == "USB") {
            continue;
        }
        let root = format!("{letter}:/");
        if !seen.insert(root.clone()) {
            continue;
        }
        let serial = json_string(obj.get("serial"));
        let id = if serial.is_empty() {
            format!("win:{letter}")
        } else {
            format!("win:{letter}:{serial}")
        };
        let label = json_string(obj.get("label"));
        let file_system = {
            let fs = json_string(obj.get("fileSystem"));
            (!fs.is_empty()).then_some(fs)
        };
        drives.push(ExternalDrive {
            id,
            root,
            name: if label.is_empty() { format!("{letter}:") } else { label },
            letter: Some(letter),
            file_system,
            total_bytes,
            free_bytes: json_u64(obj.get("freeBytes")),
            removable: true,
            serial: (!serial.is_empty()).then_some(serial),
        });
    }
    drives.sort_by(|a, b| a.root.cmp(&b.root));
    Some(drives)
}

pub fn decode_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push_str(&rest[amp..]);
            return out;
        };
        let entity = &after[..semi];
        if let Some(decoded) = decode_entity(entity) {
            out.push_str(&decoded);
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(entity: &str) -> Option<String> {
    match entity.to_ascii_lowercase().as_str() {
        "amp" => Some("&".to_owned()),
        "lt" => Some("<".to_owned()),
        "gt" => Some(">".to_owned()),
        "quot" => Some("\"".to_owned()),
        "apos" => Some("'".to_owned()),
        _ => {
            let num = entity.strip_prefix('#')?;
            let code = if let Some(hex) = num.strip_prefix(['x', 'X']) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                num.parse::<u32>().ok()?
            };
            char::from_u32(code).map(|ch| ch.to_string())
        }
    }
}

fn after_key<'a>(xml: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("<key>{key}</key>");
    let start = xml.find(&needle)? + needle.len();
    Some(xml[start..].trim_start())
}

fn plist_string(xml: &str, key: &str) -> String {
    let Some(rest) = after_key(xml, key) else {
        return String::new();
    };
    let Some(body) = rest.strip_prefix("<string>") else {
        return String::new();
    };
    let Some(end) = body.find("</string>") else {
        return String::new();
    };
    decode_xml(&body[..end]).trim().to_owned()
}

fn plist_u64(xml: &str, key: &str) -> Option<u64> {
    let rest = after_key(xml, key)?;
    let body = rest.strip_prefix("<integer>")?;
    let end = body.find("</integer>")?;
    body[..end].trim().parse::<u64>().ok()
}

fn plist_bool(xml: &str, key: &str) -> Option<bool> {
    let rest = after_key(xml, key)?;
    if rest.starts_with("<true/>") || rest.starts_with("<true />") {
        Some(true)
    } else if rest.starts_with("<false/>") || rest.starts_with("<false />") {
        Some(false)
    } else {
        None
    }
}

pub fn parse_mac_disk_info(mount_path: &str, plist_xml: &str) -> Option<ExternalDrive> {
    if mount_path.is_empty() || !plist_xml.contains("<plist") {
        return None;
    }
    let internal = plist_bool(plist_xml, "Internal");
    if internal == Some(true) {
        return None;
    }
    let removable = plist_bool(plist_xml, "RemovableMediaOrExternalDevice")
        .or_else(|| plist_bool(plist_xml, "RemovableMedia"))
        .unwrap_or(false);
    let ejectable = plist_bool(plist_xml, "Ejectable").unwrap_or(false);
    let bus = plist_string(plist_xml, "BusProtocol").to_ascii_uppercase();
    let is_external = internal == Some(false) || removable || ejectable || bus == "USB" || bus == "THUNDERBOLT";
    if !is_external {
        return None;
    }
    let mount_point = {
        let raw = plist_string(plist_xml, "MountPoint");
        if raw.is_empty() { mount_path.to_owned() } else { raw }
    };
    if mount_point == "/" {
        return None;
    }
    let volume_name = plist_string(plist_xml, "VolumeName");
    let name = if !volume_name.is_empty() {
        volume_name
    } else {
        let seg = base_name(&mount_point);
        if seg.is_empty() { mount_point.clone() } else { seg.to_owned() }
    };
    let uuid = {
        let raw = plist_string(plist_xml, "VolumeUUID");
        if raw.is_empty() { plist_string(plist_xml, "DeviceIdentifier") } else { raw }
    };
    let file_system = {
        let raw = plist_string(plist_xml, "FilesystemName");
        let raw = if raw.is_empty() { plist_string(plist_xml, "FilesystemType") } else { raw };
        (!raw.is_empty()).then_some(raw)
    };
    let total_bytes = plist_u64(plist_xml, "TotalSize").or_else(|| plist_u64(plist_xml, "Size"));
    let free_bytes = plist_u64(plist_xml, "APFSContainerFree")
        .or_else(|| plist_u64(plist_xml, "VolumeFreeSpace"))
        .or_else(|| plist_u64(plist_xml, "FreeSpace"));
    let id = if uuid.is_empty() {
        format!("mac:{mount_point}")
    } else {
        format!("mac:{uuid}")
    };
    Some(ExternalDrive {
        id,
        root: mount_point,
        name,
        letter: None,
        file_system,
        total_bytes,
        free_bytes,
        removable: true,
        serial: (!uuid.is_empty()).then_some(uuid),
    })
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

pub fn windows_verify_script(letter: &str) -> Option<String> {
    let trimmed = letter.trim().trim_end_matches(':');
    if trimmed.len() != 1 || !trimmed.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    Some(format!(
        "[Console]::OutputEncoding=New-Object Text.UTF8Encoding $false\n\
         $ErrorActionPreference='SilentlyContinue'\n\
         $d=Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='{upper}:'\"\n\
         if ($null -eq $d) {{ '[]' }} else {{ \
         [PSCustomObject]@{{letter='{upper}';root='{upper}:\\';label=[string]$d.VolumeName;\
         driveType=[int]$d.DriveType;busType='USB';fileSystem=[string]$d.FileSystem;\
         totalBytes=$d.Size;freeBytes=$d.FreeSpace;serial=[string]$d.VolumeSerialNumber}} | ConvertTo-Json -Compress }}"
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

pub async fn list_external_drives(system: &str, process: &dyn Process, fs: &dyn Fs) -> Option<Vec<ExternalDrive>> {
    if is_windows(system) {
        let out = process
            .run(Caller::default(), ps_run(WINDOWS_LIST_SCRIPT.to_owned(), LIST_TIMEOUT_MS))
            .await
            .ok()?;
        if out.code != Some(0) {
            return None;
        }
        return parse_windows_drives_json(&out.stdout);
    }
    if system.eq_ignore_ascii_case("macos") || system.eq_ignore_ascii_case("darwin") {
        let listing = fs.list(Caller::default(), At { path: "/Volumes".to_owned() }).await.ok()?;
        let mut drives = Vec::new();
        for entry in listing.entries {
            if entry.name.is_empty() || entry.name.starts_with('.') {
                continue;
            }
            let mount_path = format!("/Volumes/{}", entry.name);
            let run = Run {
                program: "diskutil".to_owned(),
                args: vec!["info".to_owned(), "-plist".to_owned(), mount_path.clone()],
                timeout_ms: Some(LIST_TIMEOUT_MS),
                ..Run::default()
            };
            let out = process.run(Caller::default(), run).await.ok()?;
            out.code?;
            if out.code != Some(0) {
                continue;
            }
            if let Some(drive) = parse_mac_disk_info(&mount_path, &out.stdout) {
                drives.push(drive);
            }
        }
        drives.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name)));
        return Some(drives);
    }
    Some(Vec::new())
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

pub async fn verify_same_drive(drive: &ExternalDrive, system: &str, process: &dyn Process) -> bool {
    if system.eq_ignore_ascii_case("macos") || system.eq_ignore_ascii_case("darwin") {
        let run = Run {
            program: "diskutil".to_owned(),
            args: vec!["info".to_owned(), "-plist".to_owned(), drive.root.clone()],
            timeout_ms: Some(CHECK_TIMEOUT_MS),
            ..Run::default()
        };
        let Ok(out) = process.run(Caller::default(), run).await else {
            return false;
        };
        return out.code == Some(0)
            && parse_mac_disk_info(&drive.root, &out.stdout).is_some_and(|seen| seen.id == drive.id);
    }
    if is_windows(system) {
        let Some(script) = drive.letter.as_deref().and_then(windows_verify_script) else {
            return true;
        };
        let Ok(out) = process.run(Caller::default(), ps_run(script, CHECK_TIMEOUT_MS)).await else {
            return false;
        };
        if out.code != Some(0) {
            return false;
        }
        let Some(listed) = parse_windows_drives_json(&out.stdout) else {
            return false;
        };
        return listed.iter().any(|seen| seen.id == drive.id);
    }
    true
}

pub async fn mac_volume_names(fs: &dyn Fs) -> Option<Vec<String>> {
    let listing = fs.list(Caller::default(), At { path: "/Volumes".to_owned() }).await.ok()?;
    let mut names: Vec<String> = listing
        .entries
        .into_iter()
        .map(|entry| entry.name)
        .filter(|name| !name.is_empty() && !name.starts_with('.'))
        .collect();
    names.sort();
    Some(names)
}
